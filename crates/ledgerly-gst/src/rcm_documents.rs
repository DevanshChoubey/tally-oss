//! The documents a recipient issues for a supply under reverse charge, and when (round s23).
//!
//! # The law
//!
//! Read on CBIC's tax information portal (taxinformation.cbic.gov.in) on 2026-11-27:
//!
//! * CGST Act s.31(3)(f): a registered person liable to pay tax under s.9(3) or s.9(4) "shall,
//!   within the period as may be prescribed, issue an invoice in respect of goods or services or
//!   both received by him from the supplier who is not registered on the date of receipt". The
//!   Explanation counts a supplier "registered solely for the purpose of deduction of tax under
//!   section 51" as not registered. Both the period and the Explanation were inserted by s.122 of
//!   the Finance (No. 2) Act, 2024.
//! * CGST Act s.31(3)(g): the same person "shall issue a payment voucher at the time of making
//!   payment to the supplier", whatever the supplier's registration. Its particulars are those of
//!   Rule 52.
//! * Rule 47A of the CGST Rules, inserted w.e.f. 01.11.2024 by Notification 20/2024-CT: the
//!   s.31(3)(f) invoice is issued "within a period of thirty days from the date of receipt of the
//!   said supply".
//!
//! # What is decided
//!
//! Which of the two documents a reverse-charge purchase needs, and the last day for the
//! recipient's invoice: the date of receipt plus thirty days. A receipt before 1 November 2024 is
//! `Unsupported`: no period had been prescribed in the text read, and whether Rule 47A reaches an
//! earlier receipt is not settled by it.
//!
//! # The particulars (round s68)
//!
//! [`self_invoice`] and [`payment_voucher`] gather the particulars of Rule 46 and Rule 52 from the
//! saved voucher, the supplier's ledger and the company, and take the tax from the
//! [`RcmPayable`] the reverse-charge working returned: no tax is computed again here. Rule text
//! read 2026-12-18 in the CGST Rules, 2017, Part A, on cbic-gst.gov.in (the 24.09.2021 compilation;
//! Rule 47A is later than it and is as read in round s23).
//!
//! * Rule 46 (a) supplier's name, address, GSTIN; (b) consecutive serial number of at most sixteen
//!   characters; (c) date of issue; (d) recipient's name, address, GSTIN; (g) HSN/SAC; (h)
//!   description; (i) quantity and unit; (j) total value; (k) taxable value; (l) rate of tax; (m)
//!   amount of tax; (n) place of supply with the State's name (inter-State); (p) whether the tax is
//!   payable on reverse charge; (q) signature. Clauses (e), (f), (r) concern an unregistered
//!   recipient and the e-invoice QR code, and do not arise for a registered recipient's own
//!   invoice. Clause (o), a delivery address that differs from the place of supply, is not held in
//!   the books and is not printed.
//! * Rule 52 (a) supplier's name, address, GSTIN if registered; (b) serial number as above; (c) date
//!   of issue; (d) recipient's name, address, GSTIN; (e) description; (f) amount paid; (g) rate of
//!   tax; (h) amount of tax payable; (i) place of supply with the State's name and code; (j)
//!   signature.
//!
//! A particular the books do not hold makes the document `Unsupported`, naming every one that is
//! missing. Per-line tax is unrounded in the working, so the tax is given as the working's per-head
//! totals, never as a per-line figure.
//!
//! # Numbering
//!
//! The books have no numbering for these documents (no voucher type carries a series for them).
//! The serial number is therefore an input, checked by [`validate_serial`] against the
//! characters and length the rules allow; uniqueness within a financial year cannot be checked and
//! is the caller's duty. Nothing here invents a number.

use ledgerly_core::{Date, Decimal, Outcome, Paise, StateCode};
use ledgerly_model::{
    Address, Company, Masters, PartyDetails, RegistrationType, Voucher, VoucherStatus,
};
use thiserror::Error;
use time::Duration;
use time::macros::date;

use crate::compute::{LineSource, TaxHeads, TaxTotals};
use crate::rcm::{RcmLine, RcmPayable};

/// The day Rule 47A comes into force (Notification 20/2024-CT).
const RULE_47A_FROM: Date = date!(2024 - 11 - 01);

/// Days within which the recipient's invoice is issued (Rule 47A).
const RULE_47A_DAYS: i64 = 30;

/// The supplier's registration on the date of receipt, as s.31(3)(f) reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupplierStatus {
    /// Registered (other than only for tax deduction): the supplier issues the invoice.
    Registered,
    /// Registered solely to deduct tax under s.51: "not registered" by the Explanation.
    TaxDeductorOnly,
    /// Not registered.
    Unregistered,
}

/// What the recipient issues for one reverse-charge purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmDocuments {
    /// `Some` when the recipient issues the invoice (s.31(3)(f)): the last day for it, or
    /// `Unsupported` when no time limit is known. `None` when the supplier invoices.
    pub self_invoice_due: Option<Outcome<Date>>,
    /// A payment voucher is issued when the supplier is paid (s.31(3)(g)). Always `true` under
    /// reverse charge; kept as a field so the caller does not assume it.
    pub payment_voucher: bool,
}

/// The last day to issue the recipient's invoice for a supply received on `receipt` (Rule 47A).
pub fn self_invoice_due(receipt: Date) -> Outcome<Date> {
    if receipt < RULE_47A_FROM {
        return Outcome::unsupported(
            format!("the time limit for the recipient's invoice for a receipt on {receipt}"),
            "Rule 47A applies from 1 November 2024; no time limit was read for earlier receipts",
        );
    }
    match receipt.checked_add(Duration::days(RULE_47A_DAYS)) {
        Some(due) => Outcome::Value(due),
        None => Outcome::unsupported(
            format!("the time limit for the recipient's invoice for a receipt on {receipt}"),
            "the date thirty days later is outside the supported calendar",
        ),
    }
}

/// The documents due for a reverse-charge purchase from a supplier of `status`, received on
/// `receipt`.
pub fn rcm_documents(status: SupplierStatus, receipt: Date) -> RcmDocuments {
    let self_invoice_due = match status {
        SupplierStatus::Registered => None,
        SupplierStatus::TaxDeductorOnly | SupplierStatus::Unregistered => {
            Some(self_invoice_due(receipt))
        }
    };
    RcmDocuments {
        self_invoice_due,
        payment_voucher: true,
    }
}

/// The most characters a serial number of these documents may have (Rule 46(b), Rule 52(b)).
pub const SERIAL_MAX_CHARS: usize = 16;

/// Why a serial number is not one the rules allow.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SerialError {
    /// Nothing was entered.
    #[error("the serial number is empty")]
    Empty,
    /// More than sixteen characters.
    #[error("the serial number has {chars} characters; the rules allow at most 16")]
    TooLong {
        /// How many characters it has.
        chars: usize,
    },
    /// A character other than a letter, a digit, a hyphen or a slash.
    #[error(
        "the serial number has the character '{character}'; only letters, digits, '-' and '/' are allowed"
    )]
    BadCharacter {
        /// The first character not allowed.
        character: char,
    },
}

/// Checks a serial number against Rule 46(b) and Rule 52(b): at most sixteen characters, of letters,
/// digits, hyphen and slash. That it is consecutive and unique for the financial year cannot be
/// checked from one number.
///
/// # Errors
/// A [`SerialError`] naming what is wrong.
pub fn validate_serial(serial: &str) -> Result<(), SerialError> {
    if serial.is_empty() {
        return Err(SerialError::Empty);
    }
    let chars = serial.chars().count();
    if chars > SERIAL_MAX_CHARS {
        return Err(SerialError::TooLong { chars });
    }
    for c in serial.chars() {
        if !(c.is_ascii_alphanumeric() || c == '-' || c == '/') {
            return Err(SerialError::BadCharacter { character: c });
        }
    }
    Ok(())
}

/// A party named on a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentParty {
    /// Name.
    pub name: String,
    /// Address on one line.
    pub address: String,
    /// GSTIN; `None` for a supplier who is not registered.
    pub gstin: Option<String>,
}

/// One supply line on a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLine {
    /// Description of the goods or services.
    pub description: String,
    /// HSN or SAC. Always `Some` on a [`SelfInvoice`] (Rule 46(g)); Rule 52 asks for none, so a
    /// payment voucher's lines may have `None`.
    pub hsn_sac: Option<String>,
    /// Quantity with its unit, for goods; `None` for a service line.
    pub quantity: Option<String>,
    /// Taxable value.
    pub taxable: Paise,
    /// Total rate of tax in percent (the IGST rate; central and state tax are half each).
    pub rate_percent: Decimal,
}

/// The recipient's invoice for a supply from a supplier who is not registered (s.31(3)(f), Rule 46).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfInvoice {
    /// Rule 46(a): the supplier.
    pub supplier: DocumentParty,
    /// Rule 46(b): serial number.
    pub serial: String,
    /// Rule 46(c): date of issue.
    pub issued_on: Date,
    /// Rule 46(d): the recipient, the company.
    pub recipient: DocumentParty,
    /// Rule 46(g) to (i), (k), (l): the lines.
    pub lines: Vec<DocumentLine>,
    /// Rule 46(j) and (k): the taxable value of all lines (the supplier charged no tax).
    pub taxable_total: Paise,
    /// Which tax heads apply.
    pub heads: TaxHeads,
    /// Rule 46(m): the tax payable by the recipient, per head, from the reverse-charge working.
    pub tax: TaxTotals,
    /// Rule 46(n): the place of supply.
    pub place_of_supply: StateCode,
    /// Rule 46(p): always `true`.
    pub reverse_charge: bool,
    /// Rule 47A: the last day for this invoice, or `Unsupported` when no limit is known.
    pub due_by: Outcome<Date>,
}

/// The payment voucher for a payment to the supplier (s.31(3)(g), Rule 52).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentVoucherDoc {
    /// Rule 52(a): the supplier; the GSTIN only if registered.
    pub supplier: DocumentParty,
    /// Rule 52(b): serial number.
    pub serial: String,
    /// Rule 52(c): date of issue, the date of payment.
    pub issued_on: Date,
    /// Rule 52(d): the recipient, the company.
    pub recipient: DocumentParty,
    /// Rule 52(e): description of the goods or services, one per line.
    pub descriptions: Vec<String>,
    /// Rule 52(f): amount paid.
    pub amount_paid: Paise,
    /// Rule 52(g): total rate of tax in percent per line, in line order.
    pub rates_percent: Vec<Decimal>,
    /// Which tax heads apply.
    pub heads: TaxHeads,
    /// Rule 52(h): the tax payable, per head, from the reverse-charge working.
    pub tax: TaxTotals,
    /// Rule 52(i): the place of supply.
    pub place_of_supply: StateCode,
}

/// What both documents are built from.
#[derive(Debug, Clone, Copy)]
pub struct DocumentInputs<'a> {
    /// The saved purchase voucher.
    pub voucher: &'a Voucher,
    /// The masters.
    pub masters: &'a Masters,
    /// The company.
    pub company: &'a Company,
    /// The reverse-charge working of `voucher` (`reverse_charge_for_company`), the only source of
    /// tax.
    pub payable: &'a RcmPayable,
    /// The serial number, checked by [`validate_serial`] and never made up here.
    pub serial: &'a str,
    /// The date of issue.
    pub issued_on: Date,
    /// The date the supply was received (Rule 47A counts thirty days from it).
    pub receipt: Date,
}

fn address_text(a: &Address) -> Option<String> {
    let mut parts: Vec<String> = a
        .lines
        .iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    if let Some(pin) = a
        .pincode
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        parts.push(pin.to_owned());
    }
    Some(parts.join(", "))
}

fn missing_outcome<T>(document: &str, missing: &[String]) -> Outcome<T> {
    Outcome::unsupported(
        document.to_owned(),
        format!(
            "the books do not hold: {}; add it and print again",
            missing.join("; ")
        ),
    )
}

struct Gathered {
    supplier: DocumentParty,
    recipient: DocumentParty,
    registration: RegistrationType,
    lines: Vec<DocumentLine>,
    place: StateCode,
}

/// The supplier's particulars as far as the books hold them.
struct SupplierPart {
    name: String,
    address: Option<String>,
    gstin: Option<String>,
    registration: Option<RegistrationType>,
}

/// The recipient's (the company's) particulars as far as the books hold them.
struct RecipientPart {
    name: String,
    address: Option<String>,
    gstin: Option<String>,
}

/// Reads the supplier from the voucher's party ledger, adding what is missing to `missing`.
fn gather_supplier(input: &DocumentInputs<'_>, missing: &mut Vec<String>) -> SupplierPart {
    let ledger = input
        .voucher
        .party
        .and_then(|id| input.masters.ledgers.get(&id));
    let details: Option<&PartyDetails> = ledger.and_then(|l| l.party.as_ref());
    let name = ledger.map(|l| l.name.trim().to_owned()).unwrap_or_default();
    if name.is_empty() {
        missing.push("the supplier's name (the voucher has no party ledger)".to_owned());
    }
    let address = details.and_then(|d| address_text(&d.address));
    if address.is_none() {
        missing.push("the supplier's address".to_owned());
    }
    let registration = details.map(|d| d.registration);
    let gstin = details
        .and_then(|d| d.gstin.as_ref())
        .map(ToString::to_string);
    if registration == Some(RegistrationType::Regular) && gstin.is_none() {
        missing.push("the supplier's GSTIN (registered, but none is recorded)".to_owned());
    }
    if registration.is_none() {
        missing.push("the supplier's registration type".to_owned());
    }
    SupplierPart {
        name,
        address,
        gstin,
        registration,
    }
}

/// Reads the recipient from the company, adding what is missing to `missing`.
fn gather_recipient(company: &Company, missing: &mut Vec<String>) -> RecipientPart {
    let name = company
        .mailing_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| company.name.trim())
        .to_owned();
    if name.is_empty() {
        missing.push("the company's name".to_owned());
    }
    let address = address_text(&company.address);
    if address.is_none() {
        missing.push("the company's address".to_owned());
    }
    let gstin = match company.registrations.as_slice() {
        [one] => Some(one.gstin.to_string()),
        [] => {
            missing.push("the company's GSTIN".to_owned());
            None
        }
        _ => {
            missing.push(
                "which of the company's several GSTINs the document is issued under".to_owned(),
            );
            None
        }
    };
    RecipientPart {
        name,
        address,
        gstin,
    }
}

/// The description, HSN/SAC and quantity of the line a working line came from.
fn line_source_parts(
    input: &DocumentInputs<'_>,
    source: LineSource,
    item_particulars: bool,
    missing: &mut Vec<String>,
) -> (String, Option<String>, Option<String>) {
    match source {
        LineSource::Inventory { index } => {
            let inv = input.voucher.inventory_lines.get(index);
            let item = inv.and_then(|i| input.masters.stock_items.get(&i.item));
            let name = item.map(|i| i.name.clone()).unwrap_or_default();
            let hsn = item
                .and_then(|i| i.hsn.as_ref())
                .map(|h| h.as_str().to_owned());
            let quantity = inv.and_then(|i| {
                input
                    .masters
                    .units
                    .get(&i.unit)
                    .map(|u| format!("{} {}", i.qty.0.normalize(), u.symbol))
            });
            if item_particulars && quantity.is_none() {
                missing.push(format!(
                    "the quantity and unit of stock line {}",
                    index.saturating_add(1)
                ));
            }
            (name, hsn, quantity)
        }
        LineSource::Ledger { ledger } => {
            let led = input.masters.ledgers.get(&ledger);
            let name = led.map(|x| x.name.clone()).unwrap_or_default();
            let hsn = led
                .and_then(|x| x.gst.as_ref())
                .and_then(|g| g.hsn.as_ref())
                .map(|h| h.as_str().to_owned());
            (name, hsn, None)
        }
    }
}

/// One document line from one line of the working, adding what is missing to `missing`.
fn gather_line(
    input: &DocumentInputs<'_>,
    l: &RcmLine,
    item_particulars: bool,
    missing: &mut Vec<String>,
) -> DocumentLine {
    let (description, hsn_sac, quantity) =
        line_source_parts(input, l.source, item_particulars, missing);
    if description.trim().is_empty() {
        missing.push("a description of a line".to_owned());
    }
    // Rule 46(g) and (i) ask for the HSN/SAC and the quantity; Rule 52 asks for neither.
    if item_particulars && hsn_sac.is_none() {
        missing.push(format!("the HSN/SAC of '{description}'"));
    }
    DocumentLine {
        description,
        hsn_sac,
        quantity,
        taxable: l.taxable,
        rate_percent: l.rate_percent,
    }
}

/// Collects the particulars both documents share, or the list of what is missing.
fn gather(input: &DocumentInputs<'_>, item_particulars: bool) -> Result<Gathered, Vec<String>> {
    let mut missing: Vec<String> = Vec::new();
    let supplier = gather_supplier(input, &mut missing);
    let recipient = gather_recipient(input.company, &mut missing);
    let place = input.voucher.place_of_supply;
    if place.is_none() {
        missing.push("the place of supply".to_owned());
    }
    let lines: Vec<DocumentLine> = input
        .payable
        .lines
        .iter()
        .map(|l| gather_line(input, l, item_particulars, &mut missing))
        .collect();
    if lines.is_empty() && missing.is_empty() {
        missing.push("any taxable line".to_owned());
    }
    match (
        missing.is_empty(),
        supplier.address,
        recipient.address,
        supplier.registration,
        place,
    ) {
        (true, Some(sa), Some(ra), Some(registration), Some(place)) => Ok(Gathered {
            supplier: DocumentParty {
                name: supplier.name,
                address: sa,
                gstin: supplier.gstin,
            },
            recipient: DocumentParty {
                name: recipient.name,
                address: ra,
                gstin: recipient.gstin,
            },
            registration,
            lines,
            place,
        }),
        _ => Err(missing),
    }
}

/// Why `voucher` is not in the books on `on`, or `None` when it is. An optional voucher is kept out
/// of the books and a cancelled one has no amounts. A post-dated voucher enters the books on its
/// own date, as the return workings treat it, so it counts once `on` has reached that date.
fn out_of_books(voucher: &Voucher, on: Date) -> Option<&'static str> {
    match voucher.status {
        VoucherStatus::Regular => None,
        VoucherStatus::Optional => {
            Some("the purchase is an optional voucher, which is not in the books")
        }
        VoucherStatus::Cancelled => Some("the purchase is cancelled"),
        VoucherStatus::PostDated => {
            if voucher.date <= on {
                None
            } else {
                Some(
                    "the purchase is post-dated and enters the books after the date of the document",
                )
            }
        }
    }
}

/// The recipient's invoice (s.31(3)(f), Rule 46) for a reverse-charge purchase.
///
/// `Unsupported` when the supplier is registered (the supplier invoices), when the supplier's kind
/// is one the reverse-charge working does not handle, when the serial number is not allowed, when
/// `issued_on` is before the receipt, or when a particular is missing from the books (each one
/// named).
pub fn self_invoice(input: &DocumentInputs<'_>) -> Outcome<SelfInvoice> {
    const WHAT: &str = "the recipient's invoice for a reverse-charge purchase (Rule 46)";
    if let Err(e) = validate_serial(input.serial) {
        return Outcome::unsupported(WHAT, e.to_string());
    }
    if let Some(reason) = out_of_books(input.voucher, input.issued_on) {
        return Outcome::unsupported(WHAT, reason);
    }
    if input.issued_on < input.receipt {
        return Outcome::unsupported(
            WHAT,
            "the invoice is dated before the day the supply was received",
        );
    }
    let g = match gather(input, true) {
        Ok(g) => g,
        Err(missing) => return missing_outcome(WHAT, &missing),
    };
    let status = match g.registration {
        RegistrationType::Regular => SupplierStatus::Registered,
        RegistrationType::Unregistered | RegistrationType::Consumer => SupplierStatus::Unregistered,
        RegistrationType::Composition
        | RegistrationType::Sez
        | RegistrationType::Overseas
        | RegistrationType::Uin => {
            return Outcome::unsupported(
                WHAT,
                "the supplier is a composition, SEZ, overseas or UIN party, which the reverse-charge working does not handle",
            );
        }
    };
    let Some(due_by) = rcm_documents(status, input.receipt).self_invoice_due else {
        return Outcome::unsupported(
            WHAT,
            "the supplier is registered, so the supplier issues the invoice (s.31(3)(f) covers a supplier who is not registered)",
        );
    };
    Outcome::Value(SelfInvoice {
        supplier: g.supplier,
        serial: input.serial.to_owned(),
        issued_on: input.issued_on,
        recipient: g.recipient,
        lines: g.lines,
        taxable_total: input.payable.taxable_total,
        heads: input.payable.heads,
        tax: input.payable.totals,
        place_of_supply: g.place,
        reverse_charge: true,
        due_by,
    })
}

/// The payment voucher (s.31(3)(g), Rule 52) for paying `amount_paid` to the supplier on
/// `input.issued_on`.
///
/// Only a payment of the whole taxable value is supported: the tax on a part payment or an
/// advance would be a second computation of the working's figure, so it is `Unsupported`, as are a
/// serial number that is not allowed and any particular missing from the books (each named).
pub fn payment_voucher(
    input: &DocumentInputs<'_>,
    amount_paid: Paise,
) -> Outcome<PaymentVoucherDoc> {
    const WHAT: &str = "the payment voucher for a reverse-charge purchase (Rule 52)";
    if let Err(e) = validate_serial(input.serial) {
        return Outcome::unsupported(WHAT, e.to_string());
    }
    if let Some(reason) = out_of_books(input.voucher, input.issued_on) {
        return Outcome::unsupported(WHAT, reason);
    }
    if amount_paid != input.payable.taxable_total {
        return Outcome::unsupported(
            WHAT,
            "the payment is not the whole value of the purchase; the tax on a part payment or advance is not worked out here",
        );
    }
    let g = match gather(input, false) {
        Ok(g) => g,
        Err(missing) => return missing_outcome(WHAT, &missing),
    };
    Outcome::Value(PaymentVoucherDoc {
        supplier: g.supplier,
        serial: input.serial.to_owned(),
        issued_on: input.issued_on,
        recipient: g.recipient,
        descriptions: g.lines.iter().map(|l| l.description.clone()).collect(),
        amount_paid,
        rates_percent: g.lines.iter().map(|l| l.rate_percent).collect(),
        heads: input.payable.heads,
        tax: input.payable.totals,
        place_of_supply: g.place,
    })
}

#[cfg(test)]
mod s68_tests {
    use super::*;

    // Rule 46(b) / Rule 52(b), CGST Rules 2017 Part A (cbic-gst.gov.in, read 2026-12-18):
    // "not exceeding sixteen characters ... alphabets or numerals or special characters- hyphen or
    // dash and slash". Sixteen characters is allowed, seventeen is not.
    #[test]
    fn serial_rules() {
        assert_eq!(validate_serial("RC/24-25/0001"), Ok(()));
        assert_eq!(validate_serial("1234567890123456"), Ok(()));
        assert_eq!(
            validate_serial("12345678901234567"),
            Err(SerialError::TooLong { chars: 17 })
        );
        assert_eq!(validate_serial(""), Err(SerialError::Empty));
        assert_eq!(
            validate_serial("RC 1"),
            Err(SerialError::BadCharacter { character: ' ' })
        );
        assert_eq!(
            validate_serial("RC#1"),
            Err(SerialError::BadCharacter { character: '#' })
        );
    }
}
