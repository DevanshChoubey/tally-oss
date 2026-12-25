//! Round s81: a stock item row of a sheet can carry its GST details, and the preview lists them.
//!
//! Sources, read 2026-12-20: the product's help pages on importing with any Excel file
//! (<https://help.tallysolutions.com/import-data-using-any-excel-file/>) and with sample Excel files
//! (<https://help.tallysolutions.com/how-to-import-data-using-sample-excel-files/>) name no column
//! of a stock item sheet, so the columns and their values are this program's own choice. Every
//! expected value is `derived` by hand from the cells and amounts below, never `observed`. The
//! tax of the invoices follows the 18 and 5 per cent slabs of the bundled pack (slab.eighteen and
//! slab.five, Notification No. 9/2025-Central Tax (Rate)), CGST and SGST each half of the rate for
//! a supply inside the State (IGST Act s.8).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, MappingTemplate, SheetColumn, SheetMapping, StockItemColumns,
};
use ledgerly_core::{
    Clock, CompanyId, Decimal, GodownId, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Qty, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GodownAllocation, GstHistory,
    GstRegistration, InventoryLine, Ledger, NegativeStockPolicy, PartyDetails, RegistrationType,
    ReservedGroup, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BUYER: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);
const CGST: LedgerId = LedgerId(30);
const SGST: LedgerId = LedgerId(31);
const IGST: LedgerId = LedgerId(32);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

fn buyer() -> Ledger {
    Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Regular,
            gstin: Some(gstin_of("29FGHIJ5678K1Z")),
            pan: None,
            state: Some(state(29)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(BUYER, "Ka Buyer", ReservedGroup::SundryDebtors)
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Sheet Item Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(29),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin_of("29ABCDE1234F1Z"),
            state: state(29),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// A company with a buyer, a sales ledger, the three tax ledgers and the unit `pcs`.
fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&dir.path().join("items.ledgerly"), &company(), clock).unwrap();
    for l in [
        buyer(),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UnitId(0),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    (dir, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

const HEAD: &str = "Item,Unit,HSN,Tax,Rate,From,RCM\n";

fn template() -> MappingTemplate {
    MappingTemplate {
        name: "Items".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::StockItems(StockItemColumns {
            name: header("Item"),
            under: None,
            unit: header("Unit"),
            opening_qty: None,
            opening_rate: None,
            godown: None,
            hsn: Some(header("HSN")),
            taxability: Some(header("Tax")),
            gst_rate: Some(header("Rate")),
            applicable_from: Some(header("From")),
            reverse_charge: Some(header("RCM")),
        }),
    }
}

fn item(b: &Books, name: &str) -> StockItem {
    b.masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("item {name}"))
        .clone()
}

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

fn history(from: time::Date, taxability: Taxability, pct: Option<Rate>) -> GstHistory {
    GstHistory {
        effective_from: from,
        taxability,
        rate_percent: pct,
    }
}

/// A template of the Name and Unit headings whose HSN/SAC column is typed as the capitals `text`,
/// which the screen sends as a column letter.
fn hsn_in_capitals(text: &str) -> MappingTemplate {
    let mut t = template();
    if let SheetMapping::StockItems(c) = &mut t.mapping {
        c.hsn = Some(SheetColumn::Letter(text.to_owned()));
        c.taxability = None;
        c.gst_rate = None;
        c.applicable_from = None;
        c.reverse_charge = None;
    }
    t
}

fn refusal_of(api: &mut Api, t: &MappingTemplate, file: &std::path::Path) -> String {
    match api.import_sheet(t, file) {
        Ok(s) => panic!("expected a refusal, got {s:?}"),
        Err(e) => e.to_string(),
    }
}

/// `HSN` is a heading people use and also a column letter far to the right, where every cell is
/// blank: the code was lost without a word. The heading is the column.
#[test]
fn a_heading_in_capitals_is_the_column_and_not_a_column_letter() {
    let (dir, mut api) = setup();
    let file = write(dir.path(), "h.csv", "Item,Unit,HSN\nCement,pcs,2523\n");
    let s = ok(api.import_sheet(&hsn_in_capitals("HSN"), &file));
    assert_eq!((s.created, s.exceptions.len()), (1, 0));
    // derived: the cell under the heading HSN is 2523.
    let cement = item(&ok(api.books()), "Cement");
    assert_eq!(cement.hsn, Some(Hsn::parse("2523").unwrap()));
}

#[test]
fn capitals_that_are_no_heading_or_name_two_columns_are_refused_and_a_letter_still_works() {
    let (dir, mut api) = setup();
    let file = write(dir.path(), "n.csv", "Item,Unit,Code\nCement,pcs,2523\n");
    // No heading HSN, and no sheet reaches column HSN.
    let why = refusal_of(&mut api, &hsn_in_capitals("HSN"), &file);
    assert!(why.contains("no column 'HSN'"), "{why}");
    // The heading B is on column C, and the letter B is the Unit column.
    let two = write(dir.path(), "two.csv", "Item,Unit,B\nCement,pcs,2523\n");
    let why = refusal_of(&mut api, &hsn_in_capitals("B"), &two);
    assert!(
        why.contains("both a column letter and the heading"),
        "{why}"
    );
    // derived: column C of the first sheet holds 2523.
    assert_eq!(
        ok(api.import_sheet(&hsn_in_capitals("C"), &file)).created,
        1
    );
    let cement = item(&ok(api.books()), "Cement");
    assert_eq!(cement.hsn, Some(Hsn::parse("2523").unwrap()));
}

#[test]
fn good_rows_carry_their_hsn_rate_date_and_flag() {
    let (dir, mut api) = setup();
    let body = format!(
        "{HEAD}\
Cement,pcs,2523,Taxable,18,01-04-2026,No\n\
Pipes,pcs,3917,Taxable,5,2026-10-01,Yes\n\
Books,pcs,4901,Exempt,,01/04/2026,No\n\
Tap,pcs,,,,,\n\
Nut,pcs,7318,,,,\n"
    );
    let file = write(dir.path(), "g.csv", &body);
    let s = ok(api.import_sheet(&template(), &file));
    assert_eq!(
        (s.created, s.exceptions.len()),
        (5, 0),
        "{:?}",
        s.exceptions
    );
    let b = ok(api.books());
    // derived: each cell is read as written; Yes is true; the date cell is the entry's date.
    let cement = item(&b, "Cement");
    assert_eq!(cement.hsn, Some(Hsn::parse("2523").unwrap()));
    assert_eq!(
        cement.gst_history,
        vec![history(
            date!(2026 - 04 - 01),
            Taxability::Taxable,
            Some(rate("18"))
        )]
    );
    assert!(!cement.reverse_charge);
    let pipes = item(&b, "Pipes");
    assert_eq!(
        pipes.gst_history,
        vec![history(
            date!(2026 - 10 - 01),
            Taxability::Taxable,
            Some(rate("5"))
        )]
    );
    assert!(pipes.reverse_charge);
    assert_eq!(
        item(&b, "Books").gst_history,
        vec![history(date!(2026 - 04 - 01), Taxability::Exempt, None)]
    );
    // derived: all GST cells blank sets none; an HSN alone sets only the code.
    let tap = item(&b, "Tap");
    assert_eq!((tap.hsn.clone(), tap.gst_history.len()), (None, 0));
    let nut = item(&b, "Nut");
    assert_eq!(nut.hsn, Some(Hsn::parse("7318").unwrap()));
    assert_eq!(nut.gst_history, [] as [GstHistory; 0]);
}

#[test]
fn a_bad_gst_value_is_an_exception_on_its_own_row_and_the_rest_go_in() {
    let (dir, mut api) = setup();
    // derived: row 1 is the header, so the data rows are 2 to 12; only row 2 is good.
    let body = format!(
        "{HEAD}\
Good,pcs,2523,Taxable,18,01-04-2026,No\n\
No Rate,pcs,2523,Taxable,,01-04-2026,No\n\
Bad Rate,pcs,2523,Taxable,eighteen,01-04-2026,No\n\
Rate On Exempt,pcs,,Exempt,5,01-04-2026,No\n\
No Date,pcs,2523,Taxable,18,,No\n\
Bad Date,pcs,2523,Taxable,18,31-02-2026,No\n\
Bad HSN,pcs,99,Taxable,18,01-04-2026,No\n\
No Taxability,pcs,,,18,,\n\
Bad Flag,pcs,,Taxable,18,01-04-2026,Maybe\n\
Blank Flag,pcs,,Taxable,18,01-04-2026,\n\
Bad Taxability,pcs,,Sometimes,,01-04-2026,No\n"
    );
    let file = write(dir.path(), "g.csv", &body);
    let s = ok(api.import_sheet(&template(), &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let rows: Vec<u32> = s.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, vec![3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    // derived: row 6 names the Applicable from cell, row 4's reason names the rate.
    assert!(s.exceptions[3].reason.contains("Applicable from"));
    assert!(s.exceptions[0].reason.contains("rate"));
    let b = ok(api.books());
    assert!(b.masters.stock_items.values().any(|i| i.name == "Good"));
    assert!(!b.masters.stock_items.values().any(|i| i.name == "No Date"));
}

#[test]
fn a_template_saved_before_the_gst_columns_still_loads_and_imports() {
    let old = r#"{"name":"Old items","sheet":null,"header_row":1,"mapping":{"StockItems":{
        "name":{"Header":"Item"},"under":null,"unit":{"Header":"Unit"},
        "opening_qty":null,"opening_rate":null,"godown":null}}}"#;
    let t: MappingTemplate = serde_json::from_str(old).unwrap();
    // derived: the old JSON has none of the five GST keys, so each loads as no column.
    match &t.mapping {
        SheetMapping::StockItems(c) => assert_eq!(
            (
                &c.hsn,
                &c.taxability,
                &c.gst_rate,
                &c.applicable_from,
                &c.reverse_charge
            ),
            (&None, &None, &None, &None, &None)
        ),
        SheetMapping::Masters(_)
        | SheetMapping::Transactions(_)
        | SheetMapping::Groups(_)
        | SheetMapping::Inventory(_) => panic!("{:?}", t.mapping),
    }
    let (dir, mut api) = setup();
    let file = write(dir.path(), "o.csv", "Item,Unit\nPlain,pcs\n");
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let plain = item(&ok(api.books()), "Plain");
    assert!(plain.hsn.is_none() && plain.gst_history.is_empty());
}

#[test]
fn the_preview_lists_the_gst_values_a_row_would_set_only_when_mapped() {
    let (dir, api) = setup();
    let body = format!(
        "{HEAD}\
Cement,pcs,2523,Taxable,18,01-04-2026,No\n\
Bad,pcs,2523,Taxable,,01-04-2026,No\n\
Tap,pcs,,,,,\n"
    );
    let file = write(dir.path(), "p.csv", &body);
    let plan = ok(api.preview_sheet_import(&template(), &file));
    let heads = template().mapping.shown_fields();
    // derived: five of the shown fields as before, then the five GST ones.
    assert_eq!(heads.len(), 10);
    assert_eq!(
        heads[5..],
        [
            "Taxability",
            "GST rate",
            "HSN/SAC",
            "Applicable from",
            "Reverse charge"
        ]
    );
    let cells: Vec<Vec<&str>> = plan
        .rows
        .iter()
        .map(|r| r.cells.iter().map(String::as_str).collect())
        .collect();
    // derived: Cement is ready (Taxable, 18%, 2523, 2026-04-01, No); Bad is an exception so its
    // GST cells are blank; Tap sets nothing, so its GST cells are blank too.
    assert_eq!(
        cells,
        vec![
            vec![
                "Cement",
                "",
                "pcs",
                "",
                "",
                "Taxable",
                "18%",
                "2523",
                "2026-04-01",
                "No"
            ],
            vec!["Bad", "", "pcs", "", "", "", "", "", "", ""],
            vec!["Tap", "", "pcs", "", "", "", "", "", "", ""],
        ]
    );
    // A template without GST columns lists the five fields it always listed.
    let mut without_gst = template();
    if let SheetMapping::StockItems(c) = &mut without_gst.mapping {
        c.hsn = None;
        c.taxability = None;
        c.gst_rate = None;
        c.applicable_from = None;
        c.reverse_charge = None;
    }
    assert_eq!(without_gst.mapping.shown_fields().len(), 5);
    let plan = ok(api.preview_sheet_import(&without_gst, &file));
    assert!(plan.rows.iter().all(|r| r.cells.len() == 5));
}

/// An item invoice dated 5 Oct 2026 for `qty` of `item` worth `amount` paise, sold to the buyer
/// in the company's own State.
fn item_sale(item: StockItemId, unit: UnitId, qty: i64, amount: i64) -> Voucher {
    let vtype: VoucherTypeId = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(1),
        type_id: vtype,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(BUYER),
        place_of_supply: Some(state(29)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: vec![InventoryLine {
            refs: ledgerly_model::LineRefs::default(),
            item,
            qty: Qty(Decimal::new(qty, 0)),
            unit,
            rate: Rate(Decimal::new(amount, 2) / Decimal::new(qty, 0)),
            discount_percent: None,
            amount: Paise::new(amount),
            ledger: Some(SALES),
            godowns: vec![GodownAllocation {
                godown: GodownId(1),
                batch: None,
                qty: Qty(Decimal::new(qty, 0)),
                amount: Paise::new(amount),
            }],
        }]
        .into(),
        gst: None,
        tally: None,
    }
}

fn entry(ledger: LedgerId, paise: i64) -> (LedgerId, i64) {
    (ledger, paise)
}

#[test]
fn an_invoice_with_imported_items_is_taxed_at_each_items_rate_on_the_voucher_date() {
    let (dir, mut api) = setup();
    let body = format!(
        "{HEAD}\
Cement,pcs,2523,Taxable,18,01-04-2026,No\n\
Pipes,pcs,3917,Taxable,5,01-10-2026,No\n"
    );
    let file = write(dir.path(), "i.csv", &body);
    assert_eq!(ok(api.import_sheet(&template(), &file)).created, 2);
    let b = ok(api.books());
    let unit = b
        .masters
        .units
        .values()
        .find(|u| u.symbol == "pcs")
        .unwrap()
        .id;
    // derived: Cement, 10 pcs for Rs 10,000.00 (1,000,000 paise) at 18% from 1 Apr 2026: tax
    // 180,000 paise inside the State, CGST 90,000 and SGST 90,000; the buyer owes 1,180,000.
    let cement = ok(api.invoice_gst(&item_sale(item(&b, "Cement").id, unit, 10, 1_000_000)));
    assert_eq!(cement.invoice_total, Paise::new(1_180_000));
    let heads: Vec<(LedgerId, i64)> = cement
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.amount.get()))
        .collect();
    assert_eq!(
        heads,
        vec![
            entry(BUYER, 1_180_000),
            entry(SALES, 1_000_000),
            entry(CGST, 90_000),
            entry(SGST, 90_000)
        ]
    );
    // derived: Pipes, 10 pcs for Rs 2,000.00 (200,000 paise) at 5% from 1 Oct 2026, so the
    // entry applies on 5 Oct: tax 10,000 paise, CGST 5,000 and SGST 5,000; total 210,000.
    let pipes = ok(api.invoice_gst(&item_sale(item(&b, "Pipes").id, unit, 10, 200_000)));
    assert_eq!(pipes.invoice_total, Paise::new(210_000));
    let heads: Vec<(LedgerId, i64)> = pipes
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.amount.get()))
        .collect();
    assert_eq!(
        heads,
        vec![
            entry(BUYER, 210_000),
            entry(SALES, 200_000),
            entry(CGST, 5_000),
            entry(SGST, 5_000)
        ]
    );
}
