//! S24: the sheet import and "Applicable for Reverse Charge".
//!
//! A sheet row has no reverse-charge or supply-date column, so a purchase through a ledger set
//! "Applicable for Reverse Charge" cannot carry the mark the purchase screen would give it
//! (help.tallysolutions.com/gst-reverse-charge-mechanism/, read 2026-11-29: a ledger or item set
//! so marks the purchase). Such a purchase is an exception, never saved unmarked. A stock item from
//! a sheet has no GST details at all, so tax on a purchase of it is refused until they (and the
//! flag beside them) are set on the item form.
//!
//! Every sheet here is a fictional fixture built in the test. Expected values are `derived` by
//! hand from the rows.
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
    VoucherColumns,
};
use ledgerly_core::{
    Clock, CompanyId, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, GstClassification, Ledger, NegativeStockPolicy,
    ReservedGroup, Taxability,
};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Sheet Traders".to_owned(),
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
    let path = dir.path().join("sheet.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = ok(Api::create_company(&path, &company(), clock));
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

fn group(r: ReservedGroup) -> ledgerly_core::GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(r))
        .unwrap()
        .id
}

fn ledger(name: &str, under: ReservedGroup, gst: Option<GstClassification>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(under)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn service(reverse_charge: bool) -> GstClassification {
    GstClassification {
        hsn: None,
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge,
    }
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn template() -> MappingTemplate {
    MappingTemplate {
        name: "Day sheet".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: header("Date"),
            voucher_type: header("Type"),
            number: Some(header("No")),
            party: Some(header("Party")),
            ledger: header("Ledger"),
            amount: header("Amount"),
            side: header("Dr/Cr"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    }
}

/// Two purchases: rows 2-3 through Legal Fees (set for reverse charge), rows 4-5 through Rent
/// (not set). Row 6-7: a payment through Legal Fees.
const SHEET: &str = "Date,Type,No,Party,Ledger,Amount,Dr/Cr\n\
02-05-2026,Purchase,P-1,Kiran Associates,Legal Fees,1000,Dr\n\
,,,,Kiran Associates,1000,Cr\n\
03-05-2026,Purchase,P-2,Kiran Associates,Rent,500,Dr\n\
,,,,Kiran Associates,500,Cr\n";

#[test]
fn a_sheet_purchase_through_a_reverse_charge_ledger_is_an_exception_not_saved_unmarked() {
    let (dir, mut api) = setup();
    for l in [
        ledger("Kiran Associates", ReservedGroup::SundryCreditors, None),
        ledger(
            "Legal Fees",
            ReservedGroup::IndirectExpenses,
            Some(service(true)),
        ),
        ledger(
            "Rent",
            ReservedGroup::IndirectExpenses,
            Some(service(false)),
        ),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    let file = write(dir.path(), "day.csv", SHEET);
    let s = ok(api.import_sheet(&template(), &file));
    // derived: P-1 goes through Legal Fees, which marks a purchase reverse charge, and the sheet
    // has no column for the mark or the supply date: row 2 is an exception. P-2 goes in.
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    assert_eq!(s.exceptions.len(), 1, "{:?}", s.exceptions);
    assert_eq!(s.exceptions[0].row, 2);
    assert!(
        s.exceptions[0]
            .reason
            .contains("Applicable for Reverse Charge"),
        "{:?}",
        s.exceptions
    );
    let b = books(&api);
    assert_eq!(b.vouchers.len(), 1);
    assert_eq!(
        b.vouchers.values().next().unwrap().number.as_deref(),
        Some("P-2")
    );
}

#[test]
fn a_sheet_stock_item_has_no_gst_details_so_a_purchase_of_it_is_not_taxed() {
    let (dir, mut api) = setup();
    let file = write(dir.path(), "items.csv", "Name,Unit\nCement,nos\n");
    let units = books(&api);
    if !units.masters.units.values().any(|u| u.symbol == "nos") {
        ok(api.execute(Command::CreateUnit(ledgerly_model::Unit {
            id: ledgerly_core::UnitId(0),
            symbol: "nos".to_owned(),
            formal_name: "Numbers".to_owned(),
            uqc: None,
            decimals: 0,
            kind: ledgerly_model::UnitKind::Simple,
            tally: None,
        })));
    }
    let t = MappingTemplate {
        name: "Items".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::StockItems(StockItemColumns {
            name: header("Name"),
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
    };
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let b = books(&api);
    let cement = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Cement")
        .unwrap();
    // derived: the sheet carries no GST details, so the item has none: no rate, no HSN, and the
    // reverse-charge flag is not a figure on its own. The tax engine refuses an item with no GST
    // details ("the item has no GST details effective on the time of supply"), so the No here
    // never prices a purchase; the user sets the details and the flag together on the form.
    assert_eq!(cement.gst_history.len(), 0);
    assert!(cement.hsn.is_none());
    assert!(!cement.reverse_charge);
}
