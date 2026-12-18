//! The recipient's invoice and the payment voucher for a reverse-charge purchase, printed (round
//! s68; CGST Act s.31(3)(f) and (g), Rules 46 and 52).
//!
//! The particulars come from `ledgerly_gst::rcm_documents` and the tax from the reverse-charge
//! working of the saved purchase; nothing is computed here. The pages are laid out by
//! `ledgerly-print` as a two-column table of particulars, the way the integrity certificate is.
//!
//! The serial number is an input (the books have no numbering for these documents); it is checked
//! against the characters and length the rules allow. The date the supply was received is taken as
//! the purchase voucher's date, which is what the Rule 47A last day counts from.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, DrCr, Outcome, Paise, VoucherId};
use ledgerly_gst::GstError;
use ledgerly_gst::compute::{TaxHeads, TaxTotals};
use ledgerly_gst::rcm::{RcmLiability, RcmPayable, reverse_charge_for_company};
use ledgerly_gst::rcm_documents::{
    DocumentInputs, DocumentParty, PaymentVoucherDoc, SelfInvoice, payment_voucher, self_invoice,
};
use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherStatus};
use ledgerly_print::pdf::{
    ColumnAlign, PrintedDocument, ReportPage, RowStyle, render_report_pages_with,
};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;

use crate::error::ApiError;
use crate::facade::Api;

/// Title of the recipient's invoice.
pub const SELF_INVOICE_TITLE: &str = "Invoice for supply received under reverse charge";
/// Title of the payment voucher.
pub const PAYMENT_VOUCHER_TITLE: &str = "Payment voucher for supply under reverse charge";

fn dmy(d: Date) -> String {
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
    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.push(vec!["Serial number".to_owned(), d.serial.clone()]);
    rows.push(vec!["Date of issue".to_owned(), dmy(d.issued_on)]);
    party_rows(&mut rows, "Supplier", &d.supplier, "not registered");
    party_rows(&mut rows, "Recipient", &d.recipient, "");
    for (n, l) in d.lines.iter().enumerate() {
        let no = n.saturating_add(1);
        rows.push(vec![
            format!("Item {no}: description"),
            l.description.clone(),
        ]);
        rows.push(vec![format!("Item {no}: HSN/SAC"), l.hsn_sac.clone()]);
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
    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.push(vec!["Serial number".to_owned(), d.serial.clone()]);
    rows.push(vec!["Date of issue".to_owned(), dmy(d.issued_on)]);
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
fn payable_for(books: &Books, v: &Voucher) -> Result<Outcome<RcmPayable>, ApiError> {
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
    if !is_purchase || v.status == VoucherStatus::Cancelled {
        return Ok(Outcome::unsupported(
            WHAT,
            "only a purchase voucher that is not cancelled has one",
        ));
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

fn render(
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
    /// numbered `serial` and issued on `issued_on`, with its pages.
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
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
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
            receipt: v.date,
        };
        match self_invoice(&input) {
            Outcome::Value(d) => render(
                &self_invoice_page(&d),
                setup,
                "print the recipient's invoice",
            ),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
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
        let is_payment = books
            .masters
            .voucher_types
            .get(&pay.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::Payment);
        if !is_payment || pay.status == VoucherStatus::Cancelled {
            return Ok(Outcome::unsupported(
                WHAT,
                "the payment is not a payment voucher that is in force",
            ));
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
        match payment_voucher(&input, paid) {
            Outcome::Value(d) => render(&payment_voucher_page(&d), setup, WHAT),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }
}
