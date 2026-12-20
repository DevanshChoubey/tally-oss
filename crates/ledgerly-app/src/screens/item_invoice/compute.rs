//! Asks the API for the tax of the invoice on screen (card C2).
//!
//! The screen holds no tax logic (rule C4). It sends the draft voucher to the worker, which runs
//! `Api::invoice_gst`, and shows the answer through `ItemInvoiceScreen::set_gst`. This module only
//! moves the answer's fields into the block the screen shows: nothing is added up here.
//!
//! A company without GST (round s27) gets its invoice lines from `Api::plain_invoice` instead:
//! the party and the sales or purchase ledgers, with no tax, no place of supply and nothing
//! stored for GST.

use ledgerly_api::{Api, ApiError, InvoiceGst, PartyBill, PlainInvoice};
use ledgerly_core::{Decimal, Outcome, Paise};
use ledgerly_model::Voucher;

use super::{GstBlock, GstBlockLine, GstRateRow, GstResult, GstTotal};
use crate::worker::{ApiWorker, Poll, Ticket};

/// The worker's answer: the API's outcome, or the text of its error.
pub(super) type ComputeReply = Result<Outcome<GstBlock>, String>;

/// Queues the computation of `voucher`'s lines on the worker: its tax when `gst_enabled`, its
/// plain lines otherwise, with the value on the cash or bank ledger `received_in` when it is set
/// (round s33). Never blocks.
#[must_use]
pub(super) fn send(
    worker: &ApiWorker,
    voucher: Voucher,
    bills: Vec<PartyBill>,
    (gst_enabled, received_in): (bool, Option<ledgerly_core::LedgerId>),
) -> Ticket<ComputeReply> {
    worker.run(move |api: &mut Api| match (gst_enabled, received_in) {
        (true, None) => api
            .invoice_gst_with_bills(&voucher, &bills)
            .map(|o| o.map(to_block))
            .map_err(|e: ApiError| e.to_string()),
        (true, Some(received)) => api
            .invoice_gst_received_in(&voucher, received)
            .map(|o| o.map(to_block))
            .map_err(|e: ApiError| e.to_string()),
        (false, None) => api
            .plain_invoice_with_bills(&voucher, &bills)
            .map(|o| o.map(plain_block))
            .map_err(|e: ApiError| e.to_string()),
        (false, Some(received)) => api
            .plain_invoice_received_in(&voucher, received)
            .map(|o| o.map(plain_block))
            .map_err(|e: ApiError| e.to_string()),
    })
}

/// Checks a ticket without blocking. `None` while the worker is still busy. A stopped worker is
/// a failure, never a figure.
pub(super) fn settle(ticket: &mut Ticket<ComputeReply>) -> Option<ComputeReply> {
    match ticket.poll() {
        Poll::Pending | Poll::Taken => None,
        Poll::Ready(reply) => Some(reply),
        Poll::Lost => Some(Err(
            "the engine stopped before it answered the tax computation".to_owned(),
        )),
    }
}

/// The screen's view of the worker's answer.
pub(super) fn to_result(reply: ComputeReply) -> GstResult {
    match reply {
        Ok(Outcome::Value(block)) => GstResult::Computed(block),
        Ok(Outcome::Unsupported(u)) => GstResult::Unsupported(u),
        Err(message) => GstResult::Failed(message),
    }
}

/// Copies the API's figures into the block; the display order of the heads is CGST, SGST, UTGST,
/// IGST and heads that are nil are not listed.
fn to_block(gst: InvoiceGst) -> GstBlock {
    let totals = &gst.breakup.totals;
    let heads = [
        ("CGST", totals.cgst),
        ("SGST", totals.sgst),
        ("UTGST", totals.utgst),
        ("IGST", totals.igst),
    ]
    .into_iter()
    .filter(|(_, amount)| !amount.is_zero())
    .map(|(head, amount)| GstTotal {
        head: head.to_owned(),
        amount,
    })
    .collect();
    GstBlock {
        pack_version: gst.breakup.pack_version.clone(),
        lines: gst
            .breakup
            .lines
            .iter()
            .map(|l| GstBlockLine {
                taxable: l.taxable,
                rate_percent: l.rate_percent,
            })
            .collect(),
        taxable_total: gst.breakup.taxable_total,
        rate_rows: gst
            .rate_rows
            .iter()
            .map(|r| GstRateRow {
                head: r.head.clone(),
                rate_percent: r.rate_percent,
                taxable: r.taxable,
                amount: r.amount,
            })
            .collect(),
        heads,
        round_off: gst.breakup.round_off,
        invoice_total: gst.invoice_total,
        ledger_lines: gst.ledger_lines,
        stored: Some(gst.stored),
        eligible_itc: gst.eligible_itc.map(Box::new),
        reverse_charge: gst.reverse_charge.map(Box::new),
        no_tax: gst.no_tax,
        forex: gst.forex,
    }
}

/// The block of an invoice without GST: the API's line values and total, no tax heads, no
/// round-off and nothing stored for GST. Its lines carry no rate: `stored` is `None`, and the
/// screen draws no GST cell for such a block, so the zero is never shown.
fn plain_block(plain: PlainInvoice) -> GstBlock {
    GstBlock {
        pack_version: String::new(),
        lines: plain
            .line_values
            .iter()
            .map(|&taxable| GstBlockLine {
                taxable,
                rate_percent: Decimal::ZERO,
            })
            .collect(),
        taxable_total: plain.invoice_total,
        heads: Vec::new(),
        rate_rows: Vec::new(),
        round_off: Paise::ZERO,
        invoice_total: plain.invoice_total,
        ledger_lines: plain.ledger_lines,
        stored: None,
        eligible_itc: None,
        reverse_charge: None,
        no_tax: None,
        forex: plain.forex,
    }
}
