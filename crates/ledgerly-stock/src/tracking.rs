//! Tracking numbers of delivery and receipt notes (round s25).
//!
//! Sources, read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and the receipt note page (<https://help.tallysolutions.com/receipt-note/>). Each item line of a
//! note has a Tracking No. (a New Number, or Not Applicable); an invoice with the same tracking
//! number is linked to the note; the stock value is "updated when the Delivery Note is recorded",
//! and the invoice is "accounted for against the party ledger". A bill recorded with a New Number
//! before the goods is "Bills Recd. but Goods not Recd."; a partly billed note stays in the bills
//! pending report. The purchases FAQ (<https://help.tallysolutions.com/purchases-faq/>): a
//! Rejection Out returns goods against a receipt note, "with or without selecting the tracking
//! number"; the delivery note page names Rejections In for customer returns.
//!
//! So, in this app:
//!
//! - A tracking number is on the lines of a delivery note, a rejection in or a sales invoice (the
//!   sales side), or of a receipt note, a rejection out or a purchase invoice (the purchase side).
//!   One number belongs to one party on its side for as long as the notes' numbering runs: a note
//!   takes its own number, and numbering starts again at 1 each year (the default) or month, so
//!   the first note of the new year is not last year's note of another party (round s110; it was
//!   refused). A rejection or an invoice means its own party's note. The two sides number apart (round s110): a
//!   note's number is by default the note's own ("By default, the invoice number appears", the
//!   receipt note page), and the first receipt note and the first delivery note are both number 1.
//!   A rejection or an invoice under a number that only the other side has is refused: it names a
//!   note of the wrong kind.
//! - The notes and rejections move the stock. **An invoice line with a tracking number moves no
//!   stock** (`InventoryLine::moves_stock`): its goods move with the note.
//! - On the purchase side a bill against a receipt note may be at another rate only for an
//!   average cost item, dated on or after the note, with a difference in whole paise: the average
//!   cost page adds the difference to the inward cost ([`crate::tracking_value`]). **DELIBERATE**
//!   otherwise every receipt note and purchase line of one tracking number and item is at one
//!   rate ([`check_voucher`]): no page says what a bill at another rate does under FIFO, last
//!   purchase cost or standard cost.
//! - [`pending`] is the bills pending list: per tracking number, party and item, the noted
//!   quantity (notes less rejections) less the billed quantity. A positive figure is goods not
//!   yet billed; a negative one is billed goods not yet received or delivered.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, FinancialYear, LedgerId, Qty, StockItemId, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{
    BaseVoucherKind, Books, InventoryLine, Masters, NumberingMethod, RestartPeriod,
    ValuationMethod, Voucher, VoucherStatus,
};

use crate::StockError;
use crate::tracking_value::bill_difference;

/// The side a tracking number belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrackingSide {
    /// Delivery notes, rejections in and sales invoices.
    Sales,
    /// Receipt notes, rejections out and purchase invoices.
    Purchase,
}

/// What a voucher kind's tracked line does to its tracking number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A note: goods delivered or received under the number.
    Note,
    /// A rejection: goods returned under the number.
    Rejection,
    /// An invoice: goods billed under the number.
    Bill,
}

/// The side and role of a voucher kind's tracked lines; `None` for kinds whose lines carry no
/// tracking number. Listed in full so a new kind must be decided here.
fn role_of(kind: BaseVoucherKind) -> Option<(TrackingSide, Role)> {
    match kind {
        BaseVoucherKind::DeliveryNote => Some((TrackingSide::Sales, Role::Note)),
        BaseVoucherKind::RejectionIn => Some((TrackingSide::Sales, Role::Rejection)),
        BaseVoucherKind::Sales => Some((TrackingSide::Sales, Role::Bill)),
        BaseVoucherKind::ReceiptNote => Some((TrackingSide::Purchase, Role::Note)),
        BaseVoucherKind::RejectionOut => Some((TrackingSide::Purchase, Role::Rejection)),
        BaseVoucherKind::Purchase => Some((TrackingSide::Purchase, Role::Bill)),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

/// One row of the bills pending list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// The tracking number.
    pub tracking: String,
    /// The party of the notes and invoices.
    pub party: LedgerId,
    /// The stock item.
    pub item: StockItemId,
    /// The date of the first voucher under the number.
    pub first_date: Date,
    /// Delivered or received, less rejected, in the item's unit.
    pub noted: Qty,
    /// Billed, in the item's unit.
    pub billed: Qty,
    /// `noted - billed`: positive when goods wait for a bill, negative when a bill waits for
    /// goods.
    pub pending: Qty,
}

fn invalid(field: &str, reason: String) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

fn no_tracking_on_kind() -> StockError {
    invalid(
        "inventory_lines",
        "only delivery and receipt notes, rejections and sales and purchase invoices carry a tracking number".to_owned(),
    )
}

fn kind_of(masters: &Masters, v: &Voucher) -> Result<BaseVoucherKind, StockError> {
    masters
        .voucher_types
        .get(&v.type_id)
        .map(|t| t.base)
        .ok_or_else(|| {
            invalid(
                "type_id",
                format!(
                    "{} is of voucher type no. {}, which does not exist",
                    label(v),
                    v.type_id.0
                ),
            )
        })
}

/// Whether a voucher counts in the stock: regular, or post-dated, whose goods move on its date.
pub(crate) fn is_live(v: &Voucher) -> bool {
    match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// Whether the numbering of `v`'s type starts again between `v` and `other`, so that the same
/// number on both is not one number.
pub(crate) fn restarts_between(masters: &Masters, v: &Voucher, other: &Voucher) -> bool {
    let restart = masters
        .voucher_types
        .get(&v.type_id)
        .map_or(RestartPeriod::Never, |t| t.numbering.restart);
    match restart {
        RestartPeriod::Never => false,
        RestartPeriod::Yearly => {
            match (
                FinancialYear::containing(v.date),
                FinancialYear::containing(other.date),
            ) {
                (Ok(a), Ok(b)) => a != b,
                (Ok(_) | Err(_), Ok(_) | Err(_)) => false,
            }
        }
        RestartPeriod::Monthly => {
            (v.date.year(), v.date.month()) != (other.date.year(), other.date.month())
        }
    }
}

/// The tracked lines of the books' regular and post-dated vouchers on or before `as_of`, with each voucher's
/// side, role and party, skipping the voucher `skip`.
fn tracked(
    books: &Books,
    as_of: Option<Date>,
    skip: Option<VoucherId>,
) -> Result<Vec<Tracked<'_>>, StockError> {
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if Some(v.id) == skip || !is_live(v) || as_of.is_some_and(|d| v.date > d) {
            continue;
        }
        if !v.inventory_lines.iter().any(|l| l.refs.tracking.is_some()) {
            continue;
        }
        let kind = kind_of(&books.masters, v)?;
        let Some((side, role)) = role_of(kind) else {
            continue;
        };
        for line in &v.inventory_lines {
            if let Some(number) = &line.refs.tracking {
                out.push(Tracked {
                    voucher: v,
                    side,
                    role,
                    number,
                    line,
                });
            }
        }
    }
    Ok(out)
}

struct Tracked<'a> {
    voucher: &'a Voucher,
    side: TrackingSide,
    role: Role,
    number: &'a str,
    line: &'a InventoryLine,
}

fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
}

/// Refuses a voucher whose tracking numbers do not fit the books: a tracking number on a kind
/// that has none, an empty one, one only the other side has (except on a note, which opens its
/// own), one of another party, a line in another
/// unit than its item's, and a receipt note or purchase line of a number and item at another
/// rate than the lines already recorded, except a bill against an average cost item's note
/// (`check_rate_difference`). `v` replaces the stored voucher with its id.
///
/// # Errors
/// [`StockError::Invalid`] with the reason.
pub fn check_voucher(v: &Voucher, books: &Books) -> Result<(), StockError> {
    if !v.inventory_lines.iter().any(|l| l.refs.tracking.is_some()) {
        return Ok(());
    }
    let kind = kind_of(&books.masters, v)?;
    let Some((side, role)) = role_of(kind) else {
        return Err(no_tracking_on_kind());
    };
    let others = tracked(books, None, Some(v.id))?;
    let others: Vec<&Tracked<'_>> = others.iter().collect();
    check_lines(v, &books.masters, (side, role), &others)
}

/// Checks the tracked lines of `v`, whose side and role are given, against `others`, the tracked
/// lines already recorded ([`check_voucher`]).
fn check_lines(
    v: &Voucher,
    masters: &Masters,
    (side, role): (TrackingSide, Role),
    others: &[&Tracked<'_>],
) -> Result<(), StockError> {
    for (index, line) in v.inventory_lines.iter().enumerate() {
        let Some(number) = &line.refs.tracking else {
            continue;
        };
        let field = format!("inventory line {}", index.saturating_add(1));
        if number.trim().is_empty() {
            return Err(invalid(&field, "the tracking number is empty".to_owned()));
        }
        check_unit(masters, line, &field)?;
        let under: Vec<&Tracked<'_>> = others
            .iter()
            .copied()
            .filter(|o| o.number == *number)
            .collect();
        let own = under
            .iter()
            .any(|o| o.side == side && o.voucher.party == v.party);
        let on_this_side = role == Role::Note || under.iter().any(|o| o.side == side);
        for other in under {
            if other.side != side {
                if on_this_side {
                    continue;
                }
                return Err(invalid(
                    &field,
                    format!(
                        "tracking number {number} is of the {} side ({} on {})",
                        side_name(other.side),
                        label(other.voucher),
                        other.voucher.date
                    ),
                ));
            }
            if other.voucher.party != v.party {
                let another_number = match role {
                    Role::Note => {
                        restarts_between(masters, v, other.voucher)
                            || by_hand_in_another_year(masters, v, other.voucher)
                    }
                    Role::Rejection | Role::Bill => own,
                };
                if another_number {
                    continue;
                }
                return Err(invalid(
                    &field,
                    format!(
                        "tracking number {number} is another party's ({} on {})",
                        label(other.voucher),
                        other.voucher.date
                    ),
                ));
            }
            let priced = |r: Role| r == Role::Note || r == Role::Bill;
            if side == TrackingSide::Purchase
                && priced(role)
                && priced(other.role)
                && other.line.item == line.item
                && !same_rate(line, other.line)?
            {
                check_rate_difference(masters, v, line, role, other, number, &field)?;
            }
        }
    }
    Ok(())
}

/// Whether `v`'s type is numbered by hand and `other` is of another financial year. A type that
/// numbers by hand has no counter to restart, so its numbering says nothing of a number used again
/// in a later year, as numbers that start again at 1 are (round s111: every type an import brings
/// in is numbered by hand here).
fn by_hand_in_another_year(masters: &Masters, v: &Voucher, other: &Voucher) -> bool {
    let by_hand = masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.numbering.method == NumberingMethod::Manual);
    by_hand
        && match (
            FinancialYear::containing(v.date),
            FinancialYear::containing(other.date),
        ) {
            (Ok(a), Ok(b)) => a != b,
            (Ok(_) | Err(_), Ok(_) | Err(_)) => false,
        }
}

/// Checks the tracking numbers of all `vouchers` together, for vouchers that come in as one change
/// and are not posted one by one (round s111): each against the ones before it, notes first, then
/// rejections, then invoices, each by date. Returns the first voucher [`check_voucher`] would
/// refuse in that order, with the reason.
///
/// # Errors
/// The voucher and [`StockError::Invalid`] with the reason.
pub fn check_all(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
) -> Result<(), (VoucherId, StockError)> {
    let mut all = Vec::new();
    for v in vouchers.values() {
        if !v.inventory_lines.iter().any(|l| l.refs.tracking.is_some()) {
            continue;
        }
        let kind = kind_of(masters, v).map_err(|e| (v.id, e))?;
        let Some((side, role)) = role_of(kind) else {
            return Err((v.id, no_tracking_on_kind()));
        };
        let turn = match role {
            Role::Note => 0_u8,
            Role::Rejection => 1,
            Role::Bill => 2,
        };
        all.push((turn, v.date, v, side, role));
    }
    all.sort_by_key(|(turn, date, v, ..)| (*turn, *date, v.id));
    let mut recorded: BTreeMap<&str, Vec<Tracked<'_>>> = BTreeMap::new();
    for (_, _, v, side, role) in all {
        let numbers: BTreeSet<&str> = v
            .inventory_lines
            .iter()
            .filter_map(|l| l.refs.tracking.as_deref())
            .collect();
        let others: Vec<&Tracked<'_>> = numbers
            .iter()
            .filter_map(|n| recorded.get(n))
            .flatten()
            .collect();
        check_lines(v, masters, (side, role), &others).map_err(|e| (v.id, e))?;
        if !is_live(v) {
            continue;
        }
        for line in &v.inventory_lines {
            if let Some(number) = line.refs.tracking.as_deref() {
                recorded.entry(number).or_default().push(Tracked {
                    voucher: v,
                    side,
                    role,
                    number,
                    line,
                });
            }
        }
    }
    Ok(())
}

/// The invoices that name a tracking number no delivery or receipt note of their party has in the
/// books, with that number, in voucher order. That is the product's "Bills Recd. but Goods not
/// Recd.": the invoice moves no stock, and its goods move with a note still to come (round s111).
///
/// # Errors
/// [`StockError::Invalid`] for a voucher whose type does not exist.
pub fn bills_without_note(books: &Books) -> Result<BTreeSet<(VoucherId, String)>, StockError> {
    let all = tracked(books, None, None)?;
    let noted: BTreeSet<_> = all
        .iter()
        .filter(|t| t.role == Role::Note)
        .map(|t| (t.side, t.number, t.voucher.party))
        .collect();
    Ok(all
        .iter()
        .filter(|t| t.role == Role::Bill)
        .filter(|t| !noted.contains(&(t.side, t.number, t.voucher.party)))
        .map(|t| (t.voucher.id, t.number.to_owned()))
        .collect())
}

/// A receipt note or purchase line of tracking number `number` at another rate than `other`'s
/// line of the same item. Allowed only as the average cost page's case: an average cost item, a
/// purchase dated on or after the receipt note, and a difference in whole paise (two bills at
/// different rates are both measured against the note). Everything else is refused.
fn check_rate_difference(
    masters: &Masters,
    v: &Voucher,
    line: &InventoryLine,
    role: Role,
    other: &Tracked<'_>,
    number: &str,
    field: &str,
) -> Result<(), StockError> {
    let average = masters
        .stock_items
        .get(&line.item)
        .is_some_and(|i| i.valuation == ValuationMethod::AverageCost);
    let other_at = format!("{} on {}", label(other.voucher), other.voucher.date);
    let refuse = |why: &str| {
        Err(invalid(
            field,
            format!("tracking number {number}: {other_at} has this item at another rate; {why}"),
        ))
    };
    if !average {
        return refuse(
            "the stock came in at the receipt note's amount, and no page says whether a bill at another rate changes its value when the item is not at average cost",
        );
    }
    match (role, other.role) {
        // Two bills at different rates each take their own difference; a rejection is valued
        // at the stock it takes off (`tracking_value`).
        (Role::Bill, Role::Bill) | (Role::Rejection, _) | (_, Role::Rejection) => Ok(()),
        (Role::Note, Role::Note) => {
            refuse("the receipt notes of one tracking number and item must be at one rate")
        }
        (Role::Bill, Role::Note) => {
            if v.date < other.voucher.date {
                return refuse(
                    "a bill at another rate dated before the receipt note has no source",
                );
            }
            match bill_difference(line, other.line)? {
                Some(_) => Ok(()),
                None => refuse("the difference from the receipt note is finer than a paisa"),
            }
        }
        (Role::Note, Role::Bill) => {
            refuse("a receipt note after a bill at another rate has no source")
        }
    }
}

fn side_name(side: TrackingSide) -> &'static str {
    match side {
        TrackingSide::Sales => "sales",
        TrackingSide::Purchase => "purchase",
    }
}

fn check_unit(masters: &Masters, line: &InventoryLine, field: &str) -> Result<(), StockError> {
    let item = masters.stock_items.get(&line.item).ok_or_else(|| {
        invalid(
            field,
            format!("stock item no. {} does not exist", line.item.0),
        )
    })?;
    if item.unit != line.unit {
        return Err(invalid(
            field,
            format!(
                "a tracked line of {} is in another unit than the item's; the bills pending list counts the item's unit",
                item.name
            ),
        ));
    }
    Ok(())
}

/// `a.amount / a.qty == b.amount / b.qty`, compared crosswise so that no rate is rounded.
fn same_rate(a: &InventoryLine, b: &InventoryLine) -> Result<bool, StockError> {
    let overflow = || invalid("inventory_lines", "rate comparison overflow".to_owned());
    let left = Decimal::from(a.amount.get())
        .checked_mul(b.qty.0)
        .ok_or_else(overflow)?;
    let right = Decimal::from(b.amount.get())
        .checked_mul(a.qty.0)
        .ok_or_else(overflow)?;
    Ok(left == right)
}

/// The bills pending list of `side` on `as_of`: every tracking number, party and item whose
/// noted and billed quantities differ, by tracking number, party and item.
///
/// # Errors
/// [`StockError::Invalid`] for a voucher whose type does not exist, a tracked line in another
/// unit than its item's, or overflow.
pub fn pending(books: &Books, side: TrackingSide, as_of: Date) -> Result<Vec<Pending>, StockError> {
    type Key = (String, LedgerId, StockItemId);
    let mut sums: BTreeMap<Key, (Date, Decimal, Decimal)> = BTreeMap::new();
    let overflow = || invalid("inventory_lines", "quantity overflow".to_owned());
    for t in tracked(books, Some(as_of), None)? {
        if t.side != side {
            continue;
        }
        let party = t.voucher.party.ok_or_else(|| {
            invalid(
                "party",
                format!(
                    "{} carries tracking number {} but has no party",
                    label(t.voucher),
                    t.number
                ),
            )
        })?;
        check_unit(&books.masters, t.line, "inventory_lines")?;
        let slot = sums
            .entry((t.number.to_owned(), party, t.line.item))
            .or_insert((t.voucher.date, Decimal::ZERO, Decimal::ZERO));
        slot.0 = slot.0.min(t.voucher.date);
        let q = t.line.qty.0;
        match t.role {
            Role::Note => slot.1 = slot.1.checked_add(q).ok_or_else(overflow)?,
            Role::Rejection => slot.1 = slot.1.checked_sub(q).ok_or_else(overflow)?,
            Role::Bill => slot.2 = slot.2.checked_add(q).ok_or_else(overflow)?,
        }
    }
    let mut out = Vec::new();
    for ((tracking, party, item), (first_date, noted, billed)) in sums {
        let pending = noted.checked_sub(billed).ok_or_else(overflow)?;
        if pending.is_zero() {
            continue;
        }
        out.push(Pending {
            tracking,
            party,
            item,
            first_date,
            noted: Qty(noted),
            billed: Qty(billed),
            pending: Qty(pending),
        });
    }
    Ok(out)
}
