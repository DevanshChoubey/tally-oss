//! The recipient's invoice and the payment voucher for a reverse-charge purchase, printed (round
//! s68; CGST Act s.31(3)(f) and (g), Rules 46 and 52).
//!
//! The particulars come from `ledgerly_gst::rcm_documents` and the tax from the reverse-charge
//! working of the saved purchase; nothing is computed here. The pages are laid out by
//! `ledgerly-print` as a two-column table of particulars, the way the integrity certificate is.
//!
//! The serial number is an input (the books have no numbering for these documents); it is checked
//! against the characters and length the rules allow. The date the supply was received is an input
//! of the recipient's invoice with no default (the books do not hold it, and it fixes the Rule 47A
//! last day). The payment voucher does not use it.
//!
//! Round s71 remembers what was issued and checks the number against the others of the financial
//! year (see `rcm_issued`); the two functions here stay the read-only builders and never write.
//!
//! A payment voucher is accepted only when its bill allocations against the supplier name the
//! purchase's own bill for the whole amount paid.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, DrCr, Outcome, Paise, VoucherId};
use ledgerly_gst::GstError;
use ledgerly_gst::compute::{TaxHeads, TaxTotals};
use ledgerly_gst::rcm::{RcmLiability, RcmPayable, reverse_charge_for_company};
use ledgerly_gst::rcm_documents::{
    DocumentInputs, DocumentParty, PaymentVoucherDoc, SelfInvoice, payment_voucher, self_invoice,
};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher, VoucherStatus};
use ledgerly_print::pdf::{
    ColumnAlign, PrintedDocument, ReportPage, RowStyle, render_report_pages_with,
};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;

use crate::error::ApiError;
use crate::facade::Api;

/// Title of the recipient's invoice.
const SELF_INVOICE_TITLE: &str = "Invoice for supply received under reverse charge";
/// Title of the payment voucher.
const PAYMENT_VOUCHER_TITLE: &str = "Payment voucher for supply under reverse charge";

pub(crate) fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

fn party_rows(rows: &mut Vec<Vec<String>>, role: &str, p: &DocumentParty, none_gstin: &str) {
    let mut row = |label: String, value: String| rows.push(vec![label, value]);
    row(format!("{role}: name"), p.name.clone());
    row(format!("{role}: address"), p.address.clone());
    row(
        format!("{role}: GSTIN"),
        p.gstin.clone().unwrap_or_else(|| none_gstin.to_owned()),
    );
}

fn tax_rows(rows: &mut Vec<Vec<String>>, heads: TaxHeads, t: &TaxTotals) {
    let mut row = |label: &str, amount: Paise| {
        rows.push(vec![label.to_owned(), format_inr(amount)]);
    };
    match heads {
        TaxHeads::CgstSgst => {
            row("Central tax payable", t.cgst);
            row("State tax payable", t.sgst);
        }
        TaxHeads::CgstUtgst => {
            row("Central tax payable", t.cgst);
            row("Union territory tax payable", t.utgst);
        }
        TaxHeads::Igst => row("Integrated tax payable", t.igst),
    }
}

fn rate_text(r: ledgerly_core::Decimal, heads: TaxHeads) -> String {
    let each = match heads {
        TaxHeads::CgstSgst => " (central tax and state tax, half each)",
        TaxHeads::CgstUtgst => " (central tax and union territory tax, half each)",
        TaxHeads::Igst => " (integrated tax)",
    };
    format!("{}%{each}", r.normalize())
}

fn page(
    company: &str,
    title: &str,
    period: String,
    rows: Vec<Vec<String>>,
    notes: Vec<String>,
) -> ReportPage {
    let styles = vec![RowStyle::Plain; rows.len()];
    ReportPage {
        company: company.to_owned(),
        title: title.to_owned(),
        period,
        headings: vec!["Particular".to_owned(), "Detail".to_owned()],
        rows,
        notes,
        aligns: vec![ColumnAlign::Left, ColumnAlign::Left],
        styles,
    }
}

/// The self-invoice as a printable page (Rule 46).
fn self_invoice_page(d: &SelfInvoice) -> ReportPage {
    let mut rows: Vec<Vec<String>> = vec![
        vec!["Serial number".to_owned(), d.serial.clone()],
        vec!["Date of issue".to_owned(), dmy(d.issued_on)],
    ];
    party_rows(&mut rows, "Supplier", &d.supplier, "not registered");
    party_rows(&mut rows, "Recipient", &d.recipient, "");
    for (n, l) in d.lines.iter().enumerate() {
        let no = n.saturating_add(1);
        rows.push(vec![
            format!("Item {no}: description"),
            l.description.clone(),
        ]);
        if let Some(h) = &l.hsn_sac {
            rows.push(vec![format!("Item {no}: HSN/SAC"), h.clone()]);
        }
        if let Some(q) = &l.quantity {
            rows.push(vec![format!("Item {no}: quantity and unit"), q.clone()]);
        }
        rows.push(vec![
            format!("Item {no}: taxable value"),
            format_inr(l.taxable),
        ]);
        rows.push(vec![
            format!("Item {no}: rate of tax"),
            rate_text(l.rate_percent, d.heads),
        ]);
    }
    rows.push(vec![
        "Total value of supply".to_owned(),
        format_inr(d.taxable_total),
    ]);
    rows.push(vec![
        "Taxable value".to_owned(),
        format_inr(d.taxable_total),
    ]);
    tax_rows(&mut rows, d.heads, &d.tax);
    rows.push(vec![
        "Place of supply".to_owned(),
        format!(
            "{} ({:02})",
            d.place_of_supply.name(),
            d.place_of_supply.get()
        ),
    ]);
    rows.push(vec![
        "Tax payable on reverse charge".to_owned(),
        if d.reverse_charge { "Yes" } else { "No" }.to_owned(),
    ]);
    rows.push(vec![
        "Signature of the recipient or authorised representative".to_owned(),
        "______________________".to_owned(),
    ]);
    let mut notes = vec![
        "Issued by the recipient under section 31(3)(f) of the CGST Act, 2017, with the particulars of Rule 46 of the CGST Rules, 2017.".to_owned(),
    ];
    notes.push(match &d.due_by {
        Outcome::Value(day) => format!("Last day to issue this invoice (Rule 47A): {}.", dmy(*day)),
        Outcome::Unsupported(u) => {
            format!("Last day to issue this invoice: not known ({}).", u.reason)
        }
    });
    page(
        &d.recipient.name,
        SELF_INVOICE_TITLE,
        format!("Dated {}", dmy(d.issued_on)),
        rows,
        notes,
    )
}

/// The payment voucher as a printable page (Rule 52).
fn payment_voucher_page(d: &PaymentVoucherDoc) -> ReportPage {
    let mut rows: Vec<Vec<String>> = vec![
        vec!["Serial number".to_owned(), d.serial.clone()],
        vec!["Date of issue".to_owned(), dmy(d.issued_on)],
    ];
    party_rows(&mut rows, "Supplier", &d.supplier, "not registered");
    party_rows(&mut rows, "Recipient", &d.recipient, "");
    for (n, desc) in d.descriptions.iter().enumerate() {
        rows.push(vec![
            format!("Item {}: description", n.saturating_add(1)),
            desc.clone(),
        ]);
    }
    rows.push(vec!["Amount paid".to_owned(), format_inr(d.amount_paid)]);
    for (n, r) in d.rates_percent.iter().enumerate() {
        rows.push(vec![
            format!("Item {}: rate of tax", n.saturating_add(1)),
            rate_text(*r, d.heads),
        ]);
    }
    tax_rows(&mut rows, d.heads, &d.tax);
    rows.push(vec![
        "Place of supply".to_owned(),
        format!(
            "{} ({:02})",
            d.place_of_supply.name(),
            d.place_of_supply.get()
        ),
    ]);
    rows.push(vec![
        "Signature of the recipient or authorised representative".to_owned(),
        "______________________".to_owned(),
    ]);
    let notes = vec![
        "Issued by the recipient under section 31(3)(g) of the CGST Act, 2017, with the particulars of Rule 52 of the CGST Rules, 2017.".to_owned(),
    ];
    page(
        &d.recipient.name,
        PAYMENT_VOUCHER_TITLE,
        format!("Dated {}", dmy(d.issued_on)),
        rows,
        notes,
    )
}

/// The tax payable on a saved purchase marked reverse charge, from the existing working.
pub(crate) fn payable_for(books: &Books, v: &Voucher) -> Result<Outcome<RcmPayable>, ApiError> {
    const WHAT: &str = "a document for a reverse-charge purchase";
    if !v.reverse_charge {
        return Ok(Outcome::unsupported(
            WHAT,
            "the purchase is not marked reverse charge",
        ));
    }
    let is_purchase = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::Purchase);
    if !is_purchase {
        return Ok(Outcome::unsupported(
            WHAT,
            "only a purchase voucher has one",
        ));
    }
    match v.status {
        // A post-dated purchase is checked against the document's date by the builder.
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
        VoucherStatus::Optional => {
            return Ok(Outcome::unsupported(
                WHAT,
                "the purchase is an optional voucher, which is not in the books",
            ));
        }
        VoucherStatus::Cancelled => {
            return Ok(Outcome::unsupported(WHAT, "the purchase is cancelled"));
        }
    }
    let pack = crate::gst::bundled_pack()?;
    let tos = v.rare.supply_date.unwrap_or(v.date);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    match reverse_charge_for_company(v, &books.masters, &rules, &books.company)? {
        Outcome::Value(RcmLiability::Payable(p)) => Ok(Outcome::Value(p)),
        Outcome::Value(RcmLiability::NotApplicable(reason)) => Ok(Outcome::unsupported(
            WHAT,
            format!("the rule pack says reverse charge does not apply ({reason:?})"),
        )),
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
    }
}

/// Why `pay` cannot be tied to `purchase`'s own bill for the whole `paid`, or `None` when it can.
///
/// The purchase must open exactly one New bill on its party's lines; every debit line to the
/// supplier on the payment must carry allocations that are all Against that bill, and they must
/// add up to `paid`. A party that is not bill-wise, an on-account or advance payment, or a payment
/// split over other bills has no such link.
fn bill_link_refusal(
    purchase: &Voucher,
    pay: &Voucher,
    supplier: ledgerly_core::LedgerId,
    paid: Paise,
) -> Option<String> {
    let mut new_bills = purchase
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier)
        .flat_map(|l| l.bills.iter())
        .filter(|b| b.kind == BillRefKind::New);
    let (Some(bill), None) = (new_bills.next(), new_bills.next()) else {
        return Some(
            "the purchase does not open exactly one bill for its party (the party is not bill-wise, or the purchase is split), so a payment cannot be tied to it"
                .to_owned(),
        );
    };
    let mut against = Paise::ZERO;
    for line in pay
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier && l.amount.side == DrCr::Dr)
    {
        if line.bills.is_empty() {
            return Some(
                "the payment carries no bill allocation for the supplier (the party is not bill-wise)"
                    .to_owned(),
            );
        }
        for b in &line.bills {
            match b.kind {
                BillRefKind::Against if b.name == bill.name => {
                    against = match against.checked_add(b.amount.amount) {
                        Ok(sum) => sum,
                        Err(e) => return Some(e.to_string()),
                    };
                }
                BillRefKind::Against => {
                    return Some(format!(
                        "the payment also settles another bill ('{}'), so it is split",
                        b.name
                    ));
                }
                BillRefKind::New => {
                    return Some(
                        "the payment opens a new bill instead of settling the purchase's"
                            .to_owned(),
                    );
                }
                BillRefKind::Advance => {
                    return Some(
                        "the payment is an advance, not a payment of the purchase's bill"
                            .to_owned(),
                    );
                }
                BillRefKind::OnAccount => {
                    return Some(
                        "the payment is on account, not against the purchase's bill".to_owned(),
                    );
                }
            }
        }
    }
    if against == paid {
        None
    } else {
        Some(
            "the payment's allocations against the purchase's bill are not the whole amount paid"
                .to_owned(),
        )
    }
}

/// Why `pay` is not a payment voucher in the books, or `None` when it is. A post-dated payment is
/// refused: the books cannot say whether it has been made.
fn payment_refusal(books: &Books, pay: &Voucher) -> Option<&'static str> {
    let is_payment = books
        .masters
        .voucher_types
        .get(&pay.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::Payment);
    if !is_payment {
        return Some("the payment is not a payment voucher");
    }
    match pay.status {
        VoucherStatus::Regular => None,
        VoucherStatus::Optional => {
            Some("the payment is an optional voucher, which is not in the books")
        }
        VoucherStatus::Cancelled => Some("the payment is cancelled"),
        VoucherStatus::PostDated => {
            Some("the payment is post-dated; the books cannot say whether it has been made")
        }
    }
}

pub(crate) fn render(
    page: &ReportPage,
    setup: &PrintSetup,
    what: &str,
) -> Result<Outcome<PrintedDocument>, ApiError> {
    match render_report_pages_with(page, setup) {
        Ok(doc) => Ok(Outcome::Value(doc)),
        Err(PrintError::Unsupported { reason }) => {
            Ok(Outcome::unsupported(what.to_owned(), reason))
        }
        Err(other) => Err(ApiError::Print(other)),
    }
}

impl Api {
    /// The recipient's invoice (s.31(3)(f), Rule 46) for saved reverse-charge purchase `purchase`,
    /// numbered `serial` and issued on `issued_on`, with its pages. `receipt` is the day the supply
    /// was received: it has no default, because the books do not hold it and the Rule 47A last day
    /// (thirty days on) is counted from it.
    ///
    /// `Unsupported` when the purchase is not a reverse-charge purchase the working handles, the
    /// supplier is registered, the serial number is not allowed, or a particular is missing from
    /// the books (each named). No number is made up.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Gst`], [`ApiError::Print`], [`ApiError::Stale`]
    /// and the sign-in error.
    pub fn rcm_self_invoice(
        &self,
        purchase: VoucherId,
        serial: &str,
        issued_on: Date,
        receipt: Date,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        match self.rcm_self_invoice_page(purchase, serial, issued_on, receipt)? {
            Outcome::Value(page) => render(&page, setup, "print the recipient's invoice"),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The recipient's invoice of [`Api::rcm_self_invoice`] as the page that is printed.
    pub(crate) fn rcm_self_invoice_page(
        &self,
        purchase: VoucherId,
        serial: &str,
        issued_on: Date,
        receipt: Date,
    ) -> Result<Outcome<ReportPage>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&purchase)
            .ok_or(ApiError::UnknownVoucher { id: purchase.0 })?;
        let payable = match payable_for(books, v)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let input = DocumentInputs {
            voucher: v,
            masters: &books.masters,
            company: &books.company,
            payable: &payable,
            serial,
            issued_on,
            receipt,
        };
        Ok(match self_invoice(&input) {
            Outcome::Value(d) => Outcome::Value(self_invoice_page(&d)),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }

    /// The payment voucher (s.31(3)(g), Rule 52) for the payment `payment` (a saved payment
    /// voucher debiting the supplier) of reverse-charge purchase `purchase`, numbered `serial`;
    /// it is dated as the payment is.
    ///
    /// `Unsupported` as [`Api::rcm_self_invoice`], and when the payment is not a payment voucher,
    /// pays another party, or is not the whole value of the purchase (the tax on a part payment is
    /// not worked out).
    ///
    /// # Errors
    /// As [`Api::rcm_self_invoice`], with [`ApiError::Gst`] for an amount that overflows.
    pub fn rcm_payment_voucher(
        &self,
        purchase: VoucherId,
        payment: VoucherId,
        serial: &str,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        match self.rcm_payment_voucher_page(purchase, payment, serial)? {
            Outcome::Value(page) => render(&page, setup, "print the payment voucher"),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The payment voucher of [`Api::rcm_payment_voucher`] as the page that is printed.
    pub(crate) fn rcm_payment_voucher_page(
        &self,
        purchase: VoucherId,
        payment: VoucherId,
        serial: &str,
    ) -> Result<Outcome<ReportPage>, ApiError> {
        const WHAT: &str = "print the payment voucher";
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let v = books
            .vouchers
            .get(&purchase)
            .ok_or(ApiError::UnknownVoucher { id: purchase.0 })?;
        let pay = books
            .vouchers
            .get(&payment)
            .ok_or(ApiError::UnknownVoucher { id: payment.0 })?;
        if let Some(reason) = payment_refusal(books, pay) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        let Some(supplier) = v.party else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the purchase has no party ledger",
            ));
        };
        let mut paid = Paise::ZERO;
        for l in pay
            .ledger_lines
            .iter()
            .filter(|l| l.ledger == supplier && l.amount.side == DrCr::Dr)
        {
            paid = paid.checked_add(l.amount.amount).map_err(GstError::from)?;
        }
        if paid == Paise::ZERO {
            return Ok(Outcome::unsupported(
                WHAT,
                "the payment voucher does not pay the purchase's party",
            ));
        }
        if let Some(reason) = bill_link_refusal(v, pay, supplier, paid) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        let payable = match payable_for(books, v)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let input = DocumentInputs {
            voucher: v,
            masters: &books.masters,
            company: &books.company,
            payable: &payable,
            serial,
            issued_on: pay.date,
            receipt: v.date,
        };
        Ok(match payment_voucher(&input, paid) {
            Outcome::Value(d) => Outcome::Value(payment_voucher_page(&d)),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}
