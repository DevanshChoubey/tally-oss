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
//!   voucher until the numbering starts again (each year by default): another party's order of the
//!   new year may take it (round s110). An order needs a party. An order moves no stock and no account.
//! - A delivery note or sales invoice line may carry the Order No. of a sales order of the same
//!   party with that item; a receipt note or purchase invoice line, of a purchase order. Any other
//!   kind is refused an Order No., and only an order line has a Due on date.
//! - [`outstanding`] is per order number, party and item: the quantity ordered less the quantity
//!   the notes and invoices against the order moved. A fully met line leaves the list.
//! - An invoice line with both a tracking number and an Order No. (round s111) bills goods the note
//!   under the number moved against the order, so the order counts the note alone. A line whose
//!   note is not against that order is refused (the `order_tracking` module, with its source).
//! - **NOT BUILT** a rejection against an order: the rejection pages show one only against a
//!   note's tracking number.
//! - Pre-closing (round s27; <https://help.tallysolutions.com/pre-close-sales-order/> and the
//!   pre-close section of <https://help.tallysolutions.com/purchase-orders/>, read 2026-12-01): a
//!   sales or purchase order line, or a delivery note line against a sales order, may carry a
//!   Pre-Close Quantity with its Reason ([`ledgerly_model::Preclose`]). The order's balance no
//!   longer counts it: `pending = ordered - fulfilled - preclosed`. A pre-close kept on the order
//!   counts from its Closed on date, one on a delivery note from the note's date. A pre-close the
//!   balance cannot hold (more than is still pending, counting every date) is refused, and so is
//!   a later delivery or receipt that would take the balance below nothing. No page read shows a
//!   pre-close on a receipt note (<https://help.tallysolutions.com/receipt-notes/>) or on an
//!   invoice: both are refused.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, LedgerId, Qty, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, InventoryLine, Masters, Preclose, Voucher};

use crate::StockError;
use crate::tracking::{TrackingSide, is_live, restarts_between};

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
    /// Pre-closed on the order line or on delivery notes against it (round s27), in the item's
    /// unit.
    pub preclosed: Qty,
    /// The Reasons for Pre-Close, in the order they were recorded.
    pub reasons: Vec<String>,
    /// The balance: `ordered - fulfilled - preclosed`; negative when more moved than was ordered.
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
                    "{} is of voucher type no. {}, which does not exist",
                    label(v),
                    v.type_id.0
                ),
            )
        })
}

fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
}

/// The order vouchers of the books by side and order number, skipping `skip`.
fn orders_by_number(
    books: &Books,
    skip: Option<VoucherId>,
) -> Result<BTreeMap<(TrackingSide, String), Vec<&Voucher>>, StockError> {
    let mut out: BTreeMap<(TrackingSide, String), Vec<&Voucher>> = BTreeMap::new();
    for v in books.vouchers.values() {
        if Some(v.id) == skip || !is_live(v) || v.inventory_lines.is_empty() {
            continue;
        }
        let Some((side, Role::Order)) = role_of(kind_of(&books.masters, v)?) else {
            continue;
        };
        for line in &v.inventory_lines {
            if let Some(number) = &line.refs.order {
                out.entry((side, number.clone())).or_default().push(v);
            }
        }
    }
    Ok(out)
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
        .any(|l| l.refs.order.is_some() || l.refs.due.is_some() || l.refs.preclose.is_some());
    if !any_ref && !matches!(role, Some((_, Role::Order))) {
        return Ok(());
    }
    for (index, line) in v.inventory_lines.iter().enumerate() {
        if let Some(p) = &line.refs.preclose {
            let field = format!("inventory line {}", index.saturating_add(1));
            check_preclose(v, kind, line, p, &field)?;
        }
    }
    let Some((side, role)) = role else {
        return Err(invalid(
            "inventory_lines",
            "only orders, delivery and receipt notes and sales and purchase invoices carry an Order No.".to_owned(),
        ));
    };
    crate::order_tracking::check_lines(books, v, kind, side)?;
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
                let taken = orders
                    .get(&(side, number.clone()))
                    .into_iter()
                    .flatten()
                    .find(|o| o.party == v.party || !restarts_between(&books.masters, v, o));
                if let Some(other) = taken {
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
            Role::Fulfil => check_against(v, line, side, number, &orders, &field)?,
        }
    }
    check_balance(books, Some(v))
}

/// Refuses a pre-close that is not on an order line or on a delivery note line against a sales
/// order, or that lacks its quantity, reason or (on the order) Closed on date.
fn check_preclose(
    v: &Voucher,
    kind: BaseVoucherKind,
    line: &InventoryLine,
    p: &Preclose,
    field: &str,
) -> Result<(), StockError> {
    let on_order = match kind {
        BaseVoucherKind::SalesOrder | BaseVoucherKind::PurchaseOrder => true,
        BaseVoucherKind::DeliveryNote if line.refs.order.is_some() => false,
        BaseVoucherKind::DeliveryNote => {
            return Err(invalid(
                field,
                "a delivery note line can pre-close only an order it is against; pick its Order No.".to_owned(),
            ));
        }
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock => {
            return Err(invalid(
                field,
                "only an order line, or a delivery note line against a sales order, takes a pre-close quantity: no page read covers a pre-close on any other voucher".to_owned(),
            ));
        }
    };
    if p.qty.0 <= Decimal::ZERO {
        return Err(invalid(
            field,
            "the pre-close quantity must be more than zero".to_owned(),
        ));
    }
    if p.reason.trim().is_empty() {
        return Err(invalid(field, "a pre-close needs its reason".to_owned()));
    }
    match (on_order, p.on) {
        (true, None) => Err(invalid(
            field,
            "a pre-close kept on the order needs its Closed on date".to_owned(),
        )),
        (true, Some(on)) if on < v.date => Err(invalid(
            field,
            format!(
                "the pre-close's Closed on date {on} is before the order's date {}",
                v.date
            ),
        )),
        (false, Some(_)) => Err(invalid(
            field,
            "a delivery note's pre-close counts from the note's date and takes no Closed on date"
                .to_owned(),
        )),
        (true, Some(_)) | (false, None) => Ok(()),
    }
}

/// Refuses books (with `v` in place of the stored voucher with its id, when given) in which an
/// order with a pre-close has more pre-closed than ordered less delivered, counting every
/// date.
fn check_balance(books: &Books, v: Option<&Voucher>) -> Result<(), StockError> {
    let rows = totals(books, TrackingSide::Sales, None, v)?
        .into_values()
        .chain(totals(books, TrackingSide::Purchase, None, v)?.into_values());
    for row in rows {
        if row.preclosed.0.is_zero() {
            continue;
        }
        let open = row
            .ordered
            .0
            .checked_sub(row.fulfilled.0)
            .ok_or_else(|| invalid("inventory_lines", "quantity overflow".to_owned()))?;
        if row.preclosed.0 > open {
            return Err(invalid(
                "inventory_lines",
                format!(
                    "Order No. {}: {} pre-closed is more than the {} ordered and not delivered; lower the pre-close quantity",
                    row.order, row.preclosed.0, open
                ),
            ));
        }
    }
    Ok(())
}

/// A note or invoice line against Order No. `number`: the order must exist on the same side, be
/// the voucher's party's and have the line's item.
fn check_against(
    v: &Voucher,
    line: &InventoryLine,
    side: TrackingSide,
    number: &str,
    orders: &BTreeMap<(TrackingSide, String), Vec<&Voucher>>,
    field: &str,
) -> Result<(), StockError> {
    let numbered = orders.get(&(side, number.to_owned()));
    let Some(order) = numbered.and_then(|held| {
        let own = held.iter().find(|o| o.party == v.party);
        own.or(held.last())
    }) else {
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
        if !is_live(v) {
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
    check_balance(books, None)
}

fn side_name(side: TrackingSide) -> &'static str {
    match side {
        TrackingSide::Sales => "sales",
        TrackingSide::Purchase => "purchase",
    }
}

/// The order outstandings of `side` on `as_of`: per order number, party and item, the quantity
/// ordered on regular and post-dated orders dated on or before `as_of`, less the quantity moved by such notes
/// and invoices against the order dated on or before `as_of`, less the quantity pre-closed by then
/// (round s27). Rows with nothing pending are left out; the rows are in order number, then item
/// order.
///
/// # Errors
/// [`StockError::Invalid`] when a voucher names a voucher type that does not exist, or on
/// arithmetic overflow.
pub fn outstanding(
    books: &Books,
    side: TrackingSide,
    as_of: Date,
) -> Result<Vec<Outstanding>, StockError> {
    Ok(totals(books, side, Some(as_of), None)?
        .into_values()
        .filter(|row| !row.pending.0.is_zero())
        .collect())
}

/// The lines of `side`'s regular and post-dated orders dated on or before `as_of`, each with its
/// party and Order No.; an order with no party, which the outstandings leave out, has none.
pub(crate) fn order_lines(
    books: &Books,
    side: TrackingSide,
    as_of: Date,
) -> Result<Vec<(LedgerId, &InventoryLine, &str)>, StockError> {
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if !is_live(v) || v.date > as_of || v.inventory_lines.is_empty() {
            continue;
        }
        let Some(party) = v.party else {
            continue;
        };
        if role_of(kind_of(&books.masters, v)?) != Some((side, Role::Order)) {
            continue;
        }
        for line in &v.inventory_lines {
            if let Some(number) = line.refs.order.as_deref() {
                out.push((party, line, number));
            }
        }
    }
    Ok(out)
}

type Key = (String, LedgerId, StockItemId);

/// Every order line of `side` with its totals, counting what is dated on or before `as_of` (every
/// date when `None`), with `replace` in place of the stored voucher with its id.
fn totals(
    books: &Books,
    side: TrackingSide,
    as_of: Option<Date>,
    replace: Option<&Voucher>,
) -> Result<BTreeMap<Key, Outstanding>, StockError> {
    let overflow = || invalid("inventory_lines", "quantity overflow".to_owned());
    let counts = |d: Date| as_of.is_none_or(|a| d <= a);
    let mut rows: BTreeMap<Key, Outstanding> = BTreeMap::new();
    let mut moved: BTreeMap<Key, Decimal> = BTreeMap::new();
    let mut closed: BTreeMap<Key, (Decimal, Vec<String>)> = BTreeMap::new();
    let stored = books
        .vouchers
        .values()
        .filter(|v| replace.is_none_or(|r| r.id != v.id));
    for v in stored.chain(replace) {
        if !is_live(v) || !counts(v.date) || v.inventory_lines.is_empty() {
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
            if let Some(p) = &line.refs.preclose
                && counts(p.on.unwrap_or(v.date))
            {
                let entry = closed.entry(key.clone()).or_default();
                entry.0 = entry.0.checked_add(p.qty.0).ok_or_else(overflow)?;
                entry.1.push(p.reason.clone());
            }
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
                        preclosed: Qty(Decimal::ZERO),
                        reasons: Vec::new(),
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
    for (key, row) in &mut rows {
        let done = moved.get(key).copied().unwrap_or(Decimal::ZERO);
        let (pre, reasons) = closed.remove(key).unwrap_or_default();
        row.fulfilled = Qty(done);
        row.preclosed = Qty(pre);
        row.reasons = reasons;
        let open = row.ordered.0.checked_sub(done).ok_or_else(overflow)?;
        row.pending = Qty(open.checked_sub(pre).ok_or_else(overflow)?);
    }
    Ok(rows)
}

/// One row of the order outstandings to pre-close from the report (Alt+W): the row's Order No.,
/// party and item, with the Pre-Close Quantity and the Reason for Pre-Close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecloseRequest {
    /// The Order No.
    pub order: String,
    /// The order's party.
    pub party: LedgerId,
    /// The item.
    pub item: StockItemId,
    /// The Pre-Close Quantity, in the item's unit.
    pub qty: Qty,
    /// The Reason for Pre-Close.
    pub reason: String,
}

/// The order vouchers of `side` altered to carry the pre-closes of `picks`, closed on `on`: one
/// voucher per order touched, in voucher id order, each already checked against `books` as an
/// alteration would be.
///
/// The pre-close is kept on the order's own line, as the order voucher's Stock Item Allocations
/// keep it (<https://help.tallysolutions.com/pre-close-sales-order/>, read 2026-12-01).
///
/// # Errors
/// [`StockError::Invalid`] when a row names no regular order line of `side` with that number,
/// party and item; when its line already carries a pre-close (one line keeps one pre-close with
/// its own date: alter the order to change it); or when the altered order would be refused.
pub fn preclose_vouchers(
    books: &Books,
    side: TrackingSide,
    picks: &[PrecloseRequest],
    on: Date,
) -> Result<Vec<Voucher>, StockError> {
    let mut altered: BTreeMap<VoucherId, Voucher> = BTreeMap::new();
    for pick in picks {
        let found = books.vouchers.values().find_map(|v| {
            if !is_live(v) || v.party != Some(pick.party) {
                return None;
            }
            let Ok(kind) = kind_of(&books.masters, v) else {
                return None;
            };
            if role_of(kind) != Some((side, Role::Order)) {
                return None;
            }
            v.inventory_lines
                .iter()
                .position(|l| l.item == pick.item && l.refs.order.as_ref() == Some(&pick.order))
                .map(|index| (v.id, index))
        });
        let Some((id, index)) = found else {
            return Err(invalid(
                "order",
                format!(
                    "Order No. {} has no open order line of that party and item to pre-close",
                    pick.order
                ),
            ));
        };
        let voucher = match altered.entry(id) {
            std::collections::btree_map::Entry::Occupied(held) => held.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let Some(stored) = books.vouchers.get(&id) else {
                    return Err(invalid("order", format!("voucher {} is gone", id.0)));
                };
                slot.insert(stored.clone())
            }
        };
        let Some(line) = voucher.inventory_lines.get_mut(index) else {
            return Err(invalid("order", format!("voucher {} lost a line", id.0)));
        };
        if line.refs.preclose.is_some() {
            return Err(invalid(
                "order",
                format!(
                    "Order No. {} is already pre-closed on this line; alter the order to change its pre-close",
                    pick.order
                ),
            ));
        }
        line.refs.preclose = Some(Preclose {
            qty: pick.qty,
            reason: pick.reason.clone(),
            on: Some(on),
        });
    }
    for v in altered.values() {
        check_voucher(v, books)?;
    }
    Ok(altered.into_values().collect())
}

/// The rows that pre-close order voucher `id` completely on `on` (the order's Alt+W): each of its
/// lines still pending on `on`, for the whole of that balance, with `reason`; and the order's
/// side.
///
/// # Errors
/// [`StockError::Invalid`] when `id` is not a regular sales or purchase order, or nothing of it is
/// pending on `on`.
pub fn complete_preclose(
    books: &Books,
    id: VoucherId,
    reason: &str,
    on: Date,
) -> Result<(TrackingSide, Vec<PrecloseRequest>), StockError> {
    let v = books
        .vouchers
        .get(&id)
        .ok_or_else(|| invalid("order", format!("voucher {} is not in the books", id.0)))?;
    let side = match role_of(kind_of(&books.masters, v)?) {
        Some((side, Role::Order)) if is_live(v) => side,
        Some((_, Role::Order | Role::Fulfil)) | None => {
            return Err(invalid(
                "order",
                "only a sales or purchase order that is not cancelled is pre-closed with Alt+W"
                    .to_owned(),
            ));
        }
    };
    let Some(party) = v.party else {
        return Err(invalid("party", "an order needs its party".to_owned()));
    };
    let open = totals(books, side, Some(on), None)?;
    let mut picks = Vec::new();
    for line in &v.inventory_lines {
        let Some(number) = &line.refs.order else {
            continue;
        };
        let Some(row) = open.get(&(number.clone(), party, line.item)) else {
            continue;
        };
        if row.pending.0 > Decimal::ZERO {
            picks.push(PrecloseRequest {
                order: number.clone(),
                party,
                item: line.item,
                qty: row.pending,
                reason: reason.to_owned(),
            });
        }
    }
    if picks.is_empty() {
        return Err(invalid(
            "order",
            format!("nothing of this order is pending on {on} to pre-close"),
        ));
    }
    Ok((side, picks))
}
