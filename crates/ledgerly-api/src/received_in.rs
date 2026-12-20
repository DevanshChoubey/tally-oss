//! An invoice whose amount was received or paid in cash or a bank, with the buyer or supplier as
//! its party (round s33).
//!
//! The product takes Cash or a bank as the Party A/c name of a cash sale and the buyer's details
//! in Party Details ("Select Cash or Bank for cash sales and the party name for credit sales",
//! <https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>, read
//! 2026-12-06). Such an invoice keeps the buyer as its party, so the place of supply and the
//! buyer's registration decide the tax as for any invoice; only the line for the invoice value
//! is on the cash or bank ledger instead of the party, and it carries no bill, since cash and
//! bank ledgers keep no bills.

use ledgerly_core::{LedgerId, Outcome};
use ledgerly_model::{Books, LedgerLine, VoucherMode};

use crate::error::ApiError;
use crate::facade::Api;
use crate::plain_invoice::PlainInvoice;
use crate::voucher_gst::InvoiceGst;

/// What the refusals are for.
const WHAT: &str = "an invoice received in cash or a bank";

/// Why an invoice in a foreign currency is refused.
const FOREX: &str = "an invoice in a foreign currency received in cash is not built";

impl Api {
    /// [`Api::invoice_gst`] for an invoice whose value was received (or paid) in `received`, a
    /// cash or bank ledger, with the buyer (or supplier) as its party: the party line of the
    /// engine's lines goes to `received`, without a bill.
    ///
    /// `Unsupported` when `received` is not under Cash-in-Hand or a bank group, is the party
    /// itself, or the invoice is entered as a voucher, marked reverse charge or priced in a
    /// foreign currency.
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn invoice_gst_received_in(
        &self,
        v: &ledgerly_model::Voucher,
        received: LedgerId,
    ) -> Result<Outcome<InvoiceGst>, ApiError> {
        self.invoice_gst_received_in_picked(
            v,
            received,
            &crate::tax_pick::TaxLedgerPicks::default(),
        )
    }

    /// [`Api::invoice_gst_received_in`] with the tax ledger of each head given, as
    /// [`Api::invoice_gst_picked`] takes them (round s77).
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn invoice_gst_received_in_picked(
        &self,
        v: &ledgerly_model::Voucher,
        received: LedgerId,
        picks: &crate::tax_pick::TaxLedgerPicks,
    ) -> Result<Outcome<InvoiceGst>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(why) = refusal(books, v, received) {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        Ok(match self.invoice_gst_picked(v, &[], picks)? {
            Outcome::Value(gst) if !gst.forex.is_empty() => Outcome::unsupported(WHAT, FOREX),
            Outcome::Value(mut gst) => {
                gst.ledger_lines = moved(gst.ledger_lines, v.party, received);
                Outcome::Value(gst)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }

    /// [`Api::plain_invoice_with_bills`] for an invoice received (or paid) in `received`, as
    /// [`Api::invoice_gst_received_in`] for a company without GST.
    ///
    /// # Errors
    /// As [`Api::plain_invoice_with_bills`].
    pub fn plain_invoice_received_in(
        &self,
        v: &ledgerly_model::Voucher,
        received: LedgerId,
    ) -> Result<Outcome<PlainInvoice>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(why) = refusal(books, v, received) {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        Ok(match self.plain_invoice_with_bills(v, &[])? {
            Outcome::Value(plain) if !plain.forex.is_empty() => Outcome::unsupported(WHAT, FOREX),
            Outcome::Value(mut plain) => {
                plain.ledger_lines = moved(plain.ledger_lines, v.party, received);
                Outcome::Value(plain)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}

/// Why `v` cannot be received in `received`, or `None`.
fn refusal(books: &Books, v: &ledgerly_model::Voucher, received: LedgerId) -> Option<String> {
    if !crate::bank_voucher::is_cash_or_bank(books, received) {
        return Some(
            "the ledger the amount was received in is not a cash or bank ledger".to_owned(),
        );
    }
    if v.party == Some(received) {
        return Some(
            "the cash or bank ledger is the party itself; enter it as the party".to_owned(),
        );
    }
    match v.mode {
        VoucherMode::ItemInvoice | VoucherMode::AccountingInvoice => {}
        VoucherMode::AsVoucher => {
            return Some("an invoice entered as a voucher carries its own lines".to_owned());
        }
    }
    if v.reverse_charge {
        return Some("a reverse-charge invoice received in cash is not built".to_owned());
    }
    if !v.rare.forex.is_empty() {
        return Some(FOREX.to_owned());
    }
    None
}

/// `lines` with the party's line on `received`, without bills. The engine puts the party line
/// first; a line elsewhere on the party (an accounting invoice's particular) stays.
fn moved(
    mut lines: Vec<LedgerLine>,
    party: Option<LedgerId>,
    received: LedgerId,
) -> Vec<LedgerLine> {
    if let Some(first) = lines.first_mut().filter(|l| Some(l.ledger) == party) {
        first.ledger = received;
        first.bills = Vec::new().into();
    }
    lines
}
