//! The tax a voucher posts to GST tax ledgers, compared with the tax the engine computes.
//!
//! A voucher entered here carries a stored GST block and its tax lines agree with the engine
//! (`PostVoucher` checks it). A voucher imported from the other program's file, or pulled live,
//! can post tax that differs from the engine's figure; the importer posts it as the file has it
//! (round s78). The returns must not then report the engine's figure as if the books held it, so
//! GSTR-1 and GSTR-3B call [`posted_tax_difference`] for a voucher with no stored block, and
//! [`stored_tax_difference`] for one that has it: the masters can change after the voucher is saved
//! (an item's rate, a party's State), and then neither the ledgers nor the invoice hold the tax
//! worked out again (round s110).
//!
//! The comparison is exact, per head: no source gives a tolerance. Only an invoice-mode voucher of
//! a sales, purchase, credit note or debit note type is compared (the vouchers `PostVoucher`
//! checks). A voucher entered here with no line on a GST tax ledger has nothing to compare; one that
//! came from the other program (it holds that program's reference) is compared as posting no tax,
//! because its tax may be on a ledger whose type was not imported (round s79).

use ledgerly_core::{Decimal, DrCr, Gstin, Paise, RoundingRule, round_rupees_to_paise};
use ledgerly_model::{
    BaseVoucherKind, Books, EcommerceSection, EcommerceSupply, Masters, TaxLedgerKind, Voucher,
    VoucherMode,
};

use crate::GstError;
use crate::compute::{GstBreakup, TaxTotals};

/// Whether the seller charges no tax on `v` because an e-commerce operator pays it under CGST Act
/// s.9(5): a sale that names the operator with that section, or a credit note on such a sale
/// (found through its reference). The Circular 167/23/2021-GST (read 2026-12-20,
/// <https://www.gstcouncil.gov.in/sites/default/files/2024-06/circular-167-2021-gst.pdf>, answer to
/// question 10) says the invoice for such a supply "will be issued by ECO", so the seller's own
/// voucher carries the taxable value and no tax, as a purchase under reverse charge does. A credit
/// note whose invoice cannot be found is taken as charging tax; GSTR-1 holds it back by name.
#[must_use]
pub fn operator_pays_tax(books: &Books, v: &Voucher) -> bool {
    matches!(supply(books, v), Ok(Some(s)) if s.section == EcommerceSection::Pays95)
}

/// The operator and section of a sale, or of the sale a credit note corrects; `None` for any other
/// voucher. The `Err` is why a credit note's sale cannot be told.
fn supply(books: &Books, v: &Voucher) -> Result<Option<EcommerceSupply>, String> {
    let Some(base) = books.masters.voucher_types.get(&v.type_id).map(|t| t.base) else {
        return Ok(None);
    };
    match base {
        BaseVoucherKind::Sales => crate::gstr1::supply_of(books, v, false),
        BaseVoucherKind::CreditNote => crate::gstr1::supply_of(books, v, true),
        BaseVoucherKind::DebitNote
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
        | BaseVoucherKind::PurchaseOrder => Ok(None),
    }
}

/// The section and the operator's GSTIN of a sale made through an e-commerce operator, or of a
/// credit note on one; `None` for any other voucher.
///
/// # Errors
/// Why it cannot be told, in words for the user: the credit note's invoice is not found, or the
/// ledger named is not marked as an operator.
pub fn operator_of(
    books: &Books,
    v: &Voucher,
) -> Result<Option<(EcommerceSection, Gstin)>, String> {
    let Some(found) = supply(books, v)? else {
        return Ok(None);
    };
    Ok(Some((
        found.section,
        crate::gstr1::operator_gstin(books, &found)?,
    )))
}

/// The tax the seller's voucher charges: `breakup` as it is, or, when the operator pays the tax
/// (see [`operator_pays_tax`]), the same taxable lines with no tax and the invoice rounded to the
/// rupee on the taxable value alone. The tax is still worked out for GSTR-1 Table 14(b) from the
/// unchanged breakup.
///
/// # Errors
/// [`GstError`] when the rounding overflows.
pub fn charged_breakup(
    books: &Books,
    v: &Voucher,
    breakup: &GstBreakup,
) -> Result<GstBreakup, GstError> {
    let mut out = breakup.clone();
    if !operator_pays_tax(books, v) {
        return Ok(out);
    }
    for l in &mut out.lines {
        l.cgst = Decimal::ZERO;
        l.sgst = Decimal::ZERO;
        l.utgst = Decimal::ZERO;
        l.igst = Decimal::ZERO;
        l.cess = Decimal::ZERO;
    }
    let total = out.taxable_total;
    let rounded = round_rupees_to_paise(total.to_rupees(), RoundingRule::HalfUpToRupee)?;
    out.totals = TaxTotals {
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        utgst: Paise::ZERO,
        igst: Paise::ZERO,
        cess: Paise::ZERO,
    };
    out.total_before_round_off = total;
    out.round_off = rounded.checked_sub(total)?;
    Ok(out)
}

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
    /// what it posts on the other side; or what its stored GST block holds
    /// ([`stored_tax_difference`]).
    pub posted: Paise,
    /// What the engine computes.
    pub computed: Paise,
}

impl TaxDifference {
    /// The difference in words, naming both amounts.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "the voucher posts {} of Rs {} but the masters give Rs {}",
            self.head,
            self.posted.to_rupees(),
            self.computed.to_rupees()
        )
    }

    /// As [`TaxDifference::describe`], for a difference [`stored_tax_difference`] found.
    #[must_use]
    pub fn describe_stored(&self) -> String {
        format!(
            "the voucher was saved with {} of Rs {} but the masters now give Rs {}; open and save the voucher again, or put the masters back",
            self.head,
            self.posted.to_rupees(),
            self.computed.to_rupees()
        )
    }
}

/// The first head, in the order CGST, SGST, UTGST, IGST, cess, whose tax in the voucher's stored
/// GST block differs from `breakup`'s total; `None` when they agree or the voucher stores no block
/// (see [`posted_tax_difference`] for that case).
///
/// # Errors
/// [`GstError`] when a sum overflows.
pub fn stored_tax_difference(
    v: &Voucher,
    breakup: &GstBreakup,
) -> Result<Option<TaxDifference>, GstError> {
    let Some(stored) = &v.gst else {
        return Ok(None);
    };
    for (head, kind, computed) in heads_of(breakup.totals) {
        let mut posted = Paise::ZERO;
        for line in stored.lines.iter().filter(|l| l.kind == kind) {
            posted = posted.checked_add(line.tax)?;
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

/// Each head's name, ledger kind and total.
const fn heads_of(t: TaxTotals) -> [(&'static str, TaxLedgerKind, Paise); 5] {
    [
        ("CGST", TaxLedgerKind::Cgst, t.cgst),
        ("SGST", TaxLedgerKind::Sgst, t.sgst),
        ("UTGST", TaxLedgerKind::Utgst, t.utgst),
        ("IGST", TaxLedgerKind::Igst, t.igst),
        ("cess", TaxLedgerKind::Cess, t.cess),
    ]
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
    let heads = heads_of(breakup.totals);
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
