//! Keeping loaded [`Books`] current as events are committed, without reading the whole log again.
//!
//! [`follow`] applies the committed events to the books with the replay rules of [`crate::load`],
//! so the result is what [`crate::Store::load_books`] would give (the API compares the two after
//! every commit in a debug build). It returns [`Followed::Reload`] when only a full load can tell:
//! the caller then loads again.

use std::collections::BTreeSet;

use ledgerly_core::{Date, VoucherId};
use ledgerly_model::shared_rows::Rows;
use ledgerly_model::{BaseVoucherKind, Books, StockMove, Voucher};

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
    let stock_before = touched.iter().any(|id| moves_stock(books, *id));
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
    let stock = stock_before || touched.iter().any(|id| moves_stock(books, *id));
    if changes_stock_masters(events) || (stock && has_counts(books)) {
        return Ok(Followed::Reload);
    }
    for id in &touched {
        if !add_rows(books, *id)? {
            return Ok(Followed::Reload);
        }
    }
    Ok(Followed::Current)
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
        Followed::Reload => {
            let mut moves = moves_from_vouchers(&copy.masters, &copy.vouchers)?;
            moves.retain(|m| crate::stock_load::counts_in_books(m.status));
            copy.stock_moves = moves.into();
        }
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

fn moves_stock(books: &Books, id: VoucherId) -> bool {
    books
        .vouchers
        .get(&id)
        .is_some_and(|v| !v.inventory_lines.is_empty())
}

/// Whether the books hold a physical count: every movement near it may change what it found.
fn has_counts(books: &Books) -> bool {
    let kinds: BTreeSet<_> = books
        .masters
        .voucher_types
        .values()
        .filter(|t| t.base == BaseVoucherKind::PhysicalStock)
        .map(|t| t.id)
        .collect();
    !kinds.is_empty() && books.vouchers.values().any(|v| kinds.contains(&v.type_id))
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

/// Adds the postings and stock movements of voucher `id`, when it still exists. `false` when its
/// stock effect is not one the projection carries: the full load says why.
fn add_rows(books: &mut Books, id: VoucherId) -> Result<bool, StoreError> {
    let Some(voucher) = books.vouchers.get(&id) else {
        return Ok(true);
    };
    let Some(moves) = actual_moves(books, voucher) else {
        return Ok(false);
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
