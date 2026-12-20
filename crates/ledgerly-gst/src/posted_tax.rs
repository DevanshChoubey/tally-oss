//! The tax a voucher posts to GST tax ledgers, compared with the tax the engine computes.
//!
//! A voucher entered here carries a stored GST block and its tax lines agree with the engine
//! (`PostVoucher` checks it). A voucher imported from the other program's file, or pulled live,
//! can post tax that differs from the engine's figure; the importer posts it as the file has it
//! (round s78). The returns must not then report the engine's figure as if the books held it, so
//! GSTR-1 and GSTR-3B call [`posted_tax_difference`] for a voucher with no stored block.
//!
//! The comparison is exact, per head: no source gives a tolerance. Only an invoice-mode voucher of
//! a sales, purchase, credit note or debit note type is compared (the vouchers `PostVoucher`
//! checks). A voucher entered here with no line on a GST tax ledger has nothing to compare; one that
//! came from the other program (it holds that program's reference) is compared as posting no tax,
//! because its tax may be on a ledger whose type was not imported (round s79).

use ledgerly_core::{DrCr, Paise};
use ledgerly_model::{BaseVoucherKind, Masters, TaxLedgerKind, Voucher, VoucherMode};

use crate::GstError;
use crate::compute::GstBreakup;

/// The side the tax lines of a voucher kind are posted on, or `None` for a kind that is not taxed:
/// a sales invoice or debit note credits tax, a purchase or credit note debits it.
#[must_use]
pub fn tax_side(base: BaseVoucherKind) -> Option<DrCr> {
    match base {
        BaseVoucherKind::Sales | BaseVoucherKind::DebitNote => Some(DrCr::Cr),
        BaseVoucherKind::Purchase | BaseVoucherKind::CreditNote => Some(DrCr::Dr),
        BaseVoucherKind::Contra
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

/// A head whose posted tax is not the computed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxDifference {
    /// The head's name: CGST, SGST, UTGST, IGST or cess.
    pub head: &'static str,
    /// What the voucher posts to the head's ledgers, on the side the voucher kind requires, less
    /// what it posts on the other side.
    pub posted: Paise,
    /// What the engine computes.
    pub computed: Paise,
}

impl TaxDifference {
    /// The difference in words, naming both amounts.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "the voucher posts {} of {} paise but the masters give {} paise",
            self.head,
            self.posted.get(),
            self.computed.get()
        )
    }
}

/// The first head, in the order CGST, SGST, UTGST, IGST, cess, whose posted tax differs from
/// `breakup`'s total; `None` when they agree, when the voucher stores a GST block (that case is
/// checked against the block), or when it was entered here and posts to no GST tax ledger.
///
/// # Errors
/// [`GstError`] when a sum overflows.
pub fn posted_tax_difference(
    v: &Voucher,
    masters: &Masters,
    breakup: &GstBreakup,
) -> Result<Option<TaxDifference>, GstError> {
    if v.gst.is_some() {
        return Ok(None);
    }
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        VoucherMode::AsVoucher => return Ok(None),
    }
    let Some(side) = masters
        .voucher_types
        .get(&v.type_id)
        .and_then(|t| tax_side(t.base))
    else {
        return Ok(None);
    };
    let t = breakup.totals;
    let heads = [
        ("CGST", TaxLedgerKind::Cgst, t.cgst),
        ("SGST", TaxLedgerKind::Sgst, t.sgst),
        ("UTGST", TaxLedgerKind::Utgst, t.utgst),
        ("IGST", TaxLedgerKind::Igst, t.igst),
        ("cess", TaxLedgerKind::Cess, t.cess),
    ];
    let mut tax_lines = Vec::new();
    for line in &v.ledger_lines {
        let tax = masters.ledgers.get(&line.ledger).and_then(|l| l.tax);
        if let Some(tax) = tax
            && heads.iter().any(|(_, kind, _)| *kind == tax.kind)
        {
            tax_lines.push((tax.kind, line.amount));
        }
    }
    if tax_lines.is_empty() && v.tally.is_none() {
        return Ok(None);
    }
    for (head, kind, computed) in heads {
        let mut posted = Paise::ZERO;
        for (_, amount) in tax_lines.iter().filter(|(of, _)| *of == kind) {
            posted = if amount.side == side {
                posted.checked_add(amount.amount)?
            } else {
                posted.checked_sub(amount.amount)?
            };
        }
        if posted != computed {
            return Ok(Some(TaxDifference {
                head,
                posted,
                computed,
            }));
        }
    }
    Ok(None)
}
