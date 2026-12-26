//! The receipt note, rejections in and out, stock journal and physical stock voucher (round s111).
//!
//! None is a document of the GST law, and the product's help pages give their fields and no printed
//! layout (<https://help.tallysolutions.com/receipt-notes/>, `/purchase-returns/`, `/stock-journal/`,
//! `/manufacturing-journal/` and `/physical-stock/`, read 2026-12-25). So each prints under the name
//! of its voucher with what the voucher holds, and one that goes with goods to or from a party says
//! that it is no tax invoice, note or delivery challan: no State, rate or amount of tax is on it.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Paise, Rate};
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    BaseVoucherKind, Books, GstRegistration, InventoryLine, JournalSide, RegistrationError, Voucher,
};

use super::data::{address_text, percent, plain, sum, two_places, unsupported};
use super::page::{Align, BODY, Canvas, Column};
use super::stock_doc::{Doc, canvas};
use super::{PrintedDocument, column, foot};
use crate::letterhead::Letterhead;
use crate::setup::PrintSetup;
use crate::template::PrintError;

/// What a voucher that goes with goods is not.
const NOT_A_TAX_DOCUMENT: &str = "This is not a tax invoice, a credit or debit note, or a delivery challan. No tax is charged on it.";

/// How a stock voucher prints.
#[derive(Clone, Copy)]
enum Form {
    /// Goods to or from a party, with the words above the party.
    WithParty(&'static str),
    /// A stock journal, in its two sides.
    Journal,
    /// A count of the stock.
    Count,
}

/// The title of the voucher and its form.
fn form(doc: &Doc<'_>) -> Result<(&'static str, Form), PrintError> {
    let refused = || {
        unsupported(format!(
            "{}: it is not a receipt note, a rejection, a stock journal or a physical stock voucher",
            doc.label
        ))
    };
    let made = !doc.v.rare.additional_costs.is_empty()
        || doc
            .v
            .inventory_lines
            .iter()
            .any(|l| l.refs.cost_allocation.is_some());
    match doc.kind().ok_or_else(refused)? {
        BaseVoucherKind::ReceiptNote => Ok(("Receipt Note", Form::WithParty("Received from"))),
        BaseVoucherKind::RejectionIn => Ok(("Rejections In", Form::WithParty("Returned by"))),
        BaseVoucherKind::RejectionOut => Ok(("Rejections Out", Form::WithParty("Returned to"))),
        // Additional costs and a % of cost allocation are a manufacturing journal's alone.
        BaseVoucherKind::StockJournal if made => Ok(("Manufacturing Journal", Form::Journal)),
        BaseVoucherKind::StockJournal => Ok(("Stock Journal", Form::Journal)),
        BaseVoucherKind::PhysicalStock => Ok(("Physical Stock", Form::Count)),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(refused()),
    }
}

/// The name the company gave the voucher's type, when it is not the one every company starts with.
fn own_type_name<'a>(doc: &Doc<'a>, title: &str) -> Option<&'a str> {
    let voucher_type = doc.books.masters.voucher_types.get(&doc.v.type_id)?;
    let seeded = default_voucher_types()
        .iter()
        .any(|t| t.name == voucher_type.name);
    (!seeded && !voucher_type.name.eq_ignore_ascii_case(title)).then_some(&*voucher_type.name)
}

/// Where the goods of `line` are: each godown, its batch, and its quantity when there are several.
fn godowns(doc: &Doc<'_>, line: &InventoryLine) -> Result<String, PrintError> {
    let masters = &doc.books.masters;
    let mut out = Vec::with_capacity(line.godowns.len());
    for a in &line.godowns {
        let godown = masters
            .godowns
            .get(&a.godown)
            .ok_or_else(|| doc.lacks("a godown is not in the books"))?;
        let mut text = godown.name.clone();
        if let Some(batch) = a.batch {
            let batch = masters
                .batches
                .get(&batch)
                .ok_or_else(|| doc.lacks("a batch is not in the books"))?;
            text = format!("{text}, batch {}", batch.name);
        }
        if line.godowns.len() > 1 {
            text = format!("{text}: {}", plain(a.qty.0));
        }
        out.push(text);
    }
    Ok(out.join("; "))
}

/// A column that prints only when a line has something in it: its heading, share and cell.
type OptionalColumn = (&'static str, i32, fn(&InventoryLine) -> Option<String>);

/// The columns between the goods and their quantity.
const REFERENCES: [OptionalColumn; 2] = [
    ("Order No", 10, |l| l.refs.order.clone()),
    ("Tracking No", 10, |l| l.refs.tracking.clone()),
];

/// The table of `lines` and, under it when the lines have a value, their total.
fn items(
    canvas: &mut Canvas,
    doc: &Doc<'_>,
    lines: &[&InventoryLine],
    quantity: &'static str,
) -> Result<(), PrintError> {
    let held = |of: fn(&InventoryLine) -> Option<String>| lines.iter().any(|l| of(l).is_some());
    let references: Vec<OptionalColumn> = REFERENCES.into_iter().filter(|c| held(c.2)).collect();
    let discount: fn(&InventoryLine) -> Option<String> =
        |l| l.discount_percent.filter(|d| !d.0.is_zero()).map(percent);
    let share: fn(&InventoryLine) -> Option<String> =
        |l| l.refs.cost_allocation.map(|r: Rate| percent(r));
    let billed: fn(&InventoryLine) -> Option<String> = |l| l.refs.billed.map(|q| plain(q.0));
    let valued = lines.iter().any(|l| l.amount != Paise::ZERO);
    let placed = lines.iter().any(|l| !l.godowns.is_empty());
    let mut cols: Vec<Column<'_>> = vec![
        column("#", 4, Align::Left),
        column("Description", 22, Align::Left),
    ];
    if placed {
        cols.push(column("Godown", 16, Align::Left));
    }
    cols.extend(
        references
            .iter()
            .map(|(title, weight, _)| column(title, *weight, Align::Left)),
    );
    cols.push(column(quantity, 9, Align::Right));
    cols.push(column("Unit", 6, Align::Left));
    if valued {
        cols.push(column("Rate", 10, Align::Right));
    }
    let extra: Vec<OptionalColumn> = [
        ("Billed", 8, billed),
        ("Disc", 6, discount),
        ("Cost share", 8, share),
    ]
    .into_iter()
    .filter(|c| valued && held(c.2))
    .collect();
    cols.extend(
        extra
            .iter()
            .map(|(title, weight, _)| column(title, *weight, Align::Right)),
    );
    if valued {
        cols.push(column("Value", 12, Align::Right));
    }
    let mut rows = Vec::with_capacity(lines.len());
    for (at, line) in lines.iter().enumerate() {
        let (item, unit) = doc.item(line)?;
        let mut row = vec![at.saturating_add(1).to_string(), item.name.clone()];
        if placed {
            row.push(godowns(doc, line)?);
        }
        let or_dash = |c: &OptionalColumn| (c.2)(line).unwrap_or_else(|| "-".to_owned());
        row.extend(references.iter().map(or_dash));
        row.push(plain(line.qty.0));
        row.push(unit.symbol.clone());
        if valued {
            row.push(two_places(line.rate.0));
        }
        row.extend(extra.iter().map(or_dash));
        if valued {
            row.push(format_inr(line.amount));
        }
        rows.push(row);
    }
    canvas.table_unbroken(&cols, &rows)?;
    if valued {
        let total = sum(lines.iter().map(|l| l.amount))?;
        canvas.skip(4);
        canvas.label_value("Total value", &format_inr(total), BODY, true)?;
    }
    Ok(())
}

/// The party of a receipt note or a rejection, when the voucher names one.
fn party(canvas: &mut Canvas, doc: &Doc<'_>, title: &str) -> Result<(), PrintError> {
    let Some(id) = doc.v.party else {
        return Ok(());
    };
    let ledgers = &doc.books.masters.ledgers;
    let ledger = ledgers
        .get(&id)
        .ok_or_else(|| doc.lacks("its party is not in the books"))?;
    canvas.skip(8);
    canvas.paragraph(title, BODY, true)?;
    canvas.paragraph(&format!("Name: {}", ledger.name), BODY, false)?;
    let Some(details) = ledger.party_on(doc.v.date) else {
        return Ok(());
    };
    if let Some(address) = address_text(&details.address) {
        canvas.paragraph(&format!("Address: {address}"), BODY, false)?;
    }
    match &details.gstin {
        Some(gstin) => canvas.paragraph(&format!("GSTIN: {}", gstin.as_str()), BODY, false),
        None => Ok(()),
    }
}

/// The two sides of a stock journal, and the costs added to what was made.
fn journal(canvas: &mut Canvas, doc: &Doc<'_>) -> Result<(), PrintError> {
    for (side, title) in [
        (JournalSide::Source, "Source (Consumption)"),
        (JournalSide::Destination, "Destination (Production)"),
    ] {
        let lines: Vec<&InventoryLine> = doc
            .v
            .inventory_lines
            .iter()
            .filter(|l| l.refs.side == Some(side))
            .collect();
        if lines.is_empty() {
            continue;
        }
        canvas.skip(8);
        canvas.paragraph(title, BODY, true)?;
        items(canvas, doc, &lines, "Qty")?;
    }
    let costs = &doc.v.rare.additional_costs;
    if costs.is_empty() {
        return Ok(());
    }
    canvas.skip(8);
    canvas.paragraph("Additional costs", BODY, true)?;
    for cost in costs {
        let ledger = doc
            .books
            .masters
            .ledgers
            .get(&cost.ledger)
            .ok_or_else(|| doc.lacks("the ledger of an additional cost is not in the books"))?;
        canvas.label_value(&ledger.name, &format_inr(cost.amount), BODY, false)?;
    }
    let total = sum(costs.iter().map(|c| c.amount))?;
    canvas.label_value("Total additional costs", &format_inr(total), BODY, true)
}

/// The company's GSTIN, left out when the company has several and the voucher does not say which
/// is meant: none of these documents need carry one.
fn own_gstin<'a>(doc: &Doc<'a>) -> Result<Option<&'a GstRegistration>, PrintError> {
    match doc.registration() {
        Ok(own) => Ok(own),
        Err(RegistrationError::NotRecorded { .. } | RegistrationError::Unregistered) => Ok(None),
        Err(e @ RegistrationError::NotHeld { .. }) => Err(unsupported(e.to_string())),
    }
}

/// Prints receipt note, rejections in, rejections out, stock journal (a manufacturing journal among
/// them) or physical stock voucher `v` with what it holds.
///
/// # Errors
/// [`PrintError::Unsupported`] for a voucher of another kind, a cancelled or optional one, one with
/// no item lines, and one with ledger lines, which have no place in the layout;
/// [`PrintError::Render`] when the books lack something it names; [`PrintError::Setup`] for a setting
/// it cannot take, a marked copy among them.
pub fn render_goods_pages(
    v: &Voucher,
    books: &Books,
    own: &Letterhead,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    let doc = Doc::new(books, v)?;
    let (title, form) = form(&doc)?;
    if !v.ledger_lines.is_empty() {
        return Err(unsupported(format!(
            "{}: a {title} with ledger lines is not printed yet",
            doc.label
        )));
    }
    let gstin = own_gstin(&doc)?;
    let mut canvas = canvas(setup)?;
    doc.head(&mut canvas, own, (title, "Voucher No"), gstin)?;
    if let Some(name) = own_type_name(&doc, title) {
        canvas.paragraph(&format!("Voucher type: {name}"), BODY, false)?;
    }
    if let Some(reference) = v.reference.as_deref().filter(|r| !r.trim().is_empty()) {
        canvas.paragraph(&format!("Reference: {reference}"), BODY, false)?;
    }
    let lines: Vec<&InventoryLine> = v.inventory_lines.iter().collect();
    match form {
        Form::WithParty(heading) => {
            party(&mut canvas, &doc, heading)?;
            canvas.skip(8);
            items(&mut canvas, &doc, &lines, "Qty")?;
            canvas.skip(8);
            canvas.paragraph(NOT_A_TAX_DOCUMENT, BODY, false)?;
        }
        Form::Journal => journal(&mut canvas, &doc)?,
        Form::Count => {
            canvas.skip(8);
            items(&mut canvas, &doc, &lines, "Qty counted")?;
        }
    }
    doc.narration(&mut canvas)?;
    foot::signature(&mut canvas, doc.company_name(), &own.signatory)?;
    canvas.finish(setup)
}
