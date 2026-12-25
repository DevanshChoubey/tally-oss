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
//! A payment voucher is made for the allocations of a payment Against the purchase's own bill.
//! Round s89: the amount may be part of the purchase (the tax on it is the working's share, see
//! `ledgerly_gst::rcm_documents::payment_voucher_after`), and one payment may settle the bills of
//! several purchases, each with its own voucher. An advance, an on-account payment and a payment
//! of another bill are refused, naming the payment.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, DrCr, Outcome, Paise, VoucherId};
use ledgerly_gst::GstError;
use ledgerly_gst::compute::{TaxHeads, TaxTotals};
use ledgerly_gst::rcm::{RcmLiability, RcmPayable, reverse_charge_for_company};
use ledgerly_gst::rcm_documents::{
    DocumentInputs, DocumentParty, PaymentVoucherDoc, SelfInvoice, payment_voucher_after,
    self_invoice,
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
    if d.paid_before != Paise::ZERO || d.amount_paid != d.purchase_value {
        rows.push(vec![
            "Value of the supply paid for".to_owned(),
            format_inr(d.purchase_value),
        ]);
        rows.push(vec![
            "Paid before this payment".to_owned(),
            format_inr(d.paid_before),
        ]);
    }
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

/// How a voucher is named in a refusal: its number, else its id.
pub(crate) fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("no. {}", v.id.0), str::to_owned)
}

/// The name of the one bill `purchase` opens on its party's lines, or `None` when it opens none or
/// several (a party that is not bill-wise, or a purchase split over bills).
pub(crate) fn opened_bill(purchase: &Voucher, supplier: ledgerly_core::LedgerId) -> Option<String> {
    let mut new_bills = purchase
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier)
        .flat_map(|l| l.bills.iter())
        .filter(|b| b.kind == BillRefKind::New);
    match (new_bills.next(), new_bills.next()) {
        (Some(bill), None) => Some(bill.name.clone()),
        (None, _) | (Some(_), Some(_)) => None,
    }
}

/// What `pay` settles of the bill called `bill`: the allocations Against it on the supplier's debit
/// lines. A payment may settle several purchases' bills at once; each has its own share.
pub(crate) fn against_bill(
    pay: &Voucher,
    supplier: ledgerly_core::LedgerId,
    bill: &str,
) -> Result<Paise, GstError> {
    let mut against = Paise::ZERO;
    for line in pay
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier && l.amount.side == DrCr::Dr)
    {
        for b in &line.bills {
            if b.kind == BillRefKind::Against && b.name == bill {
                against = against.checked_add(b.amount.amount)?;
            }
        }
    }
    Ok(against)
}

/// What `pay` paid toward `purchase`'s own bill, or why it cannot be tied to it.
///
/// The purchase must open exactly one New bill on its party's lines, and the payment must carry
/// allocations Against that bill. Allocations to other bills are other purchases' (each has a
/// voucher of its own). A party that is not bill-wise, an on-account payment or an advance has no
/// such link: a payment before the invoice has no rate or purchase to be tied to, so it is refused,
/// naming the payment voucher.
fn bill_share(
    purchase: &Voucher,
    pay: &Voucher,
    supplier: ledgerly_core::LedgerId,
) -> Result<Paise, String> {
    let Some(bill) = opened_bill(purchase, supplier) else {
        return Err(format!(
            "purchase {} does not open exactly one bill for its party (the party is not bill-wise, or the purchase is split), so a payment cannot be tied to it",
            label(purchase)
        ));
    };
    let against = against_bill(pay, supplier, &bill).map_err(|e| e.to_string())?;
    if against > Paise::ZERO {
        return Ok(against);
    }
    let mut kinds = pay
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier && l.amount.side == DrCr::Dr)
        .flat_map(|l| l.bills.iter());
    let first = kinds.next().ok_or_else(|| {
        format!(
            "payment {} carries no bill allocation for the supplier (the party is not bill-wise)",
            label(pay)
        )
    })?;
    let all: Vec<&ledgerly_model::BillAllocation> = std::iter::once(first).chain(kinds).collect();
    let has = |kind: BillRefKind| all.iter().any(|b| b.kind == kind);
    Err(if has(BillRefKind::Advance) {
        format!(
            "payment {} is an advance: the rate and the purchase it belongs to are not known when it is made, so it has no payment voucher here",
            label(pay)
        )
    } else if has(BillRefKind::OnAccount) {
        format!(
            "payment {} is on account, not against the purchase's bill",
            label(pay)
        )
    } else if all.iter().any(|b| b.kind == BillRefKind::Against) {
        format!(
            "payment {} settles another bill, not the purchase's",
            label(pay)
        )
    } else {
        format!(
            "payment {} opens a new bill instead of settling the purchase's",
            label(pay)
        )
    })
}

/// The payments whose party line settles the bill the purchase opened, oldest first.
pub(crate) fn payments_of_bill<'a>(books: &'a Books, purchase: &Voucher) -> Vec<&'a Voucher> {
    let Some(supplier) = purchase.party else {
        return Vec::new();
    };
    let Some(bill) = opened_bill(purchase, supplier) else {
        return Vec::new();
    };
    let mut found: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|v| {
            books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Payment)
                && v.ledger_lines
                    .iter()
                    .filter(|l| l.ledger == supplier)
                    .flat_map(|l| l.bills.iter())
                    .any(|b| b.kind == BillRefKind::Against && b.name == bill)
        })
        .collect();
    found.sort_by_key(|v| (v.date, v.id));
    found
}

/// What the payments before `pay` (by date, then id) that are in the books paid toward the bill.
fn paid_before(books: &Books, purchase: &Voucher, pay: &Voucher) -> Result<Paise, GstError> {
    let Some(supplier) = purchase.party else {
        return Ok(Paise::ZERO);
    };
    let Some(bill) = opened_bill(purchase, supplier) else {
        return Ok(Paise::ZERO);
    };
    let mut sum = Paise::ZERO;
    for earlier in payments_of_bill(books, purchase)
        .into_iter()
        .filter(|e| e.status == VoucherStatus::Regular && (e.date, e.id) < (pay.date, pay.id))
    {
        sum = sum.checked_add(against_bill(earlier, supplier, &bill)?)?;
    }
    Ok(sum)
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

/// Why `pay` cannot settle `purchase` for its registration: it records another GSTIN of the
/// company. A payment to a supplier need record none.
fn of_another_gstin(books: &Books, purchase: &Voucher, pay: &Voucher) -> Option<String> {
    let paid_by = pay.rare.gst_registration.as_ref()?;
    let same = crate::registration::same_registration(&books.company, purchase, pay);
    (!same).then(|| {
        format!(
            "payment {} is of GSTIN {paid_by}, and the purchase is not",
            label(pay)
        )
    })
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
        self.guard_voucher_print(purchase)?;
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
    /// pays another party, does not settle the purchase's bill, or with the payments before it adds
    /// up to more than the purchase. A payment of part of the purchase gets a voucher for that
    /// part; the payments' tax adds up to the purchase's.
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
        self.guard_voucher_print(payment)?;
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
        let pays_supplier = pay
            .ledger_lines
            .iter()
            .any(|l| l.ledger == supplier && l.amount.side == DrCr::Dr);
        if !pays_supplier {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("payment {} does not pay the purchase's party", label(pay)),
            ));
        }
        if let Some(reason) = of_another_gstin(books, v, pay) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        let paid = match bill_share(v, pay, supplier) {
            Ok(paid) => paid,
            Err(reason) => return Ok(Outcome::unsupported(WHAT, reason)),
        };
        let before = paid_before(books, v, pay)?;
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
        Ok(match payment_voucher_after(&input, paid, before) {
            Outcome::Value(d) => Outcome::Value(payment_voucher_page(&d)),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}
