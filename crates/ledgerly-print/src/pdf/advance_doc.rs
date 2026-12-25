//! The receipt voucher and the refund voucher of an advance (round s111).
//!
//! Rules 50 and 51 of the CGST Rules, 2017
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25) list
//! what each contains: "(a) name, address and Goods and Services Tax Identification Number of the
//! supplier; (b) a consecutive serial number not exceeding sixteen characters [...] containing
//! alphabets or numerals or special characters-hyphen or dash and slash [...]; (c) date of its
//! issue; (d) name, address and [GSTIN] or Unique Identity Number, if registered, of the recipient";
//! then, for a receipt voucher, "(e) description of goods or services; (f) amount of advance taken;
//! (g) rate of tax [...]; (h) amount of tax charged [...]; (i) place of supply along with the name of
//! State and its code, in case of a supply in the course of inter-State trade or commerce; (j) whether
//! the tax is payable on reverse charge basis; and (k) signature", and for a refund voucher the
//! "number and date of receipt voucher issued in accordance with the provisions of rule 50", the
//! "amount of refund made" and the "amount of tax paid". The place of supply prints on both, and for
//! a supply within the State too: neither rule forbids it.

use ledgerly_core::format::{amount_in_words, format_inr};
use ledgerly_core::{Date, LedgerId, Paise, Rate, StateCode};
use ledgerly_model::{Books, RegistrationType, Voucher};

use super::data::{address_text, date_text, missing, party_number, percent, sum, unsupported};
use super::page::{Align, BODY, Canvas};
use super::stock_doc::{Doc, canvas};
use super::{PrintedDocument, column, foot};
use crate::letterhead::Letterhead;
use crate::setup::PrintSetup;
use crate::template::PrintError;

/// The most characters of the serial number of either voucher (rules 50(b) and 51(b)).
const MAX_SERIAL: usize = 16;

/// The rate and the amount of one head of tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvanceHead {
    /// The tax: "CGST", "SGST", "UTGST" or "IGST".
    pub name: &'static str,
    /// Its rate in percent.
    pub rate: Rate,
    /// The tax charged on the advance, or paid on the part refunded.
    pub tax: Paise,
}

/// What a receipt or refund voucher says besides what its own voucher holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceVoucher<'a> {
    /// The number and date of the receipt voucher a refund voucher is against; `None` for a receipt
    /// voucher.
    pub refund_of: Option<(&'a str, Date)>,
    /// The ledger of the recipient of the supply, who paid the advance.
    pub party: LedgerId,
    /// The advance taken, or the refund made, tax included.
    pub amount: Paise,
    /// The description of the goods or services.
    pub description: &'a str,
    /// The place of supply.
    pub place: StateCode,
    /// The rate and amount of each head of tax; empty for a supply that has none.
    pub heads: &'a [AdvanceHead],
    /// Why no tax is charged, when none is.
    pub untaxed: Option<&'a str>,
}

/// The voucher's number as a serial number the rules allow.
fn serial<'a>(doc: &Doc<'a>) -> Result<&'a str, PrintError> {
    let number = doc.number()?;
    let fits = number.chars().count() <= MAX_SERIAL
        && number
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/');
    if fits {
        Ok(number)
    } else {
        Err(doc.lacks(
            "rules 50(b) and 51(b) of the CGST Rules allow a serial number of at most 16 letters, \
             figures, hyphens and slashes; change the numbering of the voucher type",
        ))
    }
}

/// The recipient: name, address, number and State. The rules ask for them "if registered"; of
/// another party what the ledger has is printed.
fn recipient(canvas: &mut Canvas, doc: &Doc<'_>, party: LedgerId) -> Result<(), PrintError> {
    let ledger = doc
        .books
        .masters
        .ledgers
        .get(&party)
        .ok_or_else(|| doc.lacks("its party is not in the books"))?;
    let details = ledger
        .party_on(doc.v.date)
        .ok_or_else(|| doc.lacks("the party has no party details"))?;
    canvas.skip(8);
    canvas.paragraph("Recipient of the supply", BODY, true)?;
    canvas.paragraph(&format!("Name: {}", ledger.name), BODY, false)?;
    let unregistered = matches!(
        details.registration,
        RegistrationType::Unregistered | RegistrationType::Consumer
    );
    match address_text(&details.address) {
        Some(address) => canvas.paragraph(&format!("Address: {address}"), BODY, false)?,
        None if unregistered => {}
        None => {
            return Err(doc.lacks(
                "the party has no address, and rules 50(d) and 51(d) of the CGST Rules ask for it",
            ));
        }
    }
    let (kind, number) = party_number(&details, &doc.label)?;
    canvas.paragraph(&format!("{kind}: {number}"), BODY, false)?;
    match details.state.or(details.address.state) {
        Some(s) => {
            let state = format!("State: {:02}-{}", s.get(), s.name());
            canvas.paragraph(&state, BODY, false)
        }
        None => Ok(()),
    }
}

/// The tax by head, and its total.
fn taxes(canvas: &mut Canvas, facts: &AdvanceVoucher<'_>) -> Result<(), PrintError> {
    let refund = facts.refund_of.is_some();
    canvas.skip(8);
    if !facts.heads.is_empty() {
        let cols = [
            column("Tax", 20, Align::Left),
            column("Rate", 10, Align::Right),
            column(
                if refund { "Tax paid" } else { "Tax charged" },
                14,
                Align::Right,
            ),
        ];
        let rows: Vec<Vec<String>> = facts
            .heads
            .iter()
            .map(|h| vec![h.name.to_owned(), percent(h.rate), format_inr(h.tax)])
            .collect();
        canvas.table_unbroken(&cols, &rows)?;
        canvas.skip(4);
        let total = sum(facts.heads.iter().map(|h| h.tax))?;
        canvas.label_value(
            "Total tax, included in the amount",
            &format_inr(total),
            BODY,
            false,
        )?;
    }
    match facts.untaxed {
        Some(why) => canvas.paragraph(why, BODY, false),
        None => Ok(()),
    }
}

/// Prints receipt `v` as the receipt voucher of the advance it took, or payment `v` as the refund
/// voucher of the advance it gives back, as `facts` says.
///
/// # Errors
/// [`PrintError::Unsupported`] for a cancelled or optional voucher, a company with no GST
/// registration on its date or whose address on record is another registration's, and an amount not
/// above zero; [`PrintError::Render`] naming a particular the books lack; [`PrintError::Setup`] for a
/// setting it cannot take, a marked copy among them.
pub fn render_advance_pages(
    v: &Voucher,
    books: &Books,
    facts: &AdvanceVoucher<'_>,
    own: &Letterhead,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    let doc = Doc::open(books, v)?;
    let registration = doc.issuer()?.ok_or_else(|| {
        unsupported(format!(
            "{}: the company has no GST registration in force on {}",
            doc.label,
            date_text(v.date)
        ))
    })?;
    if facts.amount <= Paise::ZERO {
        return Err(unsupported(format!(
            "{}: its amount is not above zero",
            doc.label
        )));
    }
    if facts.description.trim().is_empty() {
        return Err(missing("the description of the goods or services is blank"));
    }
    serial(&doc)?;
    let refund = facts.refund_of.is_some();
    let titles = if refund {
        ("Refund Voucher", "Refund Voucher No")
    } else {
        ("Receipt Voucher", "Receipt Voucher No")
    };
    let mut canvas = canvas(setup)?;
    doc.head(&mut canvas, own, titles, Some(registration))?;
    if let Some((number, date)) = facts.refund_of {
        let against = format!("Receipt voucher: {number} dated {}", date_text(date));
        canvas.paragraph(&against, BODY, false)?;
    }
    // An advance under reverse charge is refused where its tax is worked out.
    let reverse = if v.reverse_charge { "Yes" } else { "No" };
    let reverse = format!("Tax payable on reverse charge: {reverse}");
    canvas.paragraph(&reverse, BODY, false)?;
    recipient(&mut canvas, &doc, facts.party)?;
    let place = format!(
        "Place of supply: {:02}-{}",
        facts.place.get(),
        facts.place.name()
    );
    canvas.paragraph(&place, BODY, false)?;
    canvas.skip(8);
    let what = format!("Description of goods or services: {}", facts.description);
    canvas.paragraph(&what, BODY, false)?;
    canvas.skip(8);
    let label = if refund {
        "Amount of refund made"
    } else {
        "Amount of advance taken"
    };
    canvas.label_value(label, &format_inr(facts.amount), BODY, true)?;
    canvas.paragraph(&amount_in_words(facts.amount), BODY, false)?;
    taxes(&mut canvas, facts)?;
    doc.narration(&mut canvas)?;
    foot::signature(&mut canvas, doc.company_name(), foot::signatory(own))?;
    canvas.finish(setup)
}
