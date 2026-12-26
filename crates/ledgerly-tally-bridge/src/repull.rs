//! A pull again into a company that was pulled before: the mapped export is compared with the
//! company by GUID, and only what changed is written.
//!
//! The other program's own import matches a voucher by its GUID ("Overwrite voucher when a
//! voucher with same GUID exists": "the existing voucher gets overwritten",
//! <https://help.tallysolutions.com/import-data-faq/>, read 2026-11-27) and replaces a master
//! already in the company under "Modify with new data"
//! (<https://help.tallysolutions.com/import-data-from-xml-json/>, read 2026-11-28). A pull again
//! does the same for the whole company:
//!
//! - an object of the export that the company holds (by GUID; a cost category or centre by name;
//!   a batch by item and name, as they carry no GUID) and that has not changed gives no event, so
//!   the same export pulled twice commits nothing;
//! - a changed one is altered in place and keeps its id. Fields the export does not carry keep
//!   the company's value: a ledger's aliases, bank and tax details, GST details when the export
//!   has none (round s48), each party detail the export has none of (a GSTIN with a warning, round
//!   s110), reserved role and ineligible-credit flag; a voucher type's numbering, abbreviation and
//!   settings; a unit's UQC; a stock item's date tracking, HSN and GST history when the export has
//!   none; its alternate unit, price lists, standard costs and standard selling prices, and a
//!   party's price level, where it has them here (the export's are added where it has none, and one
//!   that differs is named, round s111, the `prices` module); its
//!   "Applicable for Reverse Charge" when the export does not say it; a
//!   voucher's GSTIN of the company ([`crate::own_gstin`]), its place of supply, reverse charge, reference and reference date when set here (a
//!   missing one is taken from the export, round s79), its stored GST while what that was worked
//!   out on is unchanged, and the details no export carries (`kept_here`: its series and dates of
//!   supply and payment, a line's bank details, bank date and input credit mark, foreign
//!   currency amounts, a TDS or payroll working; a change to the amounts a bank date, foreign
//!   currency or a working rests on is refused);
//! - a new one is created, numbered after the company's highest id of its kind;
//! - an object the company holds with a GUID that the export no longer has is kept, with a
//!   warning; one made in the company (no GUID) is kept silently.
//!
//! A voucher in a locked period that only this version's fuller reading would change (its amounts
//! are the same) is kept as it is, with a warning. So is one whose tracking numbers an older pull did
//! not read (round s111, `crate::tracked`), and the warning says that its goods are still counted
//! twice.
//!
//! A voucher of the export that cannot be taken is left out and listed ([`crate::left_out`]); one the
//! books hold already stays as it is.
//!
//! Refused, with nothing written: a name the books would then hold twice (for example a ledger
//! of the export with the name of a ledger the company holds under another GUID), a GUID the
//! company holds twice, an export none of whose GUIDs the company holds (another company), a
//! voucher posted or changed on or before the lock date, and stock the books would refuse.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{BatchId, Date, StockItemId, TallyRef, Unsupported, VoucherId};
use ledgerly_model::cash_buyer::{PARTY_GSTIN_TAG, kept_gstin_note};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{Books, GstHistory, MasterSnapshot, Masters, Voucher};
use ledgerly_store::Event;

use crate::import::ImportWarning;
use crate::left_out::{LeftOutVoucher, take_out_refused, take_out_returned_twice};
use crate::mapping::{MapError, describe_voucher};
use crate::own_gstin::{OWN_GSTIN_TAG, OwnGstins};
use crate::same_goods::{forex_stays, only_numbered, unnumbered_note};

/// The events a pull again commits, and its warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rebased {
    /// Creations and alterations, by kind (masters, then vouchers).
    pub events: Vec<Event>,
    /// Objects the company holds with a GUID that the export no longer has.
    pub warnings: Vec<ImportWarning>,
    /// The vouchers of the export that were not taken, each with why.
    pub left_out: Vec<LeftOutVoucher>,
}

/// The export's objects, as its events leave them.
#[derive(Default)]
struct Fresh {
    masters: Masters,
    vouchers: SharedMap<VoucherId, Voucher>,
}

/// Compares the mapped export `events` (from [`crate::mapping::map_onto`] over `base`, with the
/// openings set) with `base` and returns what to commit. `lock` is the company's lock date.
/// `reverse_charge_unsaid` lists the stock items whose export does not say "Applicable for
/// Reverse Charge" ([`crate::mapping::Mapped::reverse_charge_unsaid`]): they keep the company's.
///
/// `gst_unread` lists the items with dated GST details that were not all taken
/// ([`crate::mapping::Mapped::gst_unread`]): the rates of an earlier reading of them go.
///
/// # Errors
/// [`Unsupported`] for the refusals in the module documentation.
pub fn rebase(
    events: Vec<Event>,
    reverse_charge_unsaid: &BTreeSet<StockItemId>,
    gst_unread: &BTreeMap<StockItemId, Vec<GstHistory>>,
    base: &Books,
    lock: Option<Date>,
) -> Result<Rebased, Unsupported> {
    rebase_leaving(
        events,
        reverse_charge_unsaid,
        gst_unread,
        base,
        lock,
        Vec::new(),
    )
}

/// [`rebase`] of an export of which `left_out` could not be read or mapped.
///
/// # Errors
/// As [`rebase`].
pub(crate) fn rebase_leaving(
    events: Vec<Event>,
    reverse_charge_unsaid: &BTreeSet<StockItemId>,
    gst_unread: &BTreeMap<StockItemId, Vec<GstHistory>>,
    base: &Books,
    lock: Option<Date>,
    mut left_out: Vec<LeftOutVoucher>,
) -> Result<Rebased, Unsupported> {
    check_base_guids(base)?;
    let mut fresh = coalesce(events)?;
    for id in reverse_charge_unsaid {
        if let (Some(f), Some(b)) = (
            fresh.masters.stock_items.get_mut(id),
            base.masters.stock_items.get(id),
        ) {
            f.reverse_charge = b.reverse_charge;
        }
    }
    let rates_kept = settle_rates(&mut fresh.masters, &base.masters, gst_unread);
    match_batches(&mut fresh, &base.masters);
    check_same_company(&fresh, base)?;
    let (fin, mut out) = diff_masters(&fresh.masters, &base.masters);
    let mut kept = registrations_kept(&fresh.masters, &base.masters);
    kept.extend(rates_kept);
    kept.extend(
        crate::prices::kept_against(&fresh.masters, &base.masters)
            .into_iter()
            .map(|(place, message)| ImportWarning { place, message }),
    );
    let mut vouchers = diff_vouchers(&fresh, base, &fin, lock, &mut out, &mut kept)?;
    check_names(&fin)?;
    let refused = take_out_of(&fin, &mut vouchers, &fresh, base)?;
    mark_kept(&mut left_out, &fresh, base);
    out.retain(|e| {
        !matches!(e, Event::VoucherPosted(v) | Event::VoucherAltered { after: v, .. }
            if refused.contains_key(&v.id))
    });
    left_out.extend(refused.into_iter().map(|(id, left)| LeftOutVoucher {
        kept: base.vouchers.contains_key(&id),
        ..left
    }));
    Ok(Rebased {
        events: out,
        warnings: missing(&fresh, base, &left_out)
            .into_iter()
            .chain(addresses_not_taken(&fresh, base))
            .chain(kept)
            .collect(),
        left_out,
    })
}

/// Takes out of `vouchers`, the books as the pull again leaves them, what the export brought and the
/// books would count twice or refuse to load, each with why; the version held stands in its place.
fn take_out_of(
    fin: &Masters,
    vouchers: &mut SharedMap<VoucherId, Voucher>,
    fresh: &Fresh,
    base: &Books,
) -> Result<BTreeMap<VoucherId, LeftOutVoucher>, Unsupported> {
    let mut refused = take_out_returned_twice(
        fin,
        vouchers,
        |id| base.vouchers.get(&id).cloned(),
        |id| fresh.vouchers.contains_key(&id),
    );
    let more = take_out_refused(
        fin,
        vouchers,
        |id| base.vouchers.get(&id).cloned(),
        |id| fresh.vouchers.contains_key(&id),
    )
    .map_err(|e| {
        let (what, reason) = match e {
            MapError::Unsupported { what, reason } => (what, reason),
            other @ (MapError::UnknownParent { .. }
            | MapError::GroupCycle { .. }
            | MapError::LedgerWithoutGroup { .. }
            | MapError::DuplicateName { .. }
            | MapError::DuplicateGuid { .. }
            | MapError::MissingGuid { .. }
            | MapError::UnknownReservedName { .. }
            | MapError::ReservedGroupMoved { .. }
            | MapError::UnknownLedger { .. }
            | MapError::UnknownVoucherType { .. }
            | MapError::BillSumMismatch { .. }
            | MapError::BadValue { .. }
            | MapError::UnknownMaster { .. }
            | MapError::Read { .. }
            | MapError::CostSumMismatch { .. }
            | MapError::Money { .. }
            | MapError::IdOverflow { .. }) => {
                ("the stock of the vouchers".to_owned(), other.to_string())
            }
        };
        Unsupported {
            what: format!("Pull again: {what}"),
            reason: format!("{reason}. Nothing was imported."),
        }
    })?;
    refused.extend(more);
    Ok(refused)
}

/// Marks the vouchers of `left_out` that the books hold. One whose GUID another voucher of the
/// export was taken with is not the one they hold.
fn mark_kept(left_out: &mut [LeftOutVoucher], fresh: &Fresh, base: &Books) {
    let held: BTreeSet<&str> = base
        .vouchers
        .iter()
        .filter(|(id, _)| !fresh.vouchers.contains_key(id))
        .filter_map(|(_, v)| v.tally.as_ref().map(|t| t.guid.as_str()))
        .collect();
    for left in left_out {
        left.kept = left.guid.as_deref().is_some_and(|g| held.contains(g));
    }
}

/// The masters the books hold after the pull again, and the events that get them there, by kind.
fn diff_masters(f: &Masters, b: &Masters) -> (Masters, Vec<Event>) {
    let mut out = Vec::new();
    let mut fin = b.clone();
    macro_rules! kind {
        ($field:ident, $merge:path, $variant:ident) => {
            diff(
                &f.$field,
                &b.$field,
                &mut fin.$field,
                $merge,
                MasterSnapshot::$variant,
                &mut out,
            )
        };
    }
    kind!(groups, merge::group, Group);
    kind!(units, merge::unit, Unit);
    kind!(stock_groups, merge::stock_group, StockGroup);
    kind!(godowns, merge::godown, Godown);
    kind!(cost_categories, merge::fresh, CostCategory);
    kind!(cost_centres, merge::fresh, CostCentre);
    kind!(stock_items, merge::stock_item, StockItem);
    kind!(batches, merge::batch, Batch);
    kind!(ledgers, merge::ledger, Ledger);
    kind!(voucher_types, merge::voucher_type, VoucherType);
    (fin, out)
}

/// Gives each item of the export that the books hold the dated GST rates it ends up with
/// ([`crate::kept_here::rates`]), with a warning for each that is to be checked.
fn settle_rates(
    fresh: &mut Masters,
    base: &Masters,
    unread: &BTreeMap<StockItemId, Vec<GstHistory>>,
) -> Vec<ImportWarning> {
    let mut out = Vec::new();
    for (id, item) in &mut fresh.stock_items {
        let Some(held) = base.stock_items.get(id) else {
            continue;
        };
        let given = std::mem::take(&mut item.gst_history);
        let all = unread.get(id).map(Vec::as_slice);
        let (rates, note) = crate::kept_here::rates(&held.gst_history, given, all);
        item.gst_history = rates;
        out.extend(note.map(|message| ImportWarning {
            place: format!("stock item '{}'", item.name),
            message,
        }));
    }
    out
}

/// A warning for each party whose GSTIN or UIN the books hold and the export calls unregistered.
fn registrations_kept(fresh: &Masters, base: &Masters) -> Vec<ImportWarning> {
    base.ledgers
        .iter()
        .filter_map(|(id, held)| {
            let given = fresh.ledgers.get(id)?.party.as_ref()?;
            let message = crate::kept_here::registration_note(held.party.as_ref()?, given)?;
            Some(ImportWarning {
                place: format!("ledger '{}'", held.name),
                message,
            })
        })
        .collect()
}

/// The voucher the books hold after the pull again: the export's `fresh`, with what `before` holds
/// that no export carries ([`crate::kept_here`]). A detail that has no line left is added to `kept`.
fn merged(
    masters: &Masters,
    before: &Voucher,
    fresh: &Voucher,
    kept: &mut Vec<ImportWarning>,
) -> Result<Voucher, Unsupported> {
    let mut after = merge::voucher(before, fresh);
    if !before.rare.forex.is_empty() && after.rare.forex.is_empty() {
        keep_line_layout(before, &mut after);
    }
    let notes =
        crate::kept_here::keep(masters, before, &mut after).map_err(|reason| Unsupported {
            what: format!("Pull again: {}", describe_voucher(masters, before)),
            reason: format!("{reason}. Nothing was imported."),
        })?;
    // The stored GST was worked out here on what the voucher held. Once that changes it is another
    // invoice's tax, and the returns work the pulled voucher out from its lines.
    if before.gst.is_some() && !crate::kept_here::same_supply(masters, before, &after) {
        after.gst = None;
    }
    kept.extend(notes.into_iter().map(|message| ImportWarning {
        place: describe_voucher(masters, before),
        message,
    }));
    Ok(with_needed_gstin(masters, before, after))
}

/// The vouchers the books hold after the pull again; pushes the postings and alterations.
fn diff_vouchers(
    fresh: &Fresh,
    base: &Books,
    fin: &Masters,
    lock: Option<Date>,
    out: &mut Vec<Event>,
    kept: &mut Vec<ImportWarning>,
) -> Result<SharedMap<VoucherId, Voucher>, Unsupported> {
    let mut vouchers = base.vouchers.clone();
    let mut own = OwnGstins::default();
    for (id, v) in &fresh.vouchers {
        if let Some(before) = base.vouchers.get(id) {
            if let Some(note) = splits_foreign_items(fin, before, v, &fresh.vouchers) {
                kept.push(note);
                continue;
            }
            let mut notes = Vec::new();
            let mut after = merged(fin, before, v, &mut notes)?;
            own.record(&base.company, &mut after, Some(before), || {
                describe_voucher(fin, before)
            });
            if after != *before {
                if lock.is_some_and(|until| before.date <= until)
                    && read_differently_only(fin, before, &after)
                {
                    kept.push(ImportWarning {
                        place: describe_voucher(fin, before),
                        message: locked_note(fin, before, &after, &fresh.vouchers),
                    });
                    continue;
                }
                check_lock(fin, before, lock)?;
                check_lock(fin, &after, lock)?;
                out.push(Event::VoucherAltered {
                    before: before.clone(),
                    after: after.clone(),
                });
                vouchers.insert(*id, after);
            }
            kept.extend(notes);
        } else {
            check_lock(fin, v, lock)?;
            let mut v = v.clone();
            own.record(&base.company, &mut v, None, String::new);
            out.push(Event::VoucherPosted(v.clone()));
            vouchers.insert(*id, v);
        }
    }
    kept.extend(own.warnings());
    Ok(vouchers)
}

/// `after` without the voucher's own party GSTIN when `before` holds none and no return needs it.
///
/// The pull asks for it since round s110. A voucher pulled before has none, and altering every
/// such voucher would rewrite the books for a detail its party ledger gives already. A sale whose
/// party does not have that GSTIN gets it, because GSTR-1 holds the sale back or names it by it; so
/// does such a purchase, whose supplier's GSTR-2B row stays unmatched.
fn with_needed_gstin(masters: &Masters, before: &Voucher, mut after: Voucher) -> Voucher {
    let held = before.rare.extra.contains_key(PARTY_GSTIN_TAG);
    let base = masters.voucher_types.get(&after.type_id).map(|t| t.base);
    let needed = base.is_some_and(|b| kept_gstin_note(masters, b, &after).is_some());
    if !held && !needed && after.rare.extra.contains_key(PARTY_GSTIN_TAG) {
        after.rare.extra.remove(PARTY_GSTIN_TAG);
        after.rare.shrink();
    }
    after
}

/// Why a voucher of a locked period that [`read_differently_only`] is kept as it is.
fn locked_note(
    masters: &Masters,
    before: &Voucher,
    after: &Voucher,
    export: &SharedMap<VoucherId, Voucher>,
) -> String {
    let mut message = "this version reads the voucher's details more fully than when it was \
                       imported, but the books are locked for its date, so it was kept as it is. \
                       Its amounts are the same. Unlock the period and pull again to update it"
        .to_owned();
    if only_numbered(masters, before, after) {
        message.push_str(". ");
        message.push_str(&unnumbered_note(masters, after, export));
    }
    message
}

/// Why `before` stays as it is although nothing is locked: the export's tracking numbers split a line
/// whose amount in a foreign currency was entered here, and that amount belongs to the whole line.
fn splits_foreign_items(
    masters: &Masters,
    before: &Voucher,
    given: &Voucher,
    export: &SharedMap<VoucherId, Voucher>,
) -> Option<ImportWarning> {
    let entered = !before.rare.forex.is_empty() && given.rare.forex.is_empty();
    if !entered || !only_numbered(masters, before, given) {
        return None;
    }
    let mut laid_out = given.clone();
    keep_line_layout(before, &mut laid_out);
    if before.ledger_lines != laid_out.ledger_lines || forex_stays(masters, before, &laid_out) {
        return None;
    }
    Some(ImportWarning {
        place: describe_voucher(masters, before),
        message: format!(
            "its items have amounts in a foreign currency entered here, and the tracking numbers of \
             the export split those lines, so it was kept as it is. Enter the tracking numbers \
             here. {}",
            unnumbered_note(masters, given, export)
        ),
    })
}

/// Whether `after` differs from `before` only in what a newer reading of the same export adds:
/// that a debit note was raised on a customer, items of one ledger on one line, an item's own cost
/// centres, a buyer's GSTIN that its party does not have, which of the company's GSTINs it
/// belongs to (round s110), and the tracking numbers of its goods (round s111). A lock on the period must not refuse the whole pull for that.
fn read_differently_only(masters: &Masters, before: &Voucher, after: &Voucher) -> bool {
    let mut same = after.clone();
    if only_numbered(masters, before, after) {
        same.inventory_lines.clone_from(&before.inventory_lines);
    }
    same.rare.customer_debit_note = before.rare.customer_debit_note;
    if !before.rare.extra.contains_key(PARTY_GSTIN_TAG) {
        same.rare.extra.remove(PARTY_GSTIN_TAG);
    }
    if before.rare.gst_registration.is_none() && same.rare.gst_registration.is_some() {
        same.rare.gst_registration = None;
        if let Some(tag) = before.rare.extra.get(OWN_GSTIN_TAG) {
            same.rare
                .extra
                .with_map(|m| m.insert(OWN_GSTIN_TAG.to_owned(), tag.clone()));
        }
    }
    if !before
        .rare
        .extra
        .keys()
        .any(|k| crate::tracked::is_kept_number(k))
    {
        let read: Vec<String> = same
            .rare
            .extra
            .keys()
            .filter(|k| crate::tracked::is_kept_number(k))
            .cloned()
            .collect();
        for key in read {
            same.rare.extra.remove(&key);
        }
    }
    same.rare.shrink();
    keep_line_layout(before, &mut same);
    same == *before
}

/// Gives `v` the lines of `before` as they are laid out there, when both post the same amounts,
/// bills and cost centres to the same ledgers: books pulled before round s110 hold one ledger line
/// per item. A voucher's foreign amounts are kept by the position of their line, so they need it.
fn keep_line_layout(before: &Voucher, v: &mut Voucher) {
    if !crate::same_ledger::same_postings(&before.ledger_lines, &v.ledger_lines) {
        return;
    }
    v.ledger_lines.clone_from(&before.ledger_lines);
    for (line, held) in v.inventory_lines.iter_mut().zip(&before.inventory_lines) {
        if held.refs.cost.is_empty() {
            line.refs.cost.clone_from(&held.refs.cost);
        }
    }
}

/// Creates what `fresh` holds that `base` does not, and alters what `merge(base, fresh)` changes.
fn diff<K: Ord + Copy, V: Clone + PartialEq>(
    fresh: &BTreeMap<K, V>,
    base: &BTreeMap<K, V>,
    fin: &mut BTreeMap<K, V>,
    merge: fn(&V, &V) -> V,
    wrap: fn(V) -> MasterSnapshot,
    out: &mut Vec<Event>,
) {
    for (id, f) in fresh {
        if let Some(b) = base.get(id) {
            let after = merge(b, f);
            if after != *b {
                out.push(Event::MasterAltered {
                    before: wrap(b.clone()),
                    after: wrap(after.clone()),
                });
                fin.insert(*id, after);
            }
        } else {
            out.push(Event::MasterCreated(wrap(f.clone())));
            fin.insert(*id, f.clone());
        }
    }
}

/// The masters and vouchers `base` holds once `events` of an import are written, for checks made
/// before writing them. Postings and stock movements are left as they are in `base`.
#[must_use]
pub fn books_after(base: &Books, events: &[Event]) -> Books {
    let mut out = base.clone();
    for event in events {
        if let Event::MasterDeleted(MasterSnapshot::Ledger(l)) = event {
            out.masters.ledgers.remove(&l.id);
        } else if let Event::MasterCreated(m) | Event::MasterAltered { after: m, .. } = event {
            put(&mut out.masters, m.clone());
        } else if let Event::VoucherPosted(v) | Event::VoucherAltered { after: v, .. } = event {
            out.vouchers.insert(v.id, v.clone());
        }
    }
    out
}

/// The objects `events` leave, applied in order to an empty company.
fn coalesce(events: Vec<Event>) -> Result<Fresh, Unsupported> {
    let mut fresh = Fresh::default();
    for event in events {
        match event {
            Event::MasterCreated(m) | Event::MasterAltered { after: m, .. } => {
                put(&mut fresh.masters, m);
            }
            Event::VoucherPosted(v) | Event::VoucherAltered { after: v, .. } => {
                fresh.vouchers.insert(v.id, v);
            }
            other @ (Event::MasterDeleted(_)
            | Event::VoucherCancelled { .. }
            | Event::VoucherDeleted { .. }
            | Event::SettingChanged { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::EDocRecorded(_)) => {
                return Err(Unsupported {
                    what: "Pull again".to_owned(),
                    reason: format!(
                        "the mapping gave an event a pull again does not apply ({other:?}). \
                         Nothing was imported."
                    ),
                });
            }
        }
    }
    Ok(fresh)
}

fn put(m: &mut Masters, snapshot: MasterSnapshot) {
    match snapshot {
        MasterSnapshot::Group(x) => {
            m.groups.insert(x.id, x);
        }
        MasterSnapshot::Ledger(x) => {
            m.ledgers.insert(x.id, x);
        }
        MasterSnapshot::VoucherType(x) => {
            m.voucher_types.insert(x.id, x);
        }
        MasterSnapshot::Unit(x) => {
            m.units.insert(x.id, x);
        }
        MasterSnapshot::StockGroup(x) => {
            m.stock_groups.insert(x.id, x);
        }
        MasterSnapshot::StockItem(x) => {
            m.stock_items.insert(x.id, x);
        }
        MasterSnapshot::Godown(x) => {
            m.godowns.insert(x.id, x);
        }
        MasterSnapshot::Batch(x) => {
            m.batches.insert(x.id, x);
        }
        MasterSnapshot::CostCategory(x) => {
            m.cost_categories.insert(x.id, x);
        }
        MasterSnapshot::CostCentre(x) => {
            m.cost_centres.insert(x.id, x);
        }
        MasterSnapshot::Currency(x) => {
            m.currencies.insert(x.id, x);
        }
        MasterSnapshot::LedgerCurrency(x) => {
            m.ledger_currencies.insert(x.ledger, x);
        }
        MasterSnapshot::OpeningBills(x) => {
            m.opening_bills.insert(x.ledger, x);
        }
        MasterSnapshot::VoucherClasses(x) => {
            m.voucher_classes.insert(x.voucher_type, x);
        }
        MasterSnapshot::CreditTerms(x) => {
            m.credit_terms.insert(x.ledger, x);
        }
    }
}

/// Gives each batch of the export that the company holds (same item and name) the company's id,
/// in the batches, the item openings and the voucher allocations.
fn match_batches(fresh: &mut Fresh, base: &Masters) {
    let held: BTreeMap<(u64, &str), BatchId> = base
        .batches
        .values()
        .map(|b| ((b.item.0, b.name.as_str()), b.id))
        .collect();
    let remap: BTreeMap<BatchId, BatchId> = fresh
        .masters
        .batches
        .values()
        .filter_map(|b| {
            held.get(&(b.item.0, b.name.as_str()))
                .filter(|&&id| id != b.id)
                .map(|&id| (b.id, id))
        })
        .collect();
    if remap.is_empty() {
        return;
    }
    let to = |id: &mut Option<BatchId>| {
        if let Some(new) = id.and_then(|old| remap.get(&old)) {
            *id = Some(*new);
        }
    };
    fresh.masters.batches = std::mem::take(&mut fresh.masters.batches)
        .into_values()
        .map(|mut b| {
            if let Some(new) = remap.get(&b.id) {
                b.id = *new;
            }
            (b.id, b)
        })
        .collect();
    for item in fresh.masters.stock_items.values_mut() {
        for opening in &mut item.opening {
            to(&mut opening.batch);
        }
    }
    for v in fresh.vouchers.values_mut() {
        for line in &mut v.inventory_lines {
            for allocation in &mut line.godowns {
                to(&mut allocation.batch);
            }
        }
    }
}

/// Every GUID the company holds, with what holds it.
fn base_guids(base: &Books) -> Vec<(String, String)> {
    let m = &base.masters;
    let mut all: Vec<(Option<&TallyRef>, String)> = Vec::new();
    all.extend(
        m.groups
            .values()
            .map(|x| (x.tally.as_ref(), format!("group '{}'", x.name))),
    );
    all.extend(
        m.ledgers
            .values()
            .map(|x| (x.tally.as_ref(), format!("ledger '{}'", x.name))),
    );
    all.extend(
        m.voucher_types
            .values()
            .map(|x| (x.tally.as_ref(), format!("voucher type '{}'", x.name))),
    );
    all.extend(
        m.units
            .values()
            .map(|x| (x.tally.as_ref(), format!("unit '{}'", x.symbol))),
    );
    all.extend(
        m.stock_groups
            .values()
            .map(|x| (x.tally.as_ref(), format!("stock group '{}'", x.name))),
    );
    all.extend(
        m.godowns
            .values()
            .map(|x| (x.tally.as_ref(), format!("godown '{}'", x.name))),
    );
    all.extend(
        m.stock_items
            .values()
            .map(|x| (x.tally.as_ref(), format!("stock item '{}'", x.name))),
    );
    all.extend(
        base.vouchers
            .values()
            .map(|v| (v.tally.as_deref(), describe_voucher(m, v))),
    );
    all.into_iter()
        .filter_map(|(t, what)| t.map(|t| (t.guid.clone(), what)))
        .collect()
}

/// Whether the company holds any GUID, that is, was pulled or imported from the other program.
#[must_use]
pub fn holds_guids(base: &Books) -> bool {
    !base_guids(base).is_empty()
}

fn check_base_guids(base: &Books) -> Result<(), Unsupported> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (guid, what) in base_guids(base) {
        if let Some(first) = seen.insert(guid.clone(), what.clone()) {
            return Err(Unsupported {
                what: format!("Pull again: {first} and {what}"),
                reason: format!(
                    "both carry the other program's GUID {guid}, so the export cannot be matched \
                     to the books. Nothing was imported."
                ),
            });
        }
    }
    Ok(())
}

/// Refuses an export none of whose GUIDs the company holds.
fn check_same_company(fresh: &Fresh, base: &Books) -> Result<(), Unsupported> {
    let held: BTreeSet<String> = base_guids(base).into_iter().map(|(g, _)| g).collect();
    let m = &fresh.masters;
    let mut guids = m
        .groups
        .values()
        .filter_map(|x| x.tally.as_ref())
        .chain(m.ledgers.values().filter_map(|x| x.tally.as_ref()))
        .chain(m.voucher_types.values().filter_map(|x| x.tally.as_ref()))
        .chain(m.units.values().filter_map(|x| x.tally.as_ref()))
        .chain(m.stock_groups.values().filter_map(|x| x.tally.as_ref()))
        .chain(m.godowns.values().filter_map(|x| x.tally.as_ref()))
        .chain(m.stock_items.values().filter_map(|x| x.tally.as_ref()))
        .chain(fresh.vouchers.values().filter_map(|x| x.tally.as_deref()));
    if guids.any(|t| held.contains(&t.guid)) {
        return Ok(());
    }
    Err(Unsupported {
        what: "Pull again".to_owned(),
        reason: "none of the masters or vouchers in the export are in these books, so it looks \
                 like another company of the other program. Nothing was imported."
            .to_owned(),
    })
}

fn check_lock(m: &Masters, v: &Voucher, lock: Option<Date>) -> Result<(), Unsupported> {
    match lock {
        Some(until) if v.date <= until => Err(Unsupported {
            what: format!("Pull again: {}", describe_voucher(m, v)),
            reason: format!(
                "the books are locked up to {until}, and the export would post or change this \
                 voucher. Nothing was imported."
            ),
        }),
        Some(_) | None => Ok(()),
    }
}

/// Refuses books that would hold two masters of one kind with one name.
fn check_names(m: &Masters) -> Result<(), Unsupported> {
    fn once<'a>(kind: &str, names: impl Iterator<Item = &'a str>) -> Result<(), Unsupported> {
        let mut seen = BTreeSet::new();
        for name in names {
            if !seen.insert(name) {
                return Err(Unsupported {
                    what: format!("Pull again: {kind} '{name}'"),
                    reason: format!(
                        "the books would hold two {kind}s of this name: one of them is not the \
                         same object in the other program (another GUID). Rename one of them and \
                         pull again. Nothing was imported."
                    ),
                });
            }
        }
        Ok(())
    }
    once("group", m.groups.values().map(|x| x.name.as_str()))?;
    once("ledger", m.ledgers.values().map(|x| x.name.as_str()))?;
    once(
        "voucher type",
        m.voucher_types.values().map(|x| x.name.as_str()),
    )?;
    once("unit", m.units.values().map(|x| x.symbol.as_str()))?;
    once(
        "stock group",
        m.stock_groups.values().map(|x| x.name.as_str()),
    )?;
    once(
        "stock item",
        m.stock_items.values().map(|x| x.name.as_str()),
    )?;
    once("godown", m.godowns.values().map(|x| x.name.as_str()))?;
    once(
        "cost category",
        m.cost_categories.values().map(|x| x.name.as_str()),
    )?;
    once(
        "cost centre",
        m.cost_centres.values().map(|x| x.name.as_str()),
    )
}

/// A warning for each party whose address in the export was not taken
/// ([`crate::party_history::address_not_taken`]).
fn addresses_not_taken(fresh: &Fresh, base: &Books) -> Vec<ImportWarning> {
    let (f, b) = (&fresh.masters, &base.masters);
    b.ledgers
        .iter()
        .filter_map(|(id, ledger)| {
            let given = f.ledgers.get(id)?.party.as_ref()?;
            let message = crate::party_history::address_not_taken(ledger.party.as_ref()?, given)?;
            Some(ImportWarning {
                place: format!("ledger '{}'", ledger.name),
                message,
            })
        })
        .collect()
}

/// A warning for each object the company holds with a GUID that the export no longer has. The export
/// still has the vouchers `left_out`.
fn missing(fresh: &Fresh, base: &Books, left_out: &[LeftOutVoucher]) -> Vec<ImportWarning> {
    fn gone<K: Ord, V>(
        fresh: &BTreeMap<K, V>,
        base: &BTreeMap<K, V>,
        tally: fn(&V) -> Option<&TallyRef>,
        what: impl Fn(&V) -> String,
        out: &mut Vec<ImportWarning>,
    ) {
        for (id, v) in base {
            if tally(v).is_some() && !fresh.contains_key(id) {
                out.push(ImportWarning {
                    place: what(v),
                    message: "it is no longer in the other program's export; it was kept in \
                              these books"
                        .to_owned(),
                });
            }
        }
    }
    let (f, b) = (&fresh.masters, &base.masters);
    let mut out = Vec::new();
    gone(
        &f.groups,
        &b.groups,
        |x| x.tally.as_ref(),
        |x| format!("group '{}'", x.name),
        &mut out,
    );
    gone(
        &f.units,
        &b.units,
        |x| x.tally.as_ref(),
        |x| format!("unit '{}'", x.symbol),
        &mut out,
    );
    gone(
        &f.stock_groups,
        &b.stock_groups,
        |x| x.tally.as_ref(),
        |x| format!("stock group '{}'", x.name),
        &mut out,
    );
    gone(
        &f.godowns,
        &b.godowns,
        |x| x.tally.as_ref(),
        |x| format!("godown '{}'", x.name),
        &mut out,
    );
    gone(
        &f.stock_items,
        &b.stock_items,
        |x| x.tally.as_ref(),
        |x| format!("stock item '{}'", x.name),
        &mut out,
    );
    gone(
        &f.ledgers,
        &b.ledgers,
        |x| x.tally.as_ref(),
        |x| format!("ledger '{}'", x.name),
        &mut out,
    );
    gone(
        &f.voucher_types,
        &b.voucher_types,
        |x| x.tally.as_ref(),
        |x| format!("voucher type '{}'", x.name),
        &mut out,
    );
    out.extend(vouchers_gone(fresh, base, left_out));
    out
}

/// The part of [`missing`] about vouchers.
fn vouchers_gone(fresh: &Fresh, base: &Books, left_out: &[LeftOutVoucher]) -> Vec<ImportWarning> {
    let mut out = Vec::new();
    let there: BTreeSet<&str> = left_out.iter().filter_map(|l| l.guid.as_deref()).collect();
    for (id, v) in &base.vouchers {
        if let Some(t) = &v.tally
            && !fresh.vouchers.contains_key(id)
            && !there.contains(t.guid.as_str())
        {
            out.push(ImportWarning {
                place: describe_voucher(&base.masters, v),
                message: "it is no longer in the other program's export; it was kept in these \
                          books"
                    .to_owned(),
            });
        }
    }
    out
}

/// How a changed object is merged: the export's fields, with the company's for what the export
/// does not carry (see the module documentation). Each takes `(company, export)`.
mod merge {
    use ledgerly_model::{
        Batch, Godown, Group, Ledger, StockGroup, StockItem, Unit, Voucher, VoucherType,
    };

    pub(super) fn fresh<V: Clone>(_base: &V, fresh: &V) -> V {
        fresh.clone()
    }

    pub(super) fn godown(base: &Godown, fresh: &Godown) -> Godown {
        Godown {
            gst_place: base.gst_place.clone(),
            ..fresh.clone()
        }
    }

    pub(super) fn group(base: &Group, fresh: &Group) -> Group {
        Group {
            aliases: base.aliases.clone(),
            reserved: base.reserved.or(fresh.reserved),
            nature: base.nature.or(fresh.nature),
            affects_gross_profit: base.affects_gross_profit || fresh.affects_gross_profit,
            ineligible_itc: base.ineligible_itc,
            ..fresh.clone()
        }
    }

    pub(super) fn ledger(base: &Ledger, fresh: &Ledger) -> Ledger {
        let mut party = match (&fresh.party, &base.party) {
            (Some(f), Some(b)) => Some(crate::kept_here::party(b, f.clone())),
            (Some(f), None) => Some(f.clone()),
            (None, kept) => kept.clone(),
        };
        if let Some(p) = &mut party {
            let held = crate::prices::level_of(base.party.as_ref());
            let given = crate::prices::level_of(fresh.party.as_ref());
            p.price_level = crate::prices::keep_level(held, given).0;
        }
        Ledger {
            aliases: base.aliases.clone(),
            bill_wise: match (&base.bill_wise, &fresh.bill_wise) {
                (Some(kept), Some(_)) => Some(*kept),
                (None | Some(_), other) => *other,
            },
            party,
            bank: base.bank.clone(),
            // Round s78: the type the user set is kept; one the company lacks is taken from the
            // export.
            tax: base.tax.or(fresh.tax),
            // Round s48: the export's GST details when it gives them (`stock::ledger_gst`), the
            // company's otherwise.
            gst: fresh.gst.clone().or_else(|| base.gst.clone()),
            reserved: base.reserved.or(fresh.reserved),
            ineligible_itc: base.ineligible_itc,
            // The pull carries no closing values, so the ones entered here are kept (round s100).
            closing_values: base.closing_values.clone(),
            ..fresh.clone()
        }
    }

    pub(super) fn voucher_type(base: &VoucherType, fresh: &VoucherType) -> VoucherType {
        VoucherType {
            abbreviation: base.abbreviation.clone(),
            numbering: base.numbering.clone(),
            active: base.active,
            // The pull carries neither (round s110): the mapping sets them the same for every type.
            print_after_save: base.print_after_save,
            renumber: base.renumber,
            ..fresh.clone()
        }
    }

    pub(super) fn unit(base: &Unit, fresh: &Unit) -> Unit {
        Unit {
            uqc: fresh.uqc.clone().or_else(|| base.uqc.clone()),
            ..fresh.clone()
        }
    }

    pub(super) fn stock_group(base: &StockGroup, fresh: &StockGroup) -> StockGroup {
        StockGroup {
            ineligible_itc: base.ineligible_itc,
            ..fresh.clone()
        }
    }

    pub(super) fn stock_item(base: &StockItem, fresh: &StockItem) -> StockItem {
        let mut priced = fresh.clone();
        // What is not taken of the export's prices is named by the caller.
        drop(crate::prices::keep(base, &mut priced));
        StockItem {
            aliases: if fresh.aliases.is_empty() {
                base.aliases.clone()
            } else {
                fresh.aliases.clone()
            },
            alt_unit: crate::prices::keep_alternate(base.alt_unit, fresh.alt_unit).0,
            hsn: fresh.hsn.clone().or_else(|| base.hsn.clone()),
            // The company's when the export says nothing of them: settled before (`rebase`).
            gst_history: fresh.gst_history.clone(),
            standard_costs: priced.standard_costs,
            ineligible_itc: base.ineligible_itc,
            // Round s111: the export's lists and rates are added to the ones here, which stay.
            prices: priced.prices,
            standard_prices: priced.standard_prices,
            // The pull reads no bill of materials (round s25), so the ones entered here are kept.
            boms: base.boms.clone(),
            batches_enabled: base.batches_enabled || fresh.batches_enabled,
            // Round s111: a setting the export has on is taken, and one on here stays on.
            track_mfg_date: base.track_mfg_date || fresh.track_mfg_date,
            use_expiry_dates: base.use_expiry_dates || fresh.use_expiry_dates,
            ..fresh.clone()
        }
    }

    pub(super) fn batch(base: &Batch, fresh: &Batch) -> Batch {
        Batch {
            mfg: fresh.mfg.or(base.mfg),
            expiry: fresh.expiry.or(base.expiry),
            ..fresh.clone()
        }
    }

    pub(super) fn voucher(base: &Voucher, fresh: &Voucher) -> Voucher {
        Voucher {
            // A value set here is kept; a missing one is taken from the export (round s79).
            place_of_supply: base.place_of_supply.or(fresh.place_of_supply),
            reverse_charge: base.reverse_charge || fresh.reverse_charge,
            reference: base.reference.clone().or_else(|| fresh.reference.clone()),
            reference_date: base.reference_date.or(fresh.reference_date),
            gst: base.gst.clone(),
            ..fresh.clone()
        }
    }
}
