//! Round s80: a ledger row of a sheet can carry its GST details.
//!
//! Sources, read 2026-12-20: the product's help pages on mapping templates
//! (<https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>) and on
//! importing with any Excel file (<https://help.tallysolutions.com/import-data-using-any-excel-file/>)
//! name only Name and Group Name for an accounting masters template and list no GST column. The
//! GST columns and their values are therefore this program's own choice, and every expected value
//! is `derived` by hand from the cells of the fixture below, never `observed`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, LedgerGstColumns, MappingTemplate, MasterColumns, SheetColumn, SheetMapping,
};
use ledgerly_core::{Clock, CompanyId, Decimal, Hsn, Outcome, Rate, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, GstClassification, Ledger, NatureOfTransaction,
    NegativeStockPolicy, Taxability,
};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Sheet GST Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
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

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = ok(Api::create_company(
        &dir.path().join("sheet.ledgerly"),
        &company(),
        clock,
    ));
    (dir, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn ledger(b: &Books, name: &str) -> Ledger {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("ledger {name}"))
        .clone()
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn template() -> MappingTemplate {
    MappingTemplate {
        name: "Sales ledgers".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Masters(MasterColumns {
            name: header("Name"),
            group: header("Under"),
            opening: None,
            opening_side: None,
            bill_wise: None,
            gst: Some(LedgerGstColumns {
                taxability: header("Taxability"),
                rate: Some(header("Rate")),
                hsn: Some(header("HSN")),
                nature: Some(header("Nature")),
                reverse_charge: Some(header("RCM")),
            }),
        }),
    }
}

const HEAD: &str = "Name,Under,Taxability,Rate,HSN,Nature,RCM\n";

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

#[test]
fn good_rows_carry_their_gst_details_and_a_blank_row_carries_none() {
    let (dir, mut api) = setup();
    let body = format!(
        "{HEAD}\
Export Sales,Sales Accounts,Taxable,18,9983,Exports - LUT/Bond,No\n\
Hire Charges,Indirect Expenses,Taxable,12.5,998314,,Yes\n\
Exempt Sales,Sales Accounts,Exempt,,,,No\n\
Plain Sales,Sales Accounts,,,,,\n"
    );
    let file = write(dir.path(), "g.csv", &body);
    let s = ok(api.import_sheet(&template(), &file));
    assert_eq!(
        (s.created, s.exceptions.len()),
        (4, 0),
        "{:?}",
        s.exceptions
    );
    let b = ok(api.books());
    // derived: each cell is read as written; a dash may be a hyphen; Yes is true.
    assert_eq!(
        ledger(&b, "Export Sales").gst,
        Some(GstClassification {
            hsn: Some(Hsn::parse("9983").unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(rate("18")),
            nature: Some(NatureOfTransaction::ExportsLutBond),
            reverse_charge: false,
        })
    );
    let rent = ledger(&b, "Hire Charges").gst.unwrap();
    assert_eq!(rent.rate_percent, Some(rate("12.5")));
    assert!(rent.reverse_charge);
    assert_eq!(rent.nature, None);
    let exempt = ledger(&b, "Exempt Sales").gst.unwrap();
    assert_eq!(
        (exempt.taxability, exempt.rate_percent),
        (Taxability::Exempt, None)
    );
    assert_eq!(ledger(&b, "Plain Sales").gst, None);
}

#[test]
fn a_bad_gst_value_is_an_exception_on_its_row_and_the_rest_go_in() {
    let (dir, mut api) = setup();
    // derived: row 1 is the header, so the rows below are 2 to 9.
    let body = format!(
        "{HEAD}\
Good,Sales Accounts,Taxable,18,9983,,No\n\
No Rate,Sales Accounts,Taxable,,9983,,No\n\
Bad Rate,Sales Accounts,Taxable,eighteen,9983,,No\n\
Big Rate,Sales Accounts,Taxable,180,9983,,No\n\
Rate On Exempt,Sales Accounts,Exempt,5,,,No\n\
Bad HSN,Sales Accounts,Taxable,18,99,,No\n\
Bad Nature,Sales Accounts,Taxable,18,,Moon,No\n\
Bad Flag,Sales Accounts,Taxable,18,,,Maybe\n\
No Taxability,Sales Accounts,,18,,,\n\
Blank Flag,Sales Accounts,Taxable,18,,,\n\
Bad Taxability,Sales Accounts,Sometimes,,,,No\n"
    );
    let file = write(dir.path(), "g.csv", &body);
    let s = ok(api.import_sheet(&template(), &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let rows: Vec<u32> = s.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, vec![3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    let b = ok(api.books());
    assert!(b.masters.ledgers.values().any(|l| l.name == "Good"));
    assert!(!b.masters.ledgers.values().any(|l| l.name == "No Rate"));
}

#[test]
fn a_template_saved_before_the_gst_columns_still_loads_and_imports() {
    let old = r#"{"name":"Party list","sheet":null,"header_row":1,"mapping":{"Masters":{
        "name":{"Header":"Name"},"group":{"Header":"Under"},"opening":null,
        "opening_side":null,"bill_wise":null}}}"#;
    let t: MappingTemplate = serde_json::from_str(old).unwrap();
    // derived: the old JSON has no gst key, so it loads as no GST columns.
    match &t.mapping {
        SheetMapping::Masters(c) => assert_eq!(c.gst, None),
        SheetMapping::StockItems(_)
        | SheetMapping::Transactions(_)
        | SheetMapping::Groups(_)
        | SheetMapping::Inventory(_) => panic!("{:?}", t.mapping),
    }
    let (dir, mut api) = setup();
    let file = write(dir.path(), "p.csv", "Name,Under\nPlain,Sales Accounts\n");
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    assert_eq!(ledger(&ok(api.books()), "Plain").gst, None);
}
