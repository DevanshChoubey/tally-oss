//! Keeping loaded [`Books`] current as events are committed, without reading the whole log again.
//!
//! [`follow`] applies the committed events to the books with the replay rules of [`crate::load`],
//! so the result is what [`crate::Store::load_books`] would give (the API compares the two after
//! every commit in a debug build). It returns [`Followed::Reload`] when only a full load can tell:
//! the caller then loads again.

use std::collections::BTreeSet;

use ledgerly_core::{Date, StockItemId, VoucherId};
use ledgerly_model::shared_rows::{Rows, SharedMap};
use ledgerly_model::{BaseVoucherKind, Books, Masters, StockMove, Voucher};

use crate::commit::COMPANY_RECORD_KEY;
use crate::load::{Replay, postings_of};
use crate::stock_load::{moves_from_vouchers, plain_moves};
use crate::{Event, StoreError};

/// What [`follow`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Followed {
    /// The books are current.
    Current,
    /// The books must be loaded from the log again; what they hold now is not to be used.
    Reload,
}

/// Brings `books` (loaded with no period) up to date with `events`, the ones committed since.
///
/// # Errors
/// [`StoreError::Encoding`] when an event does not fit the books. They are then not to be used.
pub fn follow(books: &mut Books, events: &[Event]) -> Result<Followed, StoreError> {
    let touched = touched(events);
    let mut items = items_of(books, &touched);
    for id in &touched {
        drop_rows(books, *id);
    }
    let mut state = Replay {
        masters: std::mem::take(&mut books.masters),
        vouchers: std::mem::take(&mut books.vouchers),
    };
    for event in events {
        state.apply(event.clone()).map_err(StoreError::Encoding)?;
        if let Event::SettingChanged { key, after, .. } = event
            && key == COMPANY_RECORD_KEY
        {
            books.company = serde_json::from_str(after)
                .map_err(|e| StoreError::Encoding(format!("company record: {e}")))?;
        }
    }
    books.masters = state.masters;
    books.vouchers = state.vouchers;
    items.append(&mut items_of(books, &touched));
    if changes_stock_masters(events) {
        return Ok(Followed::Reload);
    }
    // A count of one of the items found what the movements before it had left, so its shortage may
    // be another now. The movements are then worked out again from the vouchers held, as a load
    // does; reading the whole file for it made every stock entry of a company that counts its
    // stock as slow as opening it.
    let recount = counts_any_of(&books.masters, &books.vouchers, &items);
    for id in &touched {
        if !add_rows(books, *id, !recount)? {
            return Ok(Followed::Reload);
        }
    }
    if recount {
        let Ok(moves) = projected(books) else {
            return Ok(Followed::Reload);
        };
        books.stock_moves = moves;
    }
    Ok(Followed::Current)
}

/// The stock movements in the books that their vouchers and masters give.
fn projected(books: &Books) -> Result<Rows<StockMove>, StoreError> {
    let mut moves = moves_from_vouchers(&books.masters, &books.vouchers)?;
    moves.retain(|m| crate::stock_load::counts_in_books(m.status));
    Ok(moves.into())
}

/// The books as `events` would leave them, when the events change a voucher with stock lines (one
/// that has them before or after); `None` when they change none. Nothing is written, and `books`
/// stay as they are: the copy shares what the events do not touch.
///
/// # Errors
/// [`StoreError::Encoding`] when an event does not fit the books; [`StoreError::Unsupported`] when
/// the stock of the books cannot be projected after the events.
pub fn books_after(books: &Books, events: &[Event]) -> Result<Option<Books>, StoreError> {
    let has_lines = |v: &Voucher| !v.inventory_lines.is_empty();
    let stock = events.iter().any(|event| {
        if let Event::VoucherAltered { before, after } = event {
            return has_lines(before) || has_lines(after);
        }
        if let Event::VoucherPosted(v)
        | Event::VoucherCancelled { before: v }
        | Event::VoucherDeleted { before: v } = event
        {
            return has_lines(v);
        }
        false
    });
    if !stock {
        return Ok(None);
    }
    let mut copy = books.clone();
    match follow(&mut copy, events)? {
        Followed::Current => {}
        Followed::Reload => copy.stock_moves = projected(&copy)?,
    }
    Ok(Some(copy))
}

/// The vouchers whose postings or stock movements the events change.
fn touched(events: &[Event]) -> BTreeSet<VoucherId> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::VoucherPosted(v)
            | Event::VoucherAltered { after: v, .. }
            | Event::VoucherCancelled { before: v }
            | Event::VoucherDeleted { before: v } => Some(v.id),
            // A match sets bank dates, which no posting carries.
            Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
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
            | Event::AiProposalRecorded(_) => None,
        })
        .collect()
}

/// Whether an altered or deleted master can change stock movements already projected (a unit's
/// conversion, an item's unit, a voucher type's kind). A master just created is used by no voucher
/// before it.
fn changes_stock_masters(events: &[Event]) -> bool {
    use ledgerly_model::MasterSnapshot as M;
    events.iter().any(|event| match event {
        Event::MasterAltered { after: m, .. } | Event::MasterDeleted(m) => match m {
            M::VoucherType(_)
            | M::Unit(_)
            | M::StockItem(_)
            | M::StockGroup(_)
            | M::Godown(_)
            | M::Batch(_) => true,
            M::Group(_)
            | M::Ledger(_)
            | M::CostCategory(_)
            | M::CostCentre(_)
            | M::Currency(_)
            | M::LedgerCurrency(_)
            | M::OpeningBills(_)
            | M::VoucherClasses(_)
            | M::CreditTerms(_) => false,
        },
        Event::MasterCreated(_)
        | Event::VoucherPosted(_)
        | Event::VoucherAltered { .. }
        | Event::VoucherCancelled { .. }
        | Event::VoucherDeleted { .. }
        | Event::MatchConfirmed(_)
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
        | Event::AiProposalRecorded(_) => false,
    })
}

/// The stock items on the lines of the vouchers `ids`.
fn items_of(books: &Books, ids: &BTreeSet<VoucherId>) -> BTreeSet<StockItemId> {
    ids.iter()
        .filter_map(|id| books.vouchers.get(id))
        .flat_map(|v| v.inventory_lines.iter().map(|l| l.item))
        .collect()
}

/// Whether a physical stock voucher among `vouchers` counts one of `items`: only then can a
/// change to their movements change what a count found. A count of other items is untouched.
#[must_use]
pub fn counts_any_of(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
    items: &BTreeSet<StockItemId>,
) -> bool {
    let kinds: BTreeSet<_> = masters
        .voucher_types
        .values()
        .filter(|t| t.base == BaseVoucherKind::PhysicalStock)
        .map(|t| t.id)
        .collect();
    !items.is_empty()
        && !kinds.is_empty()
        && vouchers.values().any(|v| {
            kinds.contains(&v.type_id) && v.inventory_lines.iter().any(|l| items.contains(&l.item))
        })
}

/// Where the rows of voucher `id` dated `date` are in a list sorted by `(date, voucher)`.
fn rows_of<T>(
    rows: &Rows<T>,
    key: (Date, VoucherId),
    of: impl Fn(&T) -> (Date, VoucherId),
) -> std::ops::Range<usize> {
    let start = rows.partition_point(|r| of(r) < key);
    let end = rows.partition_point(|r| of(r) <= key);
    start..end
}

fn drop_rows(books: &mut Books, id: VoucherId) {
    let Some(date) = books.vouchers.get(&id).map(|v| v.date) else {
        return;
    };
    let range = rows_of(&books.postings, (date, id), |p| (p.date, p.voucher));
    books.postings.take_range(range);
    let range = rows_of(&books.stock_moves, (date, id), |m| (m.date, m.voucher));
    books.stock_moves.take_range(range);
}

/// Adds the postings of voucher `id`, when it still exists, and with `stock` its movements.
/// `false` when its stock effect is not one the projection carries: the full load says why.
fn add_rows(books: &mut Books, id: VoucherId, stock: bool) -> Result<bool, StoreError> {
    let Some(voucher) = books.vouchers.get(&id) else {
        return Ok(true);
    };
    let moves = if stock {
        let Some(moves) = actual_moves(books, voucher) else {
            return Ok(false);
        };
        moves
    } else {
        Vec::new()
    };
    let mut postings = Vec::new();
    postings_of(voucher, &mut postings).map_err(StoreError::Encoding)?;
    let key = (voucher.date, id);
    let at = rows_of(&books.postings, key, |p| (p.date, p.voucher)).start;
    books.postings.insert_at(at, postings);
    let at = rows_of(&books.stock_moves, key, |m| (m.date, m.voucher)).start;
    books.stock_moves.insert_at(at, moves);
    Ok(true)
}

fn actual_moves(books: &Books, voucher: &Voucher) -> Option<Vec<StockMove>> {
    let mut moves = plain_moves(&books.masters, voucher)?;
    moves.retain(|m| crate::stock_load::counts_in_books(m.status));
    Some(moves)
}
