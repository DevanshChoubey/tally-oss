//! The original invoice of a credit or debit note: its date and the quantity of each item.
//!
//! A credit note names the tax invoice it corrects (CGST Act s.34, Rule 53(1A)); a debit note of a
//! purchase return goes against the supplier's bill. The note screen shows the invoice's date and
//! quantities beside the lines; they come from here, never from the screen.

use ledgerly_core::{Date, Gstin, LedgerId, MoneyError, Outcome, Qty, StockItemId};
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherStatus};

use ledgerly_gst::GstError;

use crate::error::ApiError;
use crate::facade::Api;

/// One item of the original invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoicedLine {
    /// The stock item.
    pub item: StockItemId,
    /// Its name.
    pub name: String,
    /// The symbol of the unit the line was in.
    pub unit_symbol: String,
    /// The quantity invoiced, summed over the lines of the item.
    pub qty: Qty,
}

/// The original invoice of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoicedAgainst {
    /// The invoice number (a sales voucher's number, or the supplier's bill number).
    pub number: String,
    /// The invoice date (a purchase's bill date when it has one, else the voucher date).
    pub date: Date,
    /// The items, in the order of the invoice's lines.
    pub lines: Vec<InvoicedLine>,
}

/// The kind of voucher a note of `kind` goes against, or `None` for a kind that is not a note.
fn original_kind(kind: BaseVoucherKind) -> Option<BaseVoucherKind> {
    match kind {
        BaseVoucherKind::CreditNote => Some(BaseVoucherKind::Sales),
        BaseVoucherKind::DebitNote => Some(BaseVoucherKind::Purchase),
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

/// Whether `v` records another of the company's GSTINs than `own`, as far as both are said.
fn of_another(own: Option<&Gstin>, v: &Voucher) -> bool {
    match (own, &v.rare.gst_registration) {
        (Some(own), Some(held)) => own != held,
        (None, _) | (_, None) => false,
    }
}

impl Api {
    /// The invoice a note of `kind` (credit or debit) against `party` refers to by `reference`:
    /// for a credit note a sales voucher of that party with that number; for a debit note a
    /// purchase of that party whose supplier bill number is `reference`. Cancelled vouchers are
    /// not found. The date is the bill date of a purchase when it has one. Of several invoices with
    /// one number (they start again each year) it is the latest.
    ///
    /// `Unsupported` for a kind that is not a note, a reference that matches nothing, or an
    /// invoice without stock lines (there is no quantity to show).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed; [`ApiError::Gst`] when
    /// quantities overflow.
    pub fn invoiced_against(
        &self,
        kind: BaseVoucherKind,
        party: LedgerId,
        reference: &str,
    ) -> Result<Outcome<InvoicedAgainst>, ApiError> {
        self.invoiced_against_of(kind, party, reference, None)
    }

    /// [`Api::invoiced_against`] for a note of the company's GSTIN `own` (round s110): an invoice
    /// that records another GSTIN is not found, since each GSTIN numbers its own (CGST Rule 46(b))
    /// and has its own purchases. `None` when the note does not say, or the company has one GSTIN.
    ///
    /// # Errors
    /// As [`Api::invoiced_against`].
    pub fn invoiced_against_of(
        &self,
        kind: BaseVoucherKind,
        party: LedgerId,
        reference: &str,
        own: Option<&Gstin>,
    ) -> Result<Outcome<InvoicedAgainst>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(original) = original_kind(kind) else {
            return Ok(Outcome::unsupported(
                "original invoice",
                "only a credit note or a debit note has an original invoice",
            ));
        };
        let wanted = reference.trim();
        let named_so = books.vouchers.values().filter(|v| {
            let is_original = books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == original);
            // A debit note's original is the supplier's bill, found by the bill number the
            // purchase carries as its reference; a credit note's is a sales voucher's number.
            let named = if original == BaseVoucherKind::Purchase {
                v.reference.as_deref()
            } else {
                v.number.as_deref()
            };
            is_original
                && !of_another(own, v)
                && v.party == Some(party)
                && v.status != VoucherStatus::Cancelled
                && !wanted.is_empty()
                && named.is_some_and(|n| n.trim().eq_ignore_ascii_case(wanted))
        });
        // Numbers start again each year, so several invoices of the party may have this one: the
        // note is taken to be about the latest, whose date the screen shows beside it.
        let found = named_so.max_by_key(|v| (v.reference_date.unwrap_or(v.date), v.id));
        let Some(invoice) = found else {
            return Ok(Outcome::unsupported(
                "original invoice",
                format!("no invoice of this party is numbered {wanted}"),
            ));
        };
        let mut lines: Vec<InvoicedLine> = Vec::new();
        for l in &invoice.inventory_lines {
            let (Some(name), Some(symbol)) = (
                books
                    .masters
                    .stock_items
                    .get(&l.item)
                    .map(|i| i.name.clone()),
                books.masters.units.get(&l.unit).map(|u| u.symbol.clone()),
            ) else {
                return Ok(Outcome::unsupported(
                    "original invoice quantities",
                    format!("{wanted} names a stock item or unit that is not in the masters"),
                ));
            };
            if let Some(existing) = lines
                .iter_mut()
                .find(|x| x.item == l.item && x.unit_symbol == symbol)
            {
                existing.qty = Qty(existing
                    .qty
                    .0
                    .checked_add(l.qty.0)
                    .ok_or_else(|| ApiError::Gst(GstError::from(MoneyError::Overflow)))?);
            } else {
                lines.push(InvoicedLine {
                    item: l.item,
                    name,
                    unit_symbol: symbol,
                    qty: l.qty,
                });
            }
        }
        if lines.is_empty() {
            return Ok(Outcome::unsupported(
                "original invoice quantities",
                format!("{wanted} has no stock lines, so there is no quantity to show"),
            ));
        }
        Ok(Outcome::Value(InvoicedAgainst {
            number: wanted.to_owned(),
            date: invoice.reference_date.unwrap_or(invoice.date),
            lines,
        }))
    }
}
