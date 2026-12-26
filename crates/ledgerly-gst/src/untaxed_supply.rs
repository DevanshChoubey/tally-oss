//! An outward supply the books hold with no tax although the masters give one (round s111).
//!
//! CGST Act s.31(1) with Rule 46(l) and (m) has a tax invoice state the rate and the amount of tax
//! charged, and s.37 and s.39 have the returns report the supplies made. A sale entered as an
//! invoice with no tax line, on an item or ledger that is taxable, says two things at once: its
//! masters give tax, its ledgers and its party's balance hold none. A return that showed the tax
//! worked out would show a figure the books do not hold (engineering rule A1), so GSTR-1 lists the
//! voucher as a mismatch and GSTR-3B names it, as they do for a tax line that differs
//! ([`crate::posted_tax`]).
//!
//! A sale can also be a bill of before the books began, entered as a voucher to bring it forward. Its
//! tax was charged and returned then, and a supply is taxed once, so the reason names the party's
//! opening bills for it beside saving a new sale with its tax.
//!
//! A credit note has a message of its own, as it may be right without tax: a "financial / commercial
//! credit note", issued "as a commercial transaction between the two contracting parties", leaves
//! the discount in the value of supply (CBIC Circular 92/11/2019-GST para 2(D)(iii) to (v),
//! <https://cbic-gst.gov.in/pdf/circular-cgst-92.pdf>, read 2026-12-25), so it is not the note of
//! CGST Act s.34 that the returns take. Entered as a journal with no tax line it is in no return
//! (the `stray_outward` module names a journal only when it posts GST).
//!
//! Only a voucher that is posted whole is judged: one whose debits equal its credits. The store
//! saves no other; a draft asked about before its tax lines are made has nothing to compare.

use ledgerly_core::{DrCr, Paise};
use ledgerly_model::{BaseVoucherKind, Masters, TaxLedgerKind, Voucher, VoucherMode};

use crate::GstError;
use crate::compute::GstBreakup;

/// Whether `v` is of a kind that reports an outward supply: a sale, a credit note, or a debit note
/// raised on a customer.
fn is_outward(v: &Voucher, base: BaseVoucherKind) -> bool {
    match base {
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote => true,
        BaseVoucherKind::DebitNote => v.rare.customer_debit_note,
        BaseVoucherKind::Purchase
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
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

/// Whether the ledger lines of `v` are a whole entry: there are some, and debits equal credits.
fn balances(v: &Voucher) -> Result<bool, GstError> {
    let (mut dr, mut cr) = (Paise::ZERO, Paise::ZERO);
    for line in &v.ledger_lines {
        match line.amount.side {
            DrCr::Dr => dr = dr.checked_add(line.amount.amount)?,
            DrCr::Cr => cr = cr.checked_add(line.amount.amount)?,
        }
    }
    Ok(!dr.is_zero() && dr == cr)
}

/// Whether `v` has a line on a GST tax ledger, whatever its amount.
fn has_tax_line(v: &Voucher, masters: &Masters) -> bool {
    v.ledger_lines.iter().any(|line| {
        masters
            .ledgers
            .get(&line.ledger)
            .and_then(|l| l.tax)
            .is_some_and(|t| match t.kind {
                TaxLedgerKind::Cgst
                | TaxLedgerKind::Sgst
                | TaxLedgerKind::Utgst
                | TaxLedgerKind::Igst
                | TaxLedgerKind::Cess => true,
                TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => false,
            })
    })
}

/// What to do about a sale (a sales voucher is cancelled, as its number is never freed, and a bill
/// that another voucher settles cannot be cancelled before that voucher is changed): its tax is
/// entered, unless it is an old bill, taxed before the books began.
const SALE_WAY_OUT: &str = "for a sale of this period, open the voucher and save it with its tax (if the amount typed already includes the tax, lower it to the value before tax first), or correct the rate or taxability of its item or ledger; for a bill from before the books begin, already taxed then, add no tax: cancel this voucher and enter the bill, with its own date, in the party's opening balance (for a party that keeps bills, press Ctrl+K and type Opening bills). A receipt set against the bill goes On Account first, and back against the bill after";

/// Why `v` cannot be reported with the tax of `charged`: it is an outward supply posted whole with
/// no GST line, and the masters give tax. `None` when it is anything else, when it stores a GST
/// block, and when no tax is due (an exempt supply, one under LUT, or one on which the e-commerce
/// operator pays the tax, whose `charged` breakup has none).
///
/// # Errors
/// [`GstError`] when a sum overflows.
pub fn untaxed_supply(
    v: &Voucher,
    masters: &Masters,
    charged: &GstBreakup,
) -> Result<Option<String>, GstError> {
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        VoucherMode::AsVoucher => return Ok(None),
    }
    let outward = masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| is_outward(v, t.base));
    if !outward || v.gst.is_some() || has_tax_line(v, masters) || !balances(v)? {
        return Ok(None);
    }
    let t = charged.totals;
    let heads = [
        ("CGST", t.cgst),
        ("SGST", t.sgst),
        ("UTGST", t.utgst),
        ("IGST", t.igst),
        ("cess", t.cess),
    ];
    let due: Vec<String> = heads
        .iter()
        .filter(|(_, tax)| !tax.is_zero())
        .map(|(head, tax)| format!("{head} of Rs {}", tax.to_rupees()))
        .collect();
    if due.is_empty() {
        return Ok(None);
    }
    let due = due.join(" and ");
    let base = masters.voucher_types.get(&v.type_id).map(|t| t.base);
    let credit_note = base == Some(BaseVoucherKind::CreditNote);
    Ok(Some(if credit_note {
        format!(
            "the credit note posts no GST but the masters give {due}. If it reduces the tax of an invoice (CGST Act s.34), open it and save it with its tax. If it is a financial or commercial credit note, which leaves the tax as it was (CBIC Circular 92/11/2019-GST), enter it as a journal instead, debiting a discount ledger and crediting the customer with no tax line, and delete this credit note; no return reads such a journal"
        )
    } else {
        let way_out = if base == Some(BaseVoucherKind::Sales) {
            SALE_WAY_OUT
        } else {
            "open the voucher and save it with its tax, or correct the rate or taxability of its item or ledger"
        };
        format!("the voucher posts no GST but the masters give {due}; {way_out}")
    }))
}
