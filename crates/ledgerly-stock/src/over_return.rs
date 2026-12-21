//! More goods returned than went out (round s110).
//!
//! Two kinds of return name what they return against:
//!
//! - a **rejection** in or out under the tracking number of a delivery or receipt note. The receipt
//!   note page (<https://help.tallysolutions.com/receipt-note/>, last updated 2026-11-23, read
//!   2026-12-21): a Rejections Out is recorded "after recording a Receipt Note"; "select the
//!   relevant tracking number", and "the details recorded in the Receipt Note with the tracking
//!   number appear". The delivery note page names Rejections In for customers the same way;
//! - a **credit or debit note** with stock lines whose reference is the number of an invoice of the
//!   same party (a purchase's is the supplier's bill number). CGST Act s.34(1) gives a credit note
//!   for "goods supplied" that "are returned by the recipient".
//!
//! Goods that did not go out cannot come back: accepting them would create stock. Under a tracking
//! number what has been returned by any date may not pass what the notes had moved by that date; on
//! an invoice the notes together may not pass the invoice's quantity of the item. Several invoices
//! of the party with that number count together, so nothing is refused for a number used twice. Two
//! GSTINs of the company may each have an invoice 1 (CGST Rule 46(b), CGST Act s.25(4)): a note that
//! records one of them is not set against the sale of the other. A
//! note that gives its invoice's date names the invoice of that date: when the books hold the
//! number only on other dates (numbers start again each year, and an invoice from before the books
//! begin has one too) it names an invoice they do not hold. A
//! rejection with no tracking number (Not Applicable), a note whose reference is no invoice in the
//! books, and an invoice with no stock lines have nothing to compare with and are not checked.
//!
//! [`over_returns`] compares the books before a change with those after it and reports only what
//! the change makes worse, so old books with an old excess can still be corrected. Regular and
//! post-dated vouchers count, as in the stock.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, Gstin, LedgerId, MoneyError, Qty, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherStatus};

use crate::StockError;
use crate::tracking::TrackingSide;

/// What goods are returned against.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReturnedAgainst {
    /// The tracking number of delivery notes (sales side) or receipt notes (purchase side).
    Tracking(TrackingSide, String),
    /// The number of a sales invoice, or the supplier's bill number of a purchase; in upper case,
    /// since a note's reference is matched in any case.
    Invoice(TrackingSide, String),
}

/// An item of which more is returned than went out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverReturn {
    /// What the goods are returned against.
    pub against: ReturnedAgainst,
    /// The party.
    pub party: LedgerId,
    /// The item.
    pub item: StockItemId,
    /// The first date on which more is back than went out; on an invoice, the last return's date.
    pub date: Date,
    /// What went out by then, in the item's base unit.
    pub moved: Decimal,
    /// What is returned by then.
    pub returned: Decimal,
}

type Key = (ReturnedAgainst, LedgerId, StockItemId);

/// The invoices the books hold with stock lines, by number and party, with the dates a note may
/// call each by: its own and, for a purchase, the supplier's bill date.
type Held = BTreeMap<(ReturnedAgainst, LedgerId), BTreeSet<Date>>;

/// What a voucher's stock lines do to what they name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The goods go out to a customer, or come in from a supplier.
    Moves,
    /// They are returned.
    Returns,
}

/// How a voucher kind names what its goods are returned against, or is named by a return.
#[derive(Clone, Copy)]
enum Link {
    /// By each line's tracking number.
    Tracking,
    /// By the voucher's own number.
    Number,
    /// By the voucher's reference.
    Reference,
}

/// Listed in full so a new kind must be decided here.
fn part_of(kind: BaseVoucherKind) -> Option<(TrackingSide, Part, Link)> {
    use TrackingSide::{Purchase, Sales};
    match kind {
        BaseVoucherKind::DeliveryNote => Some((Sales, Part::Moves, Link::Tracking)),
        BaseVoucherKind::RejectionIn => Some((Sales, Part::Returns, Link::Tracking)),
        BaseVoucherKind::ReceiptNote => Some((Purchase, Part::Moves, Link::Tracking)),
        BaseVoucherKind::RejectionOut => Some((Purchase, Part::Returns, Link::Tracking)),
        BaseVoucherKind::Sales => Some((Sales, Part::Moves, Link::Number)),
        BaseVoucherKind::CreditNote => Some((Sales, Part::Returns, Link::Reference)),
        BaseVoucherKind::Purchase => Some((Purchase, Part::Moves, Link::Reference)),
        BaseVoucherKind::DebitNote => Some((Purchase, Part::Returns, Link::Reference)),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

fn overflow() -> StockError {
    StockError::Money(MoneyError::Overflow)
}

fn counts(status: VoucherStatus) -> bool {
    match status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// The invoice a voucher is, or names, by its number or reference.
fn invoice_of(side: TrackingSide, link: Link, v: &Voucher) -> Option<ReturnedAgainst> {
    let number = match link {
        Link::Tracking => None,
        Link::Number => v.number.as_deref(),
        Link::Reference => v.reference.as_deref(),
    }?;
    let number = number.trim();
    (!number.is_empty()).then(|| ReturnedAgainst::Invoice(side, number.to_uppercase()))
}

/// What the lines of a search are limited to.
#[derive(Clone, Copy, Default)]
struct Limits<'a> {
    /// Leaves out every other key before anything is converted, so an old line that has nothing to
    /// do with the change cannot refuse it.
    wanted: Option<&'a BTreeSet<Key>>,
    /// Leaves out a note whose reference gives another date than every invoice of that number has.
    held: Option<&'a Held>,
    /// The company's GSTIN the change is of: a sale, or a note on one, that records another GSTIN
    /// is left out. One that records none may be of any.
    own: Option<&'a Gstin>,
}

/// Whether `v`, a document numbered for each GSTIN of the company, is of another than `own`.
fn of_another(own: Option<&Gstin>, side: TrackingSide, link: Link, v: &Voucher) -> bool {
    let numbered = match (side, link) {
        (TrackingSide::Sales, Link::Number | Link::Reference) => true,
        (TrackingSide::Sales, Link::Tracking)
        | (TrackingSide::Purchase, Link::Tracking | Link::Number | Link::Reference) => false,
    };
    match (own, &v.rare.gst_registration) {
        (Some(own), Some(held)) => numbered && own != held,
        (None, _) | (_, None) => false,
    }
}

/// A voucher's lines that take part, each with its key and quantity in the item's base unit.
fn lines_of(
    books: &Books,
    v: &Voucher,
    limits: Limits<'_>,
) -> Result<Vec<(Key, Part, Decimal)>, StockError> {
    let mut out = Vec::new();
    // A debit note raised on a customer's invoice raises its value and returns nothing.
    if v.inventory_lines.is_empty() || !counts(v.status) || v.rare.customer_debit_note {
        return Ok(out);
    }
    let Some(party) = v.party else {
        return Ok(out);
    };
    let kind = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
    let Some((side, part, link)) = kind.and_then(part_of) else {
        return Ok(out);
    };
    if of_another(limits.own, side, link, v) {
        return Ok(out);
    }
    for line in &v.inventory_lines {
        let against = match link {
            Link::Tracking => line
                .refs
                .tracking
                .clone()
                .map(|n| ReturnedAgainst::Tracking(side, n)),
            Link::Number | Link::Reference => invoice_of(side, link, v),
        };
        // A line with no quantity changes a price and moves no goods.
        let (Some(against), false) = (against, line.qty.0.is_zero()) else {
            continue;
        };
        let other_invoice = part == Part::Returns
            && v.reference_date.is_some_and(|named| {
                limits
                    .held
                    .and_then(|h| h.get(&(against.clone(), party)))
                    .is_some_and(|dates| !dates.contains(&named))
            });
        if other_invoice {
            continue;
        }
        let key = (against, party, line.item);
        if limits.wanted.is_some_and(|w| !w.contains(&key)) {
            continue;
        }
        let Some(item) = books.masters.stock_items.get(&line.item) else {
            continue;
        };
        let qty = crate::units::to_base_units(Qty(line.qty.0), line.unit, item, &books.masters)?.0;
        out.push((key, part, qty));
    }
    Ok(out)
}

/// What moved and what was returned under each key on each date.
type Totals = BTreeMap<Key, BTreeMap<Date, (Decimal, Decimal)>>;

fn totals(books: &Books, limits: Limits<'_>) -> Result<Totals, StockError> {
    let mut out = Totals::new();
    for v in books.vouchers.values() {
        for (key, part, qty) in lines_of(books, v, limits)? {
            let slot = out.entry(key).or_default().entry(v.date).or_default();
            let sum = match part {
                Part::Moves => &mut slot.0,
                Part::Returns => &mut slot.1,
            };
            *sum = sum.checked_add(qty).ok_or_else(overflow)?;
        }
    }
    Ok(out)
}

/// The keys a change to the vouchers `touched` can make worse: what a return names after it, and
/// what a voucher that moved the goods named before it.
fn keys(
    before: &Books,
    after: &Books,
    touched: &BTreeSet<VoucherId>,
    limits: Limits<'_>,
) -> Result<BTreeSet<Key>, StockError> {
    let mut out = BTreeSet::new();
    for (books, part) in [(after, Part::Returns), (before, Part::Moves)] {
        for v in touched.iter().filter_map(|id| books.vouchers.get(id)) {
            if v.rare.gst_registration.as_ref() != limits.own {
                continue;
            }
            let lines = lines_of(books, v, limits)?;
            out.extend(
                lines
                    .into_iter()
                    .filter(|(_, p, _)| *p == part)
                    .map(|(key, _, _)| key),
            );
        }
    }
    Ok(out)
}

/// The invoices among `wanted` that the books hold with stock lines, none of another GSTIN than
/// `own`.
fn invoices(books: &Books, wanted: &BTreeSet<Key>, own: Option<&Gstin>) -> Held {
    let named: BTreeSet<(ReturnedAgainst, LedgerId)> =
        wanted.iter().map(|(a, p, _)| (a.clone(), *p)).collect();
    let mut out = Held::new();
    for v in books.vouchers.values() {
        if v.inventory_lines.is_empty() || !counts(v.status) {
            continue;
        }
        let kind = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
        let Some((side, Part::Moves, link)) = kind.and_then(part_of) else {
            continue;
        };
        if of_another(own, side, link, v) {
            continue;
        }
        let (Some(number), Some(party)) = (invoice_of(side, link, v), v.party) else {
            continue;
        };
        let key = (number, party);
        if named.contains(&key) {
            let dates = out.entry(key).or_default();
            dates.insert(v.date);
            if side == TrackingSide::Purchase {
                dates.extend(v.reference_date);
            }
        }
    }
    out
}

/// The items of which the change that turns `before` into `after` (the vouchers `touched`) leaves
/// more returned than went out (see the module note), by what they are returned against.
///
/// # Errors
/// [`StockError::Unit`] for a line in a unit the item has no conversion for;
/// [`StockError::Money`] on overflow.
pub fn over_returns(
    before: &Books,
    after: &Books,
    touched: &BTreeSet<VoucherId>,
) -> Result<Vec<OverReturn>, StockError> {
    let of = |books: &'_ Books| -> BTreeSet<Option<Gstin>> {
        let vouchers = touched.iter().filter_map(|id| books.vouchers.get(id));
        vouchers.map(|v| v.rare.gst_registration.clone()).collect()
    };
    let mut out: Vec<OverReturn> = Vec::new();
    for own in of(before).union(&of(after)) {
        for found in over_returns_of(before, after, touched, own.as_ref())? {
            // Goods under one tracking number are looked at once for each GSTIN of the change.
            if !out.contains(&found) {
                out.push(found);
            }
        }
    }
    Ok(out)
}

/// [`over_returns`] for the vouchers of the change that record the GSTIN `own`, or none.
fn over_returns_of(
    before: &Books,
    after: &Books,
    touched: &BTreeSet<VoucherId>,
    own: Option<&Gstin>,
) -> Result<Vec<OverReturn>, StockError> {
    let limits = Limits {
        own,
        ..Limits::default()
    };
    let mut wanted = keys(before, after, touched, limits)?;
    let by_invoice = |k: &Key| matches!(k.0, ReturnedAgainst::Invoice(..));
    let mut held = Held::new();
    if wanted.iter().any(by_invoice) {
        held = invoices(after, &wanted, own);
        let limits = Limits {
            held: Some(&held),
            ..limits
        };
        wanted = keys(before, after, touched, limits)?;
        wanted.retain(|k| !by_invoice(k) || held.contains_key(&(k.0.clone(), k.1)));
    }
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let limits = Limits {
        wanted: Some(&wanted),
        held: Some(&held),
        own,
    };
    let (was, will_be) = (totals(before, limits)?, totals(after, limits)?);
    let none = BTreeMap::new();
    let mut out = Vec::new();
    for key in &wanted {
        let (old, new) = (
            was.get(key).unwrap_or(&none),
            will_be.get(key).unwrap_or(&none),
        );
        let (against, party, item) = key;
        let found = match against {
            ReturnedAgainst::Tracking(..) => first_excess(old, new)?,
            ReturnedAgainst::Invoice(..) => whole_excess(old, new)?,
        };
        if let Some((date, moved, returned)) = found {
            out.push(OverReturn {
                against: against.clone(),
                party: *party,
                item: *item,
                date,
                moved,
                returned,
            });
        }
    }
    Ok(out)
}

type Days = BTreeMap<Date, (Decimal, Decimal)>;

/// The first date by which more is returned than moved, and by more than before the change.
fn first_excess(old: &Days, new: &Days) -> Result<Option<(Date, Decimal, Decimal)>, StockError> {
    let mut held = Decimal::ZERO;
    let (mut moved, mut returned) = (Decimal::ZERO, Decimal::ZERO);
    for date in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        if let Some((m, r)) = old.get(date) {
            held = held
                .checked_add(*m)
                .and_then(|h| h.checked_sub(*r))
                .ok_or_else(overflow)?;
        }
        if let Some((m, r)) = new.get(date) {
            moved = moved.checked_add(*m).ok_or_else(overflow)?;
            returned = returned.checked_add(*r).ok_or_else(overflow)?;
        }
        let left = moved.checked_sub(returned).ok_or_else(overflow)?;
        if left < Decimal::ZERO && left < held {
            return Ok(Some((*date, moved, returned)));
        }
    }
    Ok(None)
}

/// Whether more is returned than moved over all dates, and by more than before the change.
fn whole_excess(old: &Days, new: &Days) -> Result<Option<(Date, Decimal, Decimal)>, StockError> {
    let sum = |days: &Days| {
        days.values()
            .try_fold((Decimal::ZERO, Decimal::ZERO), |(m, r), (dm, dr)| {
                Some((m.checked_add(*dm)?, r.checked_add(*dr)?))
            })
            .ok_or_else(overflow)
    };
    let (old_moved, old_returned) = sum(old)?;
    let (moved, returned) = sum(new)?;
    let held = old_moved.checked_sub(old_returned).ok_or_else(overflow)?;
    let left = moved.checked_sub(returned).ok_or_else(overflow)?;
    if left >= Decimal::ZERO || left >= held {
        return Ok(None);
    }
    let last = new.iter().rev().find(|(_, (_, r))| !r.is_zero());
    Ok(last.map(|(date, _)| (*date, moved, returned)))
}
