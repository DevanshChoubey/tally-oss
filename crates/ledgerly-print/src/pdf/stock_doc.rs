//! The delivery challan and the sales and purchase order (round s110).
//!
//! Rule 55(1) of the CGST Rules, 2017, lists what a delivery challan carries
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, as amended up to
//! 1 June 2021, read 2026-12-21): "(i) date and number of the delivery challan; (ii) name, address
//! and Goods and Services Tax Identification Number of the consigner, if registered; (iii) name,
//! address and [GSTIN] or Unique Identity Number of the consignee, if registered; (iv) Harmonised
//! System of Nomenclature code and description of goods; (v) quantity (provisional, where the
//! exact quantity being supplied is not known); (vi) taxable value; (vii) tax rate and tax amount
//! [...] where the transportation is for supply to the consignee; (viii) place of supply, in case
//! of inter-State movement; and (ix) signature." Its copies are in [`crate::copies`].
//!
//! An order is no document of the GST law: no source read sets its particulars, so it prints what
//! the order voucher holds. It charges no tax and says so beside its total.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, Paise, Rate, StateCode};
use ledgerly_model::{
    BaseVoucherKind, Books, DeliveryPurpose, GstRegistration, InventoryLine, Ledger,
    RegistrationError, RegistrationType, StockItem, Unit, Voucher, VoucherStatus,
    registrations_for,
};

use super::data::{
    address_text, date_text, missing, party_number, percent, plain, sum, two_places, unsupported,
};
use super::page::{Align, BODY, Canvas, Column};
use super::{PrintedDocument, column, foot, mm_to_points};
use crate::copies::{self, CHALLAN_COPIES};
use crate::letterhead::Letterhead;
use crate::setup::{Paper, PrintSetup};
use crate::template::PrintError;

/// The tax of one item line of a challan, as the engine works it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTaxes {
    /// The taxable value the tax is worked out on; it must be the line's amount.
    pub taxable: Paise,
    /// The GST rate in percent, all heads together.
    pub rate: Rate,
    /// Central tax.
    pub cgst: Paise,
    /// State tax.
    pub sgst: Paise,
    /// Integrated tax.
    pub igst: Paise,
}

/// A voucher being printed, with the books it is read against.
pub(super) struct Doc<'a> {
    pub(super) books: &'a Books,
    pub(super) v: &'a Voucher,
    /// "voucher DN/1", for a refusal.
    pub(super) label: String,
}

impl<'a> Doc<'a> {
    pub(super) fn new(books: &'a Books, v: &'a Voucher) -> Result<Self, PrintError> {
        let doc = Self::open(books, v)?;
        if v.inventory_lines.is_empty() {
            return Err(unsupported(format!("{}: it has no item lines", doc.label)));
        }
        Ok(doc)
    }

    /// As [`Doc::new`], for a voucher that need not have item lines.
    pub(super) fn open(books: &'a Books, v: &'a Voucher) -> Result<Self, PrintError> {
        let label = v.number.as_deref().map_or_else(
            || format!("voucher id {}", v.id.0),
            |n| format!("voucher {n}"),
        );
        match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
            VoucherStatus::Optional | VoucherStatus::Cancelled => {
                return Err(unsupported(format!(
                    "{label}: a cancelled or optional voucher is not printed"
                )));
            }
        }
        Ok(Self { books, v, label })
    }

    pub(super) fn kind(&self) -> Option<BaseVoucherKind> {
        let types = &self.books.masters.voucher_types;
        types.get(&self.v.type_id).map(|t| t.base)
    }

    pub(super) fn lacks(&self, what: &str) -> PrintError {
        missing(format!("{}: {what}", self.label))
    }

    pub(super) fn number(&self) -> Result<&'a str, PrintError> {
        let number = self.v.number.as_deref();
        number.ok_or_else(|| self.lacks("it has no number yet"))
    }

    pub(super) fn company_name(&self) -> &'a str {
        let company = &self.books.company;
        company.mailing_name.as_deref().unwrap_or(&company.name)
    }

    /// The registration the voucher belongs to, when it is in force on the voucher's date.
    pub(super) fn registration(&self) -> Result<Option<&'a GstRegistration>, RegistrationError> {
        let own = registrations_for(&self.books.company, self.v)?;
        Ok(own.first().filter(|r| r.effective_from <= self.v.date))
    }

    fn party(&self) -> Result<&'a Ledger, PrintError> {
        self.v
            .party
            .and_then(|id| self.books.masters.ledgers.get(&id))
            .ok_or_else(|| self.lacks("it has no party in the books"))
    }

    /// The registration the document names as the issuer's, refused when the company's address on
    /// record is another's: the company keeps one address, of its first GSTIN.
    pub(super) fn issuer(&self) -> Result<Option<&'a GstRegistration>, PrintError> {
        let own = self
            .registration()
            .map_err(|e| unsupported(e.to_string()))?;
        let first = self.books.company.registrations.first();
        if let Some(other) = own.filter(|r| Some(*r) != first) {
            return Err(unsupported(format!(
                "{}: the company's address on record is of its first GSTIN; the address of {} is \
                 not kept, and the document must show it",
                self.label, other.gstin
            )));
        }
        Ok(own)
    }

    pub(super) fn item(
        &self,
        line: &InventoryLine,
    ) -> Result<(&'a StockItem, &'a Unit), PrintError> {
        let masters = &self.books.masters;
        let item = masters.stock_items.get(&line.item);
        item.zip(masters.units.get(&line.unit))
            .ok_or_else(|| self.lacks("a stock item or its unit is not in the books"))
    }

    pub(super) fn items_total(&self) -> Result<Paise, PrintError> {
        sum(self.v.inventory_lines.iter().map(|l| l.amount))
    }

    /// The company, its address and GSTIN, the document's title, its number and its date.
    pub(super) fn head(
        &self,
        canvas: &mut Canvas,
        own: &Letterhead,
        (title, number_label): (&str, &str),
        gstin: Option<&GstRegistration>,
    ) -> Result<(), PrintError> {
        foot::logo(canvas, own.logo.as_ref());
        canvas.paragraph(self.company_name(), 14, true)?;
        let address = address_text(&self.books.company.address)
            .ok_or_else(|| missing("the company has no address"))?;
        canvas.paragraph(&address, BODY, false)?;
        if let Some(r) = gstin {
            canvas.paragraph(&format!("GSTIN: {}", r.gstin.as_str()), BODY, false)?;
        }
        canvas.paragraph(title, 16, true)?;
        canvas.paragraph(&format!("{number_label}: {}", self.number()?), BODY, false)?;
        canvas.paragraph(&format!("Date: {}", date_text(self.v.date)), BODY, false)
    }

    pub(super) fn narration(&self, canvas: &mut Canvas) -> Result<(), PrintError> {
        let words = self.v.narration.trim();
        if words.is_empty() {
            return Ok(());
        }
        canvas.skip(8);
        canvas.paragraph(&format!("Remarks: {words}"), BODY, false)
    }
}

pub(super) fn canvas(setup: &PrintSetup) -> Result<Canvas, PrintError> {
    setup.check()?;
    let (width, height) = setup.paper.unwrap_or(Paper::A4).millimetres();
    Ok(Canvas::new(mm_to_points(width), mm_to_points(height)))
}

/// What the goods of a challan move for, as it prints.
fn purpose_words(purpose: DeliveryPurpose) -> &'static str {
    match purpose {
        DeliveryPurpose::JobWork => "Job work",
        DeliveryPurpose::SupplyOnApproval => "Supply on approval",
        DeliveryPurpose::LiquidGas => "Supply of liquid gas, quantity not known at removal",
        DeliveryPurpose::Other => "Other than by way of supply",
    }
}

/// The State the goods go to: the consignee's own.
fn consignee_state(doc: &Doc<'_>) -> Result<StateCode, PrintError> {
    let party = doc.party()?;
    let details = party
        .party_on(doc.v.date)
        .ok_or_else(|| doc.lacks("the party has no party details"))?;
    if details.registration == RegistrationType::Overseas {
        return Err(unsupported(format!(
            "{}: a challan for goods sent outside India is not printed; no source read says what \
             it carries",
            doc.label
        )));
    }
    details
        .state
        .or(details.address.state)
        .ok_or_else(|| doc.lacks("the party has no State, which its place of supply needs"))
}

/// The name of a tax column and the amount of a line it holds.
type TaxHead = (&'static str, fn(&LineTaxes) -> Paise);

/// Whether a line is billed for another quantity than its actual one (round s111).
fn bills_apart(doc: &Doc<'_>) -> bool {
    doc.v
        .inventory_lines
        .iter()
        .any(|l| l.refs.billed.is_some())
}

/// The item table of a challan and, under it, its totals. `taxes` has one entry per line, or none
/// when the challan charges no tax.
fn challan_items(
    canvas: &mut Canvas,
    doc: &Doc<'_>,
    taxes: &[LineTaxes],
) -> Result<(), PrintError> {
    let heads: [TaxHead; 3] = [
        ("CGST", |t| t.cgst),
        ("SGST", |t| t.sgst),
        ("IGST", |t| t.igst),
    ];
    let mut charged = Vec::new();
    for (name, of) in heads {
        let total = sum(taxes.iter().map(of))?;
        if total != Paise::ZERO {
            charged.push((name, of, total));
        }
    }
    let provisional = doc.v.rare.delivery_purpose == Some(DeliveryPurpose::LiquidGas);
    let mut cols = vec![
        column("#", 4, Align::Left),
        column("Description", 24, Align::Left),
        column("HSN/SAC", 9, Align::Left),
        column(
            if provisional {
                "Qty (provisional)"
            } else {
                "Qty"
            },
            10,
            Align::Right,
        ),
        column("Unit", 6, Align::Left),
        column("Rate", 10, Align::Right),
        column("Taxable value", 13, Align::Right),
    ];
    // The rate multiplies the billed quantity, so a line that has its own shows both (round s111).
    let billed = bills_apart(doc);
    if billed {
        cols.insert(4, column("Billed qty", 8, Align::Right));
    }
    if !taxes.is_empty() {
        cols.push(column("GST", 6, Align::Right));
    }
    cols.extend(
        charged
            .iter()
            .map(|(name, _, _)| column(name, 10, Align::Right)),
    );
    let mut rows = Vec::with_capacity(doc.v.inventory_lines.len());
    for (at, line) in doc.v.inventory_lines.iter().enumerate() {
        let (item, unit) = doc.item(line)?;
        let hsn = item
            .hsn
            .as_ref()
            .ok_or_else(|| doc.lacks(&format!("item \"{}\" has no HSN code", item.name)))?;
        let mut row = vec![
            at.saturating_add(1).to_string(),
            item.name.clone(),
            hsn.as_str().to_owned(),
            plain(line.qty.0),
            unit.symbol.clone(),
            two_places(line.rate.0),
            format_inr(line.amount),
        ];
        if billed {
            row.insert(4, plain(line.billed_qty().0));
        }
        if let Some(tax) = taxes.get(at) {
            row.push(percent(tax.rate));
            row.extend(charged.iter().map(|(_, of, _)| format_inr(of(tax))));
        }
        rows.push(row);
    }
    canvas.skip(8);
    canvas.table_unbroken(&cols, &rows)?;
    canvas.skip(8);
    let value = doc.items_total()?;
    canvas.label_value("Taxable value", &format_inr(value), BODY, taxes.is_empty())?;
    if taxes.is_empty() {
        return canvas.paragraph("No tax is charged on this challan.", BODY, false);
    }
    for (name, _, total) in &charged {
        canvas.label_value(name, &format_inr(*total), BODY, false)?;
    }
    let total = sum(std::iter::once(value).chain(charged.iter().map(|(_, _, t)| *t)))?;
    canvas.label_value("Total", &format_inr(total), BODY, true)
}

/// Prints delivery note `v` as a delivery challan, marked as `setup` asks and with all three of
/// rule 55(2)'s copies when it asks nothing.
///
/// `taxes` holds the tax of every item line when the goods are supplied to the consignee, and is
/// empty for a movement that charges none. The voucher's place of supply prints, else the
/// consignee's State, where the goods go.
///
/// # Errors
/// [`PrintError::Unsupported`] for a voucher that is not a delivery note, is cancelled or
/// optional, goes outside India, or whose company has several GSTINs; [`PrintError::Render`] when
/// the books lack a particular rule 55 asks for or the taxes do not fit the lines;
/// [`PrintError::Setup`] for a mark or setting the challan cannot take.
pub fn render_challan_pages(
    v: &Voucher,
    books: &Books,
    taxes: &[LineTaxes],
    own: &Letterhead,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    let doc = Doc::new(books, v)?;
    if doc.kind() != Some(BaseVoucherKind::DeliveryNote) {
        return Err(unsupported(format!(
            "{}: it is not a delivery note",
            doc.label
        )));
    }
    let lines = &v.inventory_lines;
    let fits =
        taxes.len() == lines.len() && taxes.iter().zip(lines).all(|(t, l)| t.taxable == l.amount);
    if !taxes.is_empty() && !fits {
        return Err(doc.lacks("the tax worked out does not fit its item lines"));
    }
    // A challan has its consigner's name, address and GSTIN (Rule 55(1)).
    let registration = doc.issuer()?;
    let marks = copies::chosen(
        setup.copy_labels.as_deref().unwrap_or(CHALLAN_COPIES),
        CHALLAN_COPIES,
    )?;
    let state = consignee_state(&doc)?;
    let place = v.place_of_supply.unwrap_or(state);
    let mut canvas = canvas(setup)?;
    let titles = ("Delivery Challan", "Challan No");
    doc.head(&mut canvas, own, titles, registration)?;
    if let Some(purpose) = v.rare.delivery_purpose {
        canvas.paragraph(&format!("Purpose: {}", purpose_words(purpose)), BODY, false)?;
    }
    canvas.skip(8);
    canvas.paragraph("Consignee", BODY, true)?;
    let party = doc.party()?;
    canvas.paragraph(&format!("Name: {}", party.name), BODY, false)?;
    let details = party
        .party_on(doc.v.date)
        .ok_or_else(|| doc.lacks("the party has no party details"))?;
    let address =
        address_text(&details.address).ok_or_else(|| doc.lacks("the party has no address"))?;
    canvas.paragraph(&format!("Address: {address}"), BODY, false)?;
    let (kind, number) = party_number(&details, &doc.label)?;
    canvas.paragraph(&format!("{kind}: {number}"), BODY, false)?;
    let place = format!("Place of supply: {:02}-{}", place.get(), place.name());
    canvas.paragraph(&place, BODY, false)?;
    challan_items(&mut canvas, &doc, taxes)?;
    doc.narration(&mut canvas)?;
    foot::signature(&mut canvas, doc.company_name(), foot::signatory(own))?;
    canvas.finish_marked(setup, &marks)
}

/// The item table of an order. The Order No., Due on and Disc columns print only when a line has
/// one.
fn order_items(canvas: &mut Canvas, doc: &Doc<'_>) -> Result<(), PrintError> {
    let lines = &doc.v.inventory_lines;
    let or_dash = |text: Option<String>| text.unwrap_or_else(|| "-".to_owned());
    let has_order = lines.iter().any(|l| l.refs.order.is_some());
    let has_due = lines.iter().any(|l| l.refs.due.is_some());
    let has_discount = lines.iter().any(|l| l.discount_percent.is_some());
    let mut cols: Vec<Column<'_>> = vec![
        column("#", 4, Align::Left),
        column("Description", 24, Align::Left),
        column("HSN/SAC", 9, Align::Left),
    ];
    if has_order {
        cols.push(column("Order No", 11, Align::Left));
    }
    if has_due {
        cols.push(column("Due on", 12, Align::Left));
    }
    cols.push(column("Qty", 8, Align::Right));
    cols.push(column("Unit", 6, Align::Left));
    cols.push(column("Rate", 10, Align::Right));
    if has_discount {
        cols.push(column("Disc", 6, Align::Right));
    }
    cols.push(column("Amount", 13, Align::Right));
    let mut rows = Vec::with_capacity(lines.len());
    for (at, line) in lines.iter().enumerate() {
        let (item, unit) = doc.item(line)?;
        let mut row = vec![
            at.saturating_add(1).to_string(),
            item.name.clone(),
            or_dash(item.hsn.as_ref().map(|h| h.as_str().to_owned())),
        ];
        if has_order {
            row.push(or_dash(line.refs.order.clone()));
        }
        if has_due {
            row.push(or_dash(line.refs.due.map(|d: Date| date_text(d))));
        }
        row.push(plain(line.qty.0));
        row.push(unit.symbol.clone());
        row.push(two_places(line.rate.0));
        if has_discount {
            row.push(or_dash(line.discount_percent.map(percent)));
        }
        row.push(format_inr(line.amount));
        rows.push(row);
    }
    canvas.skip(8);
    canvas.table_unbroken(&cols, &rows)
}

/// Prints sales or purchase order `v`: the company, the order's number and date, the party, the
/// items with what was agreed, and their total, tax not included.
///
/// # Errors
/// [`PrintError::Unsupported`] for a voucher that is not an order, is cancelled or optional, or
/// has ledger lines (charges have no place in the layout yet); [`PrintError::Render`] when the
/// books lack something it prints; [`PrintError::Setup`] for a setting it cannot take, a marked
/// copy among them.
pub fn render_order_pages(
    v: &Voucher,
    books: &Books,
    own: &Letterhead,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    let doc = Doc::new(books, v)?;
    let (title, party_title) = match doc.kind() {
        Some(BaseVoucherKind::SalesOrder) => ("Sales Order", "Buyer"),
        Some(BaseVoucherKind::PurchaseOrder) => ("Purchase Order", "Supplier"),
        Some(_) | None => {
            return Err(unsupported(format!(
                "{}: it is not a sales or purchase order",
                doc.label
            )));
        }
    };
    if !v.ledger_lines.is_empty() {
        return Err(unsupported(format!(
            "{}: an order with ledger lines is not printed yet",
            doc.label
        )));
    }
    let mut canvas = canvas(setup)?;
    // The company's GSTIN identifies it to the other side; an order need not carry one, so it is
    // left out when the company has several and the voucher does not say which is meant.
    let gstin = match doc.registration() {
        Ok(own) => own,
        Err(RegistrationError::NotRecorded { .. } | RegistrationError::Unregistered) => None,
        Err(e @ RegistrationError::NotHeld { .. }) => return Err(unsupported(e.to_string())),
    };
    doc.head(&mut canvas, own, (title, "Order No"), gstin)?;
    if let Some(reference) = v.reference.as_deref().filter(|r| !r.trim().is_empty()) {
        canvas.paragraph(&format!("Reference: {reference}"), BODY, false)?;
    }
    canvas.skip(8);
    canvas.paragraph(party_title, BODY, true)?;
    let party = doc.party()?;
    canvas.paragraph(&format!("Name: {}", party.name), BODY, false)?;
    if let Some(details) = party.party_on(v.date) {
        if let Some(address) = address_text(&details.address) {
            canvas.paragraph(&format!("Address: {address}"), BODY, false)?;
        }
        if let Some(gstin) = &details.gstin {
            canvas.paragraph(&format!("GSTIN: {}", gstin.as_str()), BODY, false)?;
        }
    }
    order_items(&mut canvas, &doc)?;
    canvas.skip(8);
    let total = format_inr(doc.items_total()?);
    canvas.label_value("Total (tax not included)", &total, BODY, true)?;
    doc.narration(&mut canvas)?;
    foot::signature(&mut canvas, doc.company_name(), &own.signatory)?;
    canvas.finish(setup)
}
