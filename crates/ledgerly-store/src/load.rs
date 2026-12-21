//! Loading [`Books`] from the store (**card S4**, spec 6.1).
//!
//! The append-only event log is the source of truth (spec 6.1, 6.6), so [`load_books`] replays it
//! in sequence order into the company's masters and vouchers and derives the postings from the
//! vouchers. The `masters`, `vouchers` and `postings` projection tables of `0001_init.sql` are not
//! read: nothing in this wave fills them (`commit` appends events only), and a loader that read an
//! unfilled projection would return empty books, which is a wrong number. Card S6 compares a
//! rebuild against those tables once something maintains them.
//!
//! Replay rules, all derived from the doc comments of [`Event`] and of the model types:
//! - `MasterCreated`/`VoucherPosted` insert; `MasterAltered`/`VoucherAltered` replace the stored
//!   item with `after`; `MasterDeleted`/`VoucherDeleted` remove it. The ids named by an event must
//!   agree with the stored state (create of an existing id, alter or delete of a missing one, an
//!   alter that changes the id) or the load fails with [`StoreError::Encoding`] naming the event
//!   sequence number. The log is never "repaired".
//! - `VoucherCancelled` keeps the stored voucher (number, date, party, narration) with status
//!   [`VoucherStatus::Cancelled`] and removes its amounts: ledger lines, inventory lines and
//!   stored GST and amounts in a foreign currency are cleared ("number kept, amounts removed", [`Event::VoucherCancelled`]).
//! - `MatchConfirmed` sets the bank date of each matched voucher's lines on the match's bank ledger
//!   (every line with bank details, for a match that names no ledger; spec 6.5: only
//!   user-confirmed matches set the bank date; [`BankMatch::bank_date`]). `MatchRemoved`
//!   clears the bank date of those lines again.
//! - Settings, period locks, statement imports and assistant records do not change [`Books`].
//! - A voucher with status other than `Cancelled` gives one [`Posting`] per ledger line, carrying
//!   the voucher's status so scenarios (card E6) can filter. A cancelled voucher stays in
//!   `Books::vouchers` and has no postings. `postings` are sorted by `(date, voucher)`; lines of
//!   one voucher keep their line order.
//! - `period` keeps only vouchers (and their postings) dated inside it; masters are always all
//!   loaded.
//!
//! `Books::stock_moves` holds the actual (`Regular`) stock movements of the same vouchers, from card
//! S5's projection ([`crate::stock_load::moves_from_vouchers`]). Optional movements are carried for
//! scenarios by [`crate::stock_load::stock_moves`] and are not in `Books`. A voucher whose stock
//! effect is not handled fails the load with [`StoreError::Unsupported`], and stored data that does
//! not fit the model fails it with [`StoreError::Encoding`], both naming the voucher: an empty or
//! partial list would understate stock and skip the stock guards in reports.
//! The stock of every voucher is projected, even outside `period`, because a physical count needs
//! the movements before it.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt::Debug;

use ledgerly_core::{Date, EventSeq, LedgerId, Period, VoucherId};
use ledgerly_model::shared_rows::{Rows, SharedMap};
use ledgerly_model::{
    BankAllocation, BankMatch, Books, InstrumentKind, LedgerLine, MasterSnapshot, Masters, Posting,
    Voucher, VoucherStatus,
};

use std::sync::{Arc, Mutex, mpsc};

use crate::commit::{RawRecord, decode_record, read_raw};
use crate::{AuditRecord, Event, SqliteStore, StoreError};

/// See [`crate::Store::load_books`].
///
/// # Errors
/// [`StoreError`] on a read failure; [`StoreError::Encoding`] when an event cannot be decoded or
/// does not fit the state built from the events before it (see the module documentation).
pub fn load_books(store: &SqliteStore, period: Option<Period>) -> Result<Books, StoreError> {
    let (company, state) = load_all(store)?;
    state.into_books(company, period)
}

/// Whether `date` lies inside `period`; with no period every date does.
pub(crate) fn in_period(date: Date, period: Option<Period>) -> bool {
    match period {
        Some(p) => p.contains(date),
        None => true,
    }
}

/// Everything a program holds of an open company, from one pass over the log.
#[derive(Debug)]
pub struct Opened {
    /// The books, or why they cannot be loaded ([`StoreError::Unsupported`] names the voucher).
    pub books: Result<Books, StoreError>,
    /// The records that are not about a master or a voucher: settings, locks, statements, matches,
    /// returns and documents. They are few, however many vouchers there are.
    pub journal: Vec<AuditRecord>,
    /// The newest record read, 0 for an empty log.
    pub last: EventSeq,
    /// Where each voucher's records are, and the names of deleted ledgers (round s31).
    pub trail: crate::trail::Trail,
}

/// Loads the books and the journal.
///
/// # Errors
/// As [`load_books`], except that an unsupported voucher is in [`Opened::books`].
pub fn open_books(store: &SqliteStore) -> Result<Opened, StoreError> {
    let company = store.company()?;
    let mut journal = Vec::new();
    let mut last = EventSeq(0);
    let mut trail = crate::trail::TrailBuilder::default();
    let state = replay(store, |record| {
        last = record.seq;
        trail.see(record.seq, &record.event);
        if is_journal(&record.event) {
            journal.push(record.clone());
        }
    })?;
    let books = match state.into_books(company, None) {
        Err(e) if !matches!(e, StoreError::Unsupported { .. }) => return Err(e),
        books => books,
    };
    Ok(Opened {
        books,
        journal,
        last,
        trail: trail.finish(),
    })
}

/// Whether an event belongs to [`Opened::journal`].
#[must_use]
pub fn is_journal(event: &Event) -> bool {
    match event {
        Event::MasterCreated(_)
        | Event::MasterAltered { .. }
        | Event::MasterDeleted(_)
        | Event::VoucherPosted(_)
        | Event::VoucherAltered { .. }
        | Event::VoucherCancelled { .. }
        | Event::VoucherDeleted { .. } => false,
        Event::MatchConfirmed(_)
        | Event::MatchRemoved(_)
        | Event::SettingChanged { .. }
        | Event::PeriodLocked { .. }
        | Event::StatementImported(_)
        | Event::BankStatementStored { .. }
        | Event::Gstr2bImported { .. }
        | Event::ImsActionRecorded { .. }
        | Event::Gstr3bFiled { .. }
        | Event::DuplicateDismissed { .. }
        | Event::AiActivityRecorded(_)
        | Event::EDocRecorded(_)
        | Event::AiProposalRecorded(_) => true,
    }
}

/// Replays the whole event log into the company and the masters and vouchers it builds.
pub(crate) fn load_all(
    store: &SqliteStore,
) -> Result<(ledgerly_model::Company, Replay), StoreError> {
    let company = store.company()?;
    Ok((company, replay(store, |_| ())?))
}

/// Records read from the file per page while loading. The pages are decoded on other threads.
///
/// A decoded page is one block of memory, given back once the page is applied, between the
/// vouchers' own blocks that stay: a smaller page leaves smaller gaps that the program still
/// holds after opening. At 1,000,000 vouchers 500 holds about 19 MB less than 2,000 at its peak,
/// and opens as fast (round s66).
const LOAD_PAGE: usize = 500;

/// Pages read ahead of the slowest decoder, per decoding thread: bounds the memory a load takes
/// beyond the books.
const AHEAD: usize = 2;

/// Replays the whole event log, showing `see` every record.
///
/// Decoding the stored records is most of the work of opening a large company, so this thread
/// reads the pages, several threads decode them, and one applies them strictly in sequence order:
/// page `n + 1` is applied only after page `n`, whatever order the decoders finish in. The books
/// are those of a replay on one thread (`s4_load` compares a log of many pages with the books
/// worked out by hand).
pub(crate) fn replay(
    store: &SqliteStore,
    see: impl FnMut(&AuditRecord) + Send,
) -> Result<Replay, StoreError> {
    let decoders = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .saturating_sub(2)
        .clamp(1, 8);
    std::thread::scope(|scope| {
        let (raw_tx, raw_rx) = mpsc::sync_channel::<(usize, Vec<RawRecord>)>(decoders * AHEAD);
        // Only the decoders hold the receiver: when they all stop, a send fails instead of
        // waiting for ever.
        let raw_rx = Arc::new(Mutex::new(raw_rx));
        let (done_tx, done_rx) = mpsc::sync_channel::<(usize, Decoded)>(decoders * AHEAD);
        for _ in 0..decoders {
            let raw_rx = Arc::clone(&raw_rx);
            let done_tx = done_tx.clone();
            scope.spawn(move || decode_pages(&raw_rx, &done_tx));
        }
        drop(raw_rx);
        drop(done_tx);
        let apply_thread = scope.spawn(move || apply_in_order(&done_rx, see));
        let read = read_pages(store, &raw_tx);
        drop(raw_tx);
        let replayed = apply_thread.join().map_err(|_| {
            StoreError::Encoding("the event log replay stopped unexpectedly".to_owned())
        })?;
        // A read failure leaves the replay short: the books built so far are not to be used.
        read?;
        replayed
    })
}

/// A page of records, decoded, or why one of them could not be.
type Decoded = Result<Vec<AuditRecord>, StoreError>;

/// Reads every page of the log in order and hands it to the decoders, numbered from 0.
fn read_pages(
    store: &SqliteStore,
    out: &mpsc::SyncSender<(usize, Vec<RawRecord>)>,
) -> Result<(), StoreError> {
    let mut from = EventSeq(1);
    for index in 0.. {
        let page = read_raw(store, from, LOAD_PAGE)?;
        let count = page.len();
        let Some(last) = page.last().map(|r| r.seq) else {
            break;
        };
        let next = u64::try_from(last)
            .ok()
            .and_then(|s| s.checked_add(1))
            .ok_or_else(|| StoreError::Encoding("event sequence number overflow".to_owned()))?;
        if out.send((index, page)).is_err() {
            // The decoders stopped: the applier has the reason.
            break;
        }
        if count < LOAD_PAGE {
            break;
        }
        from = EventSeq(next);
    }
    Ok(())
}

/// Decodes pages until there are no more, or nobody takes them.
fn decode_pages(
    pages: &Mutex<mpsc::Receiver<(usize, Vec<RawRecord>)>>,
    out: &mpsc::SyncSender<(usize, Decoded)>,
) {
    loop {
        let next = match pages.lock() {
            Ok(rx) => rx.recv(),
            Err(_) => return,
        };
        let Ok((index, page)) = next else {
            return;
        };
        let decoded: Decoded = page.iter().map(decode_record).collect();
        if out.send((index, decoded)).is_err() {
            return;
        }
    }
}

/// Applies decoded pages in page order, showing `see` every record.
fn apply_in_order(
    pages: &mpsc::Receiver<(usize, Decoded)>,
    mut see: impl FnMut(&AuditRecord),
) -> Result<Replay, StoreError> {
    let mut state = Replay::default();
    let mut waiting: BTreeMap<usize, Decoded> = BTreeMap::new();
    let mut next = 0_usize;
    for (index, page) in pages {
        waiting.insert(index, page);
        while let Some(page) = waiting.remove(&next) {
            for record in page? {
                see(&record);
                state.apply_record(record)?;
            }
            next = next.saturating_add(1);
        }
    }
    if waiting.is_empty() {
        Ok(state)
    } else {
        Err(StoreError::Encoding(
            "a page of the event log was not decoded".to_owned(),
        ))
    }
}

/// Masters and vouchers rebuilt from the events read so far.
#[derive(Default)]
pub(crate) struct Replay {
    pub(crate) masters: Masters,
    pub(crate) vouchers: SharedMap<VoucherId, Voucher>,
}

impl Replay {
    fn apply_record(&mut self, record: AuditRecord) -> Result<(), StoreError> {
        let seq = record.seq.0;
        self.apply(record.event).map_err(|message| {
            StoreError::Encoding(format!("event log replay failed at event {seq}: {message}"))
        })
    }

    pub(crate) fn apply(&mut self, event: Event) -> Result<(), String> {
        match event {
            Event::MasterCreated(snapshot) => apply_master(&mut self.masters, snapshot, Op::Insert),
            Event::MasterAltered { before, after } => {
                if master_key(&before) != master_key(&after) {
                    return Err(format!(
                        "master alter changes identity from {:?} to {:?}",
                        master_key(&before),
                        master_key(&after)
                    ));
                }
                apply_master(&mut self.masters, after, Op::Replace)
            }
            Event::MasterDeleted(snapshot) => apply_master(&mut self.masters, snapshot, Op::Remove),
            Event::VoucherPosted(voucher) => {
                let id = voucher.id;
                Op::Insert.apply_voucher(&mut self.vouchers, id, voucher)
            }
            Event::VoucherAltered { before, after } => {
                if before.id != after.id {
                    return Err(format!(
                        "voucher alter changes id from {:?} to {:?}",
                        before.id, after.id
                    ));
                }
                let id = after.id;
                Op::Replace.apply_voucher(&mut self.vouchers, id, after)
            }
            Event::VoucherCancelled { before } => self.cancel(before.id),
            Event::VoucherDeleted { before } => {
                let id = before.id;
                Op::Remove.apply_voucher(&mut self.vouchers, id, before)
            }
            Event::MatchConfirmed(matched) => self.confirm_match(&matched),
            Event::MatchRemoved(matched) => self.remove_match(&matched),
            Event::SettingChanged { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_)
            | Event::AiProposalRecorded(_) => Ok(()),
        }
    }

    fn cancel(&mut self, id: VoucherId) -> Result<(), String> {
        let voucher = self
            .vouchers
            .get_mut(&id)
            .ok_or_else(|| format!("cancel of voucher {id:?} which does not exist"))?;
        if voucher.status == VoucherStatus::Cancelled {
            return Err(format!("voucher {id:?} is already cancelled"));
        }
        voucher.status = VoucherStatus::Cancelled;
        voucher.ledger_lines = Box::default();
        voucher.inventory_lines.clear();
        voucher.gst = None;
        // Only a voucher that has foreign amounts is changed here, so a cancelled voucher without
        // them holds no rare fields' block (round s65).
        if !voucher.rare.forex.is_empty() {
            voucher.rare.forex.clear();
            voucher.rare.shrink();
        }
        Ok(())
    }

    fn confirm_match(&mut self, matched: &BankMatch) -> Result<(), String> {
        for id in &matched.vouchers {
            let voucher = self
                .vouchers
                .get_mut(id)
                .ok_or_else(|| format!("bank match names voucher {id:?} which does not exist"))?;
            let mut bank_lines = 0_usize;
            for line in &mut voucher.ledger_lines {
                if set_bank_date(line, matched.ledger, matched.bank_date) {
                    bank_lines = bank_lines.saturating_add(1);
                }
            }
            if bank_lines == 0 {
                return Err(format!(
                    "bank match names voucher {id:?} which has no bank line"
                ));
            }
        }
        Ok(())
    }

    /// Clears the bank date of the bank lines the removed match named: its
    /// statement lines are unreconciled again (the mirror of `confirm_match`).
    fn remove_match(&mut self, matched: &BankMatch) -> Result<(), String> {
        for id in &matched.vouchers {
            let voucher = self.vouchers.get_mut(id).ok_or_else(|| {
                format!("removed bank match names voucher {id:?} which does not exist")
            })?;
            for allocation in voucher
                .ledger_lines
                .iter_mut()
                .filter(|line| matched.ledger.is_none_or(|bank| line.ledger == bank))
                .filter_map(|line| line.rare.bank_mut())
            {
                allocation.bank_date = None;
            }
        }
        Ok(())
    }

    fn into_books(
        self,
        company: ledgerly_model::Company,
        period: Option<Period>,
    ) -> Result<Books, StoreError> {
        // Stock is projected from every voucher before the period applies: a physical count needs
        // the movements before the period too.
        let carried = crate::stock_load::moves_from_vouchers(&self.masters, &self.vouchers)?;
        let mut vouchers = self.vouchers;
        if let Some(p) = period {
            vouchers.retain(|_, v| p.contains(v.date));
        }
        let postings = sorted_postings(&vouchers)?;
        // Actual stock only: optional movements are carried for scenarios, not counted here.
        let stock_moves: Rows<_> = carried
            .into_iter()
            .filter(|m| crate::stock_load::counts_in_books(m.status) && in_period(m.date, period))
            .collect();
        Ok(Books {
            company,
            masters: self.masters,
            vouchers,
            postings,
            stock_moves,
        })
    }
}

/// Sets the bank date of `line` when a match of `bank` covers it; says whether it did. A match that
/// names its bank dates every line on that ledger, giving a line without bank details (an imported
/// voucher's) an allocation that holds only the date. A match recorded before round s110 names no
/// bank and dates every line that has bank details.
fn set_bank_date(line: &mut LedgerLine, bank: Option<LedgerId>, on: Date) -> bool {
    if bank.is_some_and(|bank| line.ledger != bank) {
        return false;
    }
    if let Some(allocation) = line.rare.bank_mut() {
        allocation.bank_date = Some(on);
        return true;
    }
    if bank.is_none() {
        return false;
    }
    line.rare.bank = Some(BankAllocation {
        instrument: InstrumentKind::Other,
        instrument_number: None,
        instrument_date: None,
        bank_date: Some(on),
        favouring: None,
    });
    true
}

/// The postings of `vouchers`, sorted by `(date, voucher)`, the lines of one voucher in line order.
///
/// The vouchers are first checked in id order, so the first voucher in id order whose postings
/// cannot be made is the one named. They are then taken day by day, in id order within a day:
/// a voucher's id is its own, so this is the order a stable sort of every posting by `(date,
/// voucher)` gives. The postings go straight into the parts of [`Rows`], so no list of every
/// posting is held beside them while it is sorted (round s60: memory at 1,000,000 vouchers).
fn sorted_postings(vouchers: &SharedMap<VoucherId, Voucher>) -> Result<Rows<Posting>, StoreError> {
    for voucher in vouchers.values() {
        check_lines(voucher).map_err(StoreError::Encoding)?;
    }
    let mut by_day: BTreeMap<Date, Vec<&Voucher>> = BTreeMap::new();
    for voucher in vouchers.values() {
        by_day.entry(voucher.date).or_default().push(voucher);
    }
    Ok(by_day.into_values().flatten().flat_map(postings).collect())
}

/// Appends the postings of `voucher`: none when it is cancelled, otherwise one per ledger line.
pub(crate) fn postings_of(voucher: &Voucher, out: &mut Vec<Posting>) -> Result<(), String> {
    check_lines(voucher)?;
    out.extend(postings(voucher));
    Ok(())
}

/// Whether a voucher of this status has postings: a cancelled one keeps its number and has none.
fn has_postings(status: VoucherStatus) -> bool {
    match status {
        VoucherStatus::Cancelled => false,
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => true,
    }
}

/// Refuses a voucher with postings whose ledger line has a negative amount.
fn check_lines(voucher: &Voucher) -> Result<(), String> {
    if !has_postings(voucher.status) {
        return Ok(());
    }
    if voucher
        .ledger_lines
        .iter()
        .any(|line| line.amount.amount.is_negative())
    {
        return Err(format!(
            "voucher {:?} has a ledger line with a negative amount",
            voucher.id
        ));
    }
    Ok(())
}

/// The postings of a voucher [`check_lines`] accepts, in line order.
fn postings(voucher: &Voucher) -> impl Iterator<Item = Posting> + '_ {
    let lines = if has_postings(voucher.status) {
        &*voucher.ledger_lines
    } else {
        &[]
    };
    lines.iter().map(move |line| Posting {
        voucher: voucher.id,
        date: voucher.date,
        ledger: line.ledger,
        amount: line.amount,
        status: voucher.status,
        type_id: voucher.type_id,
    })
}

/// What an event does to one stored item.
#[derive(Clone, Copy)]
enum Op {
    /// The item must not exist yet.
    Insert,
    /// The item must exist; it is replaced.
    Replace,
    /// The item must exist; it is removed.
    Remove,
}

impl Op {
    /// [`Op::apply`] on the vouchers.
    fn apply_voucher(
        self,
        map: &mut SharedMap<VoucherId, Voucher>,
        id: VoucherId,
        value: Voucher,
    ) -> Result<(), String> {
        match self {
            Op::Insert => {
                if map.contains_key(&id) {
                    return Err(format!("voucher {id:?} is created twice"));
                }
                map.insert(id, value);
                Ok(())
            }
            Op::Replace => match map.get_mut(&id) {
                Some(slot) => {
                    *slot = value;
                    Ok(())
                }
                None => Err(format!("alter of voucher {id:?} which does not exist")),
            },
            Op::Remove => map
                .remove(&id)
                .map(|_| ())
                .ok_or_else(|| format!("delete of voucher {id:?} which does not exist")),
        }
    }

    fn apply<K: Ord + Copy + Debug, V>(
        self,
        map: &mut BTreeMap<K, V>,
        id: K,
        value: V,
        what: &str,
    ) -> Result<(), String> {
        match self {
            Op::Insert => match map.entry(id) {
                Entry::Occupied(_) => Err(format!("{what} {id:?} is created twice")),
                Entry::Vacant(slot) => {
                    slot.insert(value);
                    Ok(())
                }
            },
            Op::Replace => match map.get_mut(&id) {
                Some(slot) => {
                    *slot = value;
                    Ok(())
                }
                None => Err(format!("alter of {what} {id:?} which does not exist")),
            },
            Op::Remove => map
                .remove(&id)
                .map(|_| ())
                .ok_or_else(|| format!("delete of {what} {id:?} which does not exist")),
        }
    }
}

fn apply_master(masters: &mut Masters, snapshot: MasterSnapshot, op: Op) -> Result<(), String> {
    match snapshot {
        MasterSnapshot::Group(v) => op.apply(&mut masters.groups, v.id, v, "group"),
        MasterSnapshot::Ledger(v) => op.apply(&mut masters.ledgers, v.id, v, "ledger"),
        MasterSnapshot::VoucherType(v) => {
            op.apply(&mut masters.voucher_types, v.id, v, "voucher type")
        }
        MasterSnapshot::Unit(v) => op.apply(&mut masters.units, v.id, v, "unit"),
        MasterSnapshot::StockGroup(v) => {
            op.apply(&mut masters.stock_groups, v.id, v, "stock group")
        }
        MasterSnapshot::StockItem(v) => op.apply(&mut masters.stock_items, v.id, v, "stock item"),
        MasterSnapshot::Godown(v) => op.apply(&mut masters.godowns, v.id, v, "godown"),
        MasterSnapshot::Batch(v) => op.apply(&mut masters.batches, v.id, v, "batch"),
        MasterSnapshot::CostCategory(v) => {
            op.apply(&mut masters.cost_categories, v.id, v, "cost category")
        }
        MasterSnapshot::CostCentre(v) => {
            op.apply(&mut masters.cost_centres, v.id, v, "cost centre")
        }
        MasterSnapshot::Currency(v) => op.apply(&mut masters.currencies, v.id, v, "currency"),
        MasterSnapshot::LedgerCurrency(v) => op.apply(
            &mut masters.ledger_currencies,
            v.ledger,
            v,
            "ledger currency",
        ),
        MasterSnapshot::OpeningBills(v) => {
            op.apply(&mut masters.opening_bills, v.ledger, v, "opening bills")
        }
        MasterSnapshot::VoucherClasses(v) => op.apply(
            &mut masters.voucher_classes,
            v.voucher_type,
            v,
            "voucher classes",
        ),
        MasterSnapshot::CreditTerms(v) => {
            op.apply(&mut masters.credit_terms, v.ledger, v, "credit terms")
        }
    }
}

/// Kind and raw id of a master, to check that an alter keeps the identity.
fn master_key(snapshot: &MasterSnapshot) -> (&'static str, u64) {
    match snapshot {
        MasterSnapshot::Group(v) => ("group", v.id.0),
        MasterSnapshot::Ledger(v) => ("ledger", v.id.0),
        MasterSnapshot::VoucherType(v) => ("voucher type", v.id.0),
        MasterSnapshot::Unit(v) => ("unit", v.id.0),
        MasterSnapshot::StockGroup(v) => ("stock group", v.id.0),
        MasterSnapshot::StockItem(v) => ("stock item", v.id.0),
        MasterSnapshot::Godown(v) => ("godown", v.id.0),
        MasterSnapshot::Batch(v) => ("batch", v.id.0),
        MasterSnapshot::CostCategory(v) => ("cost category", v.id.0),
        MasterSnapshot::CostCentre(v) => ("cost centre", v.id.0),
        MasterSnapshot::Currency(v) => ("currency", v.id.0),
        MasterSnapshot::LedgerCurrency(v) => ("ledger currency", v.ledger.0),
        MasterSnapshot::OpeningBills(v) => ("opening bills", v.ledger.0),
        MasterSnapshot::VoucherClasses(v) => ("voucher classes", v.voucher_type.0),
        MasterSnapshot::CreditTerms(v) => ("credit terms", v.ledger.0),
    }
}
