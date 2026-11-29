//! Sales and purchase orders and the order outstandings (round s25).
//!
//! Sources, read 2026-11-29: the sales order page (<https://help.tallysolutions.com/sales-order-tally/>):
//! the party, an Order No. (one per voucher, or one per stock item), each item with its Due on
//! date, quantity and rate; "The Sales Order remains partially open until the remaining quantity
//! is billed or otherwise closed". The delivery note page
//! (<https://help.tallysolutions.com/delivery-note/>): a delivery note may be recorded against a
//! sales order selected under Order No(s), its line's Order No. prefilled, or Not Applicable. The
//! Sales Order Outstandings page (<https://help.tallysolutions.com/sales-order-outstandings/>):
//! the orders pending, cleared or due.
//!
//! So, in this app:
//!
//! - Every line of a sales or purchase order carries an Order No.; one number belongs to one order
//!   voucher. An order needs a party. An order moves no stock and no account.
//! - A delivery note or sales invoice line may carry the Order No. of a sales order of the same
//!   party with that item; a receipt note or purchase invoice line, of a purchase order. Any other
//!   kind is refused an Order No., and only an order line has a Due on date.
//! - [`outstanding`] is per order number, party and item: the quantity ordered less the quantity
//!   the notes and invoices against the order moved. A fully met line leaves the list.
//! - **NOT BUILT** an invoice line with both a tracking number and an Order No.: the note under
//!   the number moved the goods, and no page read says whether the invoice counts them against
//!   the order again. It is refused.
//! - **NOT BUILT** a rejection against an order (no page read says whether it reopens it), and
//!   pre-closing an order (the outstandings page's Alt+W).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, LedgerId, Qty, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, InventoryLine, Masters, Voucher, VoucherStatus};

use crate::StockError;
use crate::tracking::TrackingSide;

/// What a voucher kind's line does with an Order No.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// An order: the number is its own.
    Order,
    /// A note or an invoice: goods moved against the order.
    Fulfil,
}

/// The side and role of a voucher kind's order numbers; `None` for kinds that carry none.
/// Listed in full so a new kind must be decided here.
fn role_of(kind: BaseVoucherKind) -> Option<(TrackingSide, Role)> {
    match kind {
        BaseVoucherKind::SalesOrder => Some((TrackingSide::Sales, Role::Order)),
        BaseVoucherKind::DeliveryNote | BaseVoucherKind::Sales => {
            Some((TrackingSide::Sales, Role::Fulfil))
        }
        BaseVoucherKind::PurchaseOrder => Some((TrackingSide::Purchase, Role::Order)),
        BaseVoucherKind::ReceiptNote | BaseVoucherKind::Purchase => {
            Some((TrackingSide::Purchase, Role::Fulfil))
        }
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock => None,
    }
}

/// One row of the order outstandings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outstanding {
    /// The Order No.
    pub order: String,
    /// The order's party.
    pub party: LedgerId,
    /// The stock item.
    pub item: StockItemId,
    /// The order's date.
    pub order_date: Date,
    /// The order line's Due on date, if given (the earliest, when the item is on more than one
    /// line of the order).
    pub due: Option<Date>,
    /// Ordered, in the item's unit.
    pub ordered: Qty,
    /// Moved by the notes and invoices against the order, in the item's unit.
    pub fulfilled: Qty,
    /// `ordered - fulfilled`; negative when more moved than was ordered.
    pub pending: Qty,
}

fn invalid(field: &str, reason: String) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason,
    }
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
                    "voucher {:?} names voucher type {:?}, which does not exist",
                    v.id, v.type_id
                ),
            )
        })
}

fn label(v: &Voucher) -> String {
    v.number.clone().unwrap_or_else(|| format!("id {}", v.id.0))
}

/// The regular order vouchers of the books with their side, by order number, skipping `skip`.
fn orders_by_number(
    books: &Books,
    skip: Option<VoucherId>,
) -> Result<BTreeMap<(TrackingSide, String), &Voucher>, StockError> {
    let mut out = BTreeMap::new();
    for v in books.vouchers.values() {
        if Some(v.id) == skip || v.status != VoucherStatus::Regular || v.inventory_lines.is_empty()
        {
            continue;
        }
        let Some((side, Role::Order)) = role_of(kind_of(&books.masters, v)?) else {
            continue;
        };
        for line in &v.inventory_lines {
            if let Some(number) = &line.refs.order {
                out.insert((side, number.clone()), v);
            }
        }
    }
    Ok(out)
}

fn check_unit(masters: &Masters, line: &InventoryLine, field: &str) -> Result<(), StockError> {
    let item = masters
        .stock_items
        .get(&line.item)
        .ok_or_else(|| invalid(field, format!("stock item {:?} does not exist", line.item)))?;
    if item.unit != line.unit {
        return Err(invalid(
            field,
            format!(
                "a line of {} with an Order No. is in another unit than the item's; the order outstandings count the item's unit",
                item.name
            ),
        ));
    }
    Ok(())
}

/// Refuses a voucher whose order numbers do not fit the books (see the module documentation).
/// `v` replaces the stored voucher with its id.
///
/// # Errors
/// [`StockError::Invalid`] with the reason.
pub fn check_voucher(v: &Voucher, books: &Books) -> Result<(), StockError> {
    if v.inventory_lines.is_empty() {
        return Ok(());
    }
    let kind = kind_of(&books.masters, v)?;
    let role = role_of(kind);
    let any_ref = v
        .inventory_lines
        .iter()
        .any(|l| l.refs.order.is_some() || l.refs.due.is_some());
    if !any_ref && !matches!(role, Some((_, Role::Order))) {
        return Ok(());
    }
    let Some((side, role)) = role else {
        return Err(invalid(
            "inventory_lines",
            "only orders, delivery and receipt notes and sales and purchase invoices carry an Order No.".to_owned(),
        ));
    };
    let orders = orders_by_number(books, Some(v.id))?;
    let mut own: BTreeSet<(String, StockItemId)> = BTreeSet::new();
    for (index, line) in v.inventory_lines.iter().enumerate() {
        let field = format!("inventory line {}", index.saturating_add(1));
        if role == Role::Fulfil && line.refs.due.is_some() {
            return Err(invalid(
                &field,
                "only an order line has a Due on date".to_owned(),
            ));
        }
        let number = match (&line.refs.order, role) {
            (Some(n), _) if n.trim().is_empty() => {
                return Err(invalid(&field, "the Order No. is empty".to_owned()));
            }
            (Some(n), _) => n,
            (None, Role::Order) => {
                return Err(invalid(
                    &field,
                    "an order line needs its Order No.".to_owned(),
                ));
            }
            (None, Role::Fulfil) => continue,
        };
        check_unit(&books.masters, line, &field)?;
        match role {
            Role::Order => {
                if v.party.is_none() {
                    return Err(invalid("party", "an order needs its party".to_owned()));
                }
                if let Some(other) = orders.get(&(side, number.clone())) {
                    return Err(invalid(
                        &field,
                        format!(
                            "Order No. {number} is already the number of {} on {}",
                            label(other),
                            other.date
                        ),
                    ));
                }
                if !own.insert((number.clone(), line.item)) {
                    return Err(invalid(
                        &field,
                        format!("Order No. {number} has this item on another line"),
                    ));
                }
            }
            Role::Fulfil => check_against(v, kind, line, side, number, &orders, &field)?,
        }
    }
    Ok(())
}

/// A note or invoice line against Order No. `number`: the order must exist on the same side, be
/// the voucher's party's and have the line's item; an invoice line with a tracking number is
/// refused one.
fn check_against(
    v: &Voucher,
    kind: BaseVoucherKind,
    line: &InventoryLine,
    side: TrackingSide,
    number: &str,
    orders: &BTreeMap<(TrackingSide, String), &Voucher>,
    field: &str,
) -> Result<(), StockError> {
    if line.refs.tracking.is_some()
        && matches!(kind, BaseVoucherKind::Sales | BaseVoucherKind::Purchase)
    {
        return Err(invalid(
            field,
            format!(
                "an invoice line with a tracking number cannot also be against Order No. {number}: the note moved the goods, and no page read says whether the order counts them again"
            ),
        ));
    }
    let Some(order) = orders.get(&(side, number.to_owned())) else {
        return Err(invalid(
            field,
            format!("there is no {} order numbered {number}", side_name(side)),
        ));
    };
    if order.party != v.party {
        return Err(invalid(
            field,
            format!(
                "Order No. {number} is another party's ({} on {})",
                label(order),
                order.date
            ),
        ));
    }
    let has_item = order
        .inventory_lines
        .iter()
        .any(|l| l.item == line.item && l.refs.order.as_deref() == Some(number));
    if !has_item {
        return Err(invalid(
            field,
            format!("Order No. {number} does not have this item"),
        ));
    }
    Ok(())
}

/// Refuses books in which a voucher's order numbers no longer fit: every voucher with an Order
/// No. is checked against the others (after an order is altered, cancelled or deleted).
///
/// # Errors
/// [`StockError::Invalid`] naming the voucher.
pub fn check_books(books: &Books) -> Result<(), StockError> {
    for v in books.vouchers.values() {
        if v.status != VoucherStatus::Regular {
            continue;
        }
        if !v.inventory_lines.iter().any(|l| l.refs.order.is_some()) {
            continue;
        }
        if let Some((_, Role::Fulfil)) = role_of(kind_of(&books.masters, v)?) {
            check_voucher(v, books).map_err(|e| match e {
                StockError::Invalid { field, reason } => {
                    invalid(&field, format!("{} on {}: {reason}", label(v), v.date))
                }
                other @ (StockError::Money(_)
                | StockError::Unit { .. }
                | StockError::NoStandardCost { .. }
                | StockError::NegativeStockBlocked { .. }) => other,
            })?;
        }
    }
    Ok(())
}

fn side_name(side: TrackingSide) -> &'static str {
    match side {
        TrackingSide::Sales => "sales",
        TrackingSide::Purchase => "purchase",
    }
}

/// The order outstandings of `side` on `as_of`: per order number, party and item, the quantity
/// ordered on regular orders dated on or before `as_of`, less the quantity moved by regular notes
/// and invoices against the order dated on or before `as_of`. Rows with nothing pending are left
/// out; the rows are in order number, then item order.
///
/// # Errors
/// [`StockError::Invalid`] when a voucher names a voucher type that does not exist, or on
/// arithmetic overflow.
pub fn outstanding(
    books: &Books,
    side: TrackingSide,
    as_of: Date,
) -> Result<Vec<Outstanding>, StockError> {
    type Key = (String, LedgerId, StockItemId);
    let overflow = || invalid("inventory_lines", "quantity overflow".to_owned());
    let mut rows: BTreeMap<Key, Outstanding> = BTreeMap::new();
    let mut moved: BTreeMap<Key, Decimal> = BTreeMap::new();
    for v in books.vouchers.values() {
        if v.status != VoucherStatus::Regular || v.date > as_of || v.inventory_lines.is_empty() {
            continue;
        }
        let kind = kind_of(&books.masters, v)?;
        let Some((s, role)) = role_of(kind) else {
            continue;
        };
        let Some(party) = v.party else {
            continue;
        };
        if s != side {
            continue;
        }
        for line in &v.inventory_lines {
            let Some(number) = &line.refs.order else {
                continue;
            };
            let key = (number.clone(), party, line.item);
            match role {
                Role::Order => {
                    let row = rows.entry(key).or_insert_with(|| Outstanding {
                        order: number.clone(),
                        party,
                        item: line.item,
                        order_date: v.date,
                        due: line.refs.due,
                        ordered: Qty(Decimal::ZERO),
                        fulfilled: Qty(Decimal::ZERO),
                        pending: Qty(Decimal::ZERO),
                    });
                    row.ordered =
                        Qty(row.ordered.0.checked_add(line.qty.0).ok_or_else(overflow)?);
                    row.due = match (row.due, line.refs.due) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                }
                Role::Fulfil => {
                    if !line.moves_stock(kind) {
                        continue;
                    }
                    let total = moved.entry(key).or_insert(Decimal::ZERO);
                    *total = total.checked_add(line.qty.0).ok_or_else(overflow)?;
                }
            }
        }
    }
    let mut out = Vec::new();
    for (key, mut row) in rows {
        let done = moved.get(&key).copied().unwrap_or(Decimal::ZERO);
        row.fulfilled = Qty(done);
        row.pending = Qty(row.ordered.0.checked_sub(done).ok_or_else(overflow)?);
        if !row.pending.0.is_zero() {
            out.push(row);
        }
    }
    Ok(out)
}
