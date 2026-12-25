//! S23: the spreadsheet import beyond ledgers and accounting vouchers: any worksheet of a workbook,
//! account groups, stock items and inventory vouchers (gap report blocker 7, CA workflow).
//!
//! Provenance. Behaviour is modelled on the public help, read 2026-11-28:
//! - <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>: a
//!   template is altered by choosing the worksheet ("Select the Worksheet Name"), and deleted
//!   with Alt+D;
//! - <https://help.tallysolutions.com/import-data-using-any-excel-file/>: the masters a row
//!   depends on (the parent group, the units of measurement) must already exist.
//!
//! Every sheet is a fictional fixture built in the test. Expected values are `derived` by hand
//! from the rows: 10 pcs at 12.50 is 125.00, 12,500 paise.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, GroupColumns, InventoryColumns, MappingTemplate, SheetColumn,
    SheetMapping, StockItemColumns,
};
use ledgerly_core::{Clock, CompanyId, Decimal, Outcome, Paise, Qty, Rate, StateCode, UnitId};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, NegativeStockPolicy, StockGroup, Unit, UnitKind,
};

use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Sheet Stores".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stores.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = ok(Api::create_company(&path, &company(), clock));
    ok(api.execute(Command::CreateUnit(Unit {
        id: UnitId(0),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    })));
    ok(api.execute(Command::CreateStockGroup(StockGroup {
        id: ledgerly_core::StockGroupId(0),
        name: "Pipes".to_owned(),
        parent: None,
        ineligible_itc: None,
        tally: None,
    })));
    (dir, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn template(name: &str, mapping: SheetMapping) -> MappingTemplate {
    MappingTemplate {
        name: name.to_owned(),
        sheet: None,
        header_row: 1,
        mapping,
    }
}

#[test]
fn the_worksheets_of_a_workbook_are_listed_and_a_named_one_is_read() {
    let (dir, mut api) = setup();
    let file = dir.path().join("book.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let first = wb.add_worksheet();
    first.set_name("Notes").unwrap();
    first.write_string(0, 0, "nothing to import here").unwrap();
    let second = wb.add_worksheet();
    second.set_name("Groups").unwrap();
    second.write_string(0, 0, "Name").unwrap();
    second.write_string(0, 1, "Under").unwrap();
    second.write_string(1, 0, "Branch West").unwrap();
    second.write_string(1, 1, "Sundry Debtors").unwrap();
    wb.save(&file).unwrap();
    assert_eq!(
        ledgerly_api::sheet_names(&file).unwrap(),
        ["Notes", "Groups"]
    );
    let csv = write(dir.path(), "one.csv", "Name\n");
    assert_eq!(
        ledgerly_api::sheet_names(&csv).unwrap(),
        Vec::<String>::new()
    );
    let mut t = template(
        "Groups",
        SheetMapping::Groups(GroupColumns {
            name: header("Name"),
            under: header("Under"),
        }),
    );
    t.sheet = Some("Groups".to_owned());
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    assert!(
        books(&api)
            .masters
            .groups
            .values()
            .any(|g| g.name == "Branch West")
    );
}

#[test]
fn groups_come_in_under_existing_or_earlier_rows_and_each_bad_row_is_listed() {
    let (dir, mut api) = setup();
    // Row 3 is under row 2's group; row 4's parent does not exist; row 5 asks for a primary group,
    // which needs a nature a sheet does not give; row 6 repeats row 2.
    let file = write(
        dir.path(),
        "groups.csv",
        "Name,Under\n\
         Branch West,Sundry Debtors\n\
         Branch West Pune,Branch West\n\
         Lost Group,No Such Group\n\
         Top Group,Primary\n\
         Branch West,Sundry Debtors\n",
    );
    let t = template(
        "Groups",
        SheetMapping::Groups(GroupColumns {
            name: header("Name"),
            under: header("Under"),
        }),
    );
    let plan = ok(api.preview_sheet_import(&t, &file));
    assert_eq!(plan.groups.len(), 2);
    let rows: Vec<u32> = plan.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, [4, 5, 6]);
    assert!(plan.exceptions[0].reason.contains("No Such Group"));

    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 2, "{:?}", s.exceptions);
    let b = books(&api);
    let west = b
        .masters
        .groups
        .values()
        .find(|g| g.name == "Branch West")
        .unwrap();
    let pune = b
        .masters
        .groups
        .values()
        .find(|g| g.name == "Branch West Pune")
        .unwrap();
    assert_eq!(pune.parent, Some(west.id));
}

#[test]
fn stock_items_come_in_with_their_unit_group_and_opening_stock() {
    let (dir, mut api) = setup();
    // Row 2: under Pipes, 100 pcs at 12.50. Row 3: no group (Primary), no opening. Row 4: a unit
    // the books do not have. Row 5: a stock group the books do not have. Row 6: a part piece of a
    // unit with no decimals.
    let file = write(
        dir.path(),
        "items.csv",
        "Item,Group,Unit,Qty,Rate\n\
         Drip pipe 16mm,Pipes,pcs,100,12.50\n\
         Tap connector,,pcs,,\n\
         Filter disc,,box,,\n\
         Lateral 12mm,Laterals,pcs,,\n\
         Elbow 16mm,Pipes,pcs,2.5,4\n",
    );
    let t = template(
        "Items",
        SheetMapping::StockItems(StockItemColumns {
            name: header("Item"),
            under: Some(header("Group")),
            unit: header("Unit"),
            opening_qty: Some(header("Qty")),
            opening_rate: Some(header("Rate")),
            godown: None,
            hsn: None,
            taxability: None,
            gst_rate: None,
            applicable_from: None,
            reverse_charge: None,
        }),
    );
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 2, "{:?}", s.exceptions);
    let rows: Vec<u32> = s.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, [4, 5, 6]);
    assert!(s.exceptions[0].reason.contains("box"));
    assert!(s.exceptions[1].reason.contains("Laterals"));
    let b = books(&api);
    let pipe = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Drip pipe 16mm")
        .unwrap();
    let pipes = b
        .masters
        .stock_groups
        .values()
        .find(|g| g.name == "Pipes")
        .unwrap();
    assert_eq!(pipe.group, Some(pipes.id));
    assert_eq!(pipe.opening.len(), 1);
    assert_eq!(pipe.opening[0].qty, Qty(Decimal::new(100, 0)));
    assert_eq!(pipe.opening[0].rate, Rate(Decimal::new(1250, 2)));
    let tap = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Tap connector")
        .unwrap();
    assert_eq!(tap.group, None);
    assert!(tap.opening.is_empty(), "{:?}", tap.opening);
}

fn add_items(api: &mut Api, dir: &Path) {
    let file = write(
        dir,
        "items.csv",
        "Item,Unit\nDrip pipe 16mm,pcs\nTap connector,pcs\n",
    );
    let t = template(
        "Items",
        SheetMapping::StockItems(StockItemColumns {
            name: header("Item"),
            under: None,
            unit: header("Unit"),
            opening_qty: None,
            opening_rate: None,
            godown: None,
            hsn: None,
            taxability: None,
            gst_rate: None,
            applicable_from: None,
            reverse_charge: None,
        }),
    );
    assert_eq!(ok(api.import_sheet(&t, &file)).created, 2);
}

#[test]
fn inventory_vouchers_come_in_line_by_line_and_a_stock_journal_is_an_exception() {
    let (dir, mut api) = setup();
    add_items(&mut api, dir.path());
    // Rows 2-3: one Delivery Note of two lines (10 pcs at 12.50 is 125.00; 4 pcs at 3.25 is
    // 13.00). Row 4: a Receipt Note whose Amount column disagrees with 5 x 2.00. Row 5: a Stock
    // Journal, whose sides a sheet row does not carry. Row 6: an item the books
    // do not have.
    let file = write(
        dir.path(),
        "stock.csv",
        "Date,Type,Item,Qty,Rate,Amount\n\
         02-05-2026,Delivery Note,Drip pipe 16mm,10,12.50,125.00\n\
         ,,Tap connector,4,3.25,\n\
         03-05-2026,Receipt Note,Tap connector,5,2.00,11.00\n\
         04-05-2026,Stock Journal,Tap connector,1,2.00,\n\
         05-05-2026,Receipt Note,Gate valve,1,90,\n",
    );
    let t = template(
        "Stock moves",
        SheetMapping::Inventory(InventoryColumns {
            date: header("Date"),
            voucher_type: header("Type"),
            number: None,
            party: None,
            item: header("Item"),
            quantity: header("Qty"),
            rate: header("Rate"),
            amount: Some(header("Amount")),
            godown: None,
            narration: None,
            side: None,
        }),
    );
    let plan = ok(api.preview_sheet_import(&t, &file));
    assert_eq!(plan.vouchers.len(), 1);
    let rows: Vec<u32> = plan.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, [4, 5, 6]);
    assert!(plan.exceptions[0].reason.contains("11.00"));
    assert!(plan.exceptions[1].reason.contains("Stock Journal"));
    assert!(plan.exceptions[2].reason.contains("Gate valve"));

    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let b = books(&api);
    let v = b.vouchers.values().next().unwrap();
    assert_eq!(v.date, date!(2026 - 05 - 02));
    assert_eq!(v.inventory_lines.len(), 2);
    assert_eq!(v.inventory_lines[0].amount, Paise::new(12_500));
    assert_eq!(v.inventory_lines[0].qty, Qty(Decimal::new(10, 0)));
    assert_eq!(v.inventory_lines[1].amount, Paise::new(1_300));
}

#[test]
fn a_template_is_deleted_by_name() {
    let (_dir, mut api) = setup();
    let t = template(
        "Groups",
        SheetMapping::Groups(GroupColumns {
            name: header("Name"),
            under: header("Under"),
        }),
    );
    ok(api.save_mapping_template(&t));
    assert_eq!(ok(api.mapping_templates()), [t]);
    ok(api.delete_mapping_template("Groups"));
    let left = ok(api.mapping_templates());
    assert!(left.is_empty(), "{left:?}");
}
