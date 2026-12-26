//! An invoice line that carries both a tracking number and an Order No. (round s111).
//!
//! Source: the receipt note page (<https://help.tallysolutions.com/receipt-notes/>, last updated
//! 2026-11-23, read 2026-12-25): when an invoice is recorded against a receipt note, "If you have
//! generated the receipt note against a purchase order, the purchase order details also get
//! prefilled", and on the line "the Tracking No. and Order No. will be auto-filled based on the
//! receipt note and order number reference". So a line with both is the ordinary bill of goods
//! ordered and then noted, and it names the order the note already met.
//!
//! The goods are ordered once and move once. The note moved them (the delivery note page,
//! <https://help.tallysolutions.com/delivery-note/>, read 2026-12-25: "the stock value is updated
//! when the Delivery Note is recorded"), so the order counts the note's quantity, from the note's
//! date, and nothing again for the invoice. Counted twice, an order for 10 noted and billed in full
//! would show 10 too many.
//!
//! That holds only while a note of the party under the tracking number is itself against the order
//! for the item, and has moved at least what is billed under both numbers. [`check_lines`] refuses
//! the rest: with no such note the order would never count the goods the line names it for.

use ledgerly_core::{Decimal, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};

use crate::StockError;
use crate::tracking::{TrackingSide, is_live};

/// The line's numbers and item.
#[derive(Debug, Clone, Copy)]
struct BothNumbers<'a> {
    /// The side of the invoice.
    side: TrackingSide,
    /// The tracking number.
    tracking: &'a str,
    /// The Order No.
    order: &'a str,
    /// The item.
    item: StockItemId,
}

/// The quantity of `v`'s lines under both numbers.
fn quantity(v: &Voucher, line: BothNumbers<'_>) -> Result<Decimal, StockError> {
    let mut sum = Decimal::ZERO;
    for l in &v.inventory_lines {
        if l.item == line.item
            && l.refs.tracking.as_deref() == Some(line.tracking)
            && l.refs.order.as_deref() == Some(line.order)
        {
            sum = sum
                .checked_add(l.qty.0)
                .ok_or_else(|| invalid("inventory_lines", "quantity overflow".to_owned()))?;
        }
    }
    Ok(sum)
}

fn invalid(field: &str, reason: String) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

/// Refuses invoice `v`, of kind `kind`, when a line's tracking number and Order No. do not name
/// goods a note moved against that order (module docs). `v` replaces the stored voucher with its
/// id.
///
/// # Errors
/// [`StockError::Invalid`] naming the line and what to do.
pub(crate) fn check_lines(
    books: &Books,
    v: &Voucher,
    kind: BaseVoucherKind,
    side: TrackingSide,
) -> Result<(), StockError> {
    for (index, line) in v.inventory_lines.iter().enumerate() {
        // An invoice line with a tracking number is the one that moves no stock of its own.
        if line.moves_stock(kind) {
            continue;
        }
        if let (Some(tracking), Some(order)) = (&line.refs.tracking, &line.refs.order) {
            let both = BothNumbers {
                side,
                tracking,
                order,
                item: line.item,
            };
            let field = format!("inventory line {}", index.saturating_add(1));
            check_line(books, v, both, &field)?;
        }
    }
    Ok(())
}

/// One line's part of [`check_lines`].
fn check_line(
    books: &Books,
    v: &Voucher,
    line: BothNumbers<'_>,
    field: &str,
) -> Result<(), StockError> {
    let (note, bill, name) = match line.side {
        TrackingSide::Sales => (
            BaseVoucherKind::DeliveryNote,
            BaseVoucherKind::Sales,
            "delivery note",
        ),
        TrackingSide::Purchase => (
            BaseVoucherKind::ReceiptNote,
            BaseVoucherKind::Purchase,
            "receipt note",
        ),
    };
    let add = |a: Decimal, b: Decimal| {
        a.checked_add(b)
            .ok_or_else(|| invalid(field, "quantity overflow".to_owned()))
    };
    let mut moved = Decimal::ZERO;
    let mut billed = quantity(v, line)?;
    for other in books.vouchers.values() {
        if other.id == v.id || !is_live(other) || other.party != v.party {
            continue;
        }
        let kind = books
            .masters
            .voucher_types
            .get(&other.type_id)
            .map(|t| t.base);
        if kind == Some(note) {
            moved = add(moved, quantity(other, line)?)?;
        } else if kind == Some(bill) {
            billed = add(billed, quantity(other, line)?)?;
        }
    }
    let BothNumbers {
        tracking, order, ..
    } = line;
    if moved.is_zero() {
        return Err(invalid(
            field,
            format!(
                "no {name} under tracking number {tracking} is against Order No. {order} for this item; the note moves the goods, so the order counts the note: put the Order No. on the {name}, or leave it off this line"
            ),
        ));
    }
    if billed > moved {
        return Err(invalid(
            field,
            format!(
                "{} billed under tracking number {tracking} and Order No. {order} is more than the {} on its {name}; put the rest on a line with no tracking number",
                billed.normalize(),
                moved.normalize()
            ),
        ));
    }
    Ok(())
}
