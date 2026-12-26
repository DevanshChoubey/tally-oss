//! An item line billed for another quantity than the one that moved (round s111): free goods, or
//! a short bill.
//!
//! Sources, read 2026-12-25:
//!
//! - <https://help.tallysolutions.com/sales-with-free-items/> (last updated 2026-11-23): "you can
//!   record free items by specifying the actual quantity supplied and billing the customer for only
//!   the billed quantity"; Actual is "the total quantity supplied to the customer", Billed "the
//!   quantity for which the customer is billed".
//! - <https://help.tallysolutions.com/sample-xml/>: `RATE` is the "rate for billed quantity", and
//!   `ACTUALQTY` the "actual quantity sent by the supplier. This would affect all inventory reports".
//! - <https://help.tallysolutions.com/company-features-f11-tally/>: the feature "Use separate Actual
//!   and Billed Quantity columns in invoices" ([`crate::Features::actual_billed`]) is "set to No, by
//!   default".
//! - <https://help.tallysolutions.com/release-notes-tallyprime-3-0-1/>: the billed quantity can also
//!   exceed the actual one.
//!
//! So [`crate::InventoryLine::qty`] is the actual quantity, which the stock moves by (its godown
//! allocations add up to it), the rate multiplies [`crate::InventoryLine::billed_qty`], and the
//! goods that moved are worth the line's amount.
//!
//! No page read says which of the two an order, a delivery note's tracking number or a pre-close
//! counts, so [`check`] refuses a billed quantity on those lines for every way into the books.

use ledgerly_core::{Decimal, Paise};

use crate::error::VoucherError;
use crate::voucher::{InventoryLine, Voucher};
use crate::voucher_type::BaseVoucherKind;

/// Whether a line of a voucher of `kind` may be billed for another quantity than it moves.
#[must_use]
pub fn takes_billed(kind: BaseVoucherKind) -> bool {
    match kind {
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

/// Why the billed quantity of `line`, on a voucher of `kind`, cannot be held; `None` when it can, or
/// the line bills its whole quantity.
#[must_use]
pub fn refusal(line: &InventoryLine, kind: BaseVoucherKind) -> Option<&'static str> {
    let billed = line.refs.billed?;
    if !takes_billed(kind) {
        return Some(
            "a billed quantity that differs from the actual one is for invoices, notes and \
             rejections; no page read says which of the two this voucher counts",
        );
    }
    if line.refs.tracking.is_some() {
        return Some(
            "a line with a tracking number cannot be billed for another quantity than its actual \
             one yet: no page read says which of the two the bills pending count",
        );
    }
    if line.refs.order.is_some() || line.refs.preclose.is_some() {
        return Some(
            "a line against an order cannot be billed for another quantity than its actual one \
             yet: no page read says which of the two the order counts",
        );
    }
    if billed.0 < Decimal::ZERO {
        return Some("the billed quantity cannot be below zero");
    }
    if line.qty.0 <= Decimal::ZERO {
        return Some("a line with a billed quantity needs an actual quantity above zero");
    }
    if billed.0 == line.qty.0 {
        return Some("the billed quantity is the actual one; leave it out");
    }
    (billed.0.is_zero() && line.amount != Paise::ZERO)
        .then_some("nothing of the line is billed, so its amount must be zero")
}

/// The one check of billed quantities; [`crate::validate::validate_voucher`] runs it on every voucher
/// that enters the books.
///
/// # Errors
/// [`VoucherError::Invalid`] naming the first line whose billed quantity cannot be held.
pub fn check(v: &Voucher, kind: BaseVoucherKind) -> Result<(), VoucherError> {
    for (index, line) in v.inventory_lines.iter().enumerate() {
        if let Some(reason) = refusal(line, kind) {
            return Err(VoucherError::Invalid {
                field: format!("inventory line {}", index.saturating_add(1)),
                reason: reason.to_owned(),
            });
        }
    }
    Ok(())
}
