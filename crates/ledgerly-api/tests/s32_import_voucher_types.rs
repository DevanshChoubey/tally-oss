//! Round s32: a masters file's voucher types are created in the open company, so a transactions
//! file naming them imports.
//!
//! Provenance (`derived`). The files are fictional, hand-built fixtures in the import form of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27), which lists Voucher Type among
//! the accounting masters. A voucher type inherits its behaviour from the type it is made from
//! (<https://help.tallysolutions.com/voucher-types-tally/>, read 2026-12-06: Create Master, Voucher
//! Type, "Select type of voucher"); the `PARENT` names that type, the rule the live pull already
//! reads (`ledgerly-tally-bridge/src/mapping.rs`, Voucher types). Numbering is not read from the
//! file: the new type numbers by hand and keeps each voucher's number, as the live pull does.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, NegativeStockPolicy,
    NumberingMethod,
};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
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

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    // A company as the setup screen makes it, with its predefined Cash ledger (S22 round 2).
    let api = match Api::create_company(&dir.path().join("company.ledgerly"), &company(), clock())
        .unwrap()
    {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    (dir, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

fn envelope(messages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA>{messages}</REQUESTDATA></IMPORTDATA></BODY>\
         </ENVELOPE>"
    )
}

fn msg(inner: &str) -> String {
    format!("<TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{inner}</TALLYMESSAGE>")
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("books unsupported: {u:?}"),
    }
}

fn import(api: &mut Api, what: XmlImport, path: &Path) -> FileImportSummary {
    match api.import_tally_xml_file(what, path).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("import unsupported: {u:?}"),
    }
}

fn counts(s: &FileImportSummary) -> [usize; 5] {
    [s.created, s.altered, s.combined, s.ignored, s.errors]
}

fn masters_file() -> String {
    envelope(&[
        msg("<LEDGER NAME=\"Kumar Textiles\" ACTION=\"Create\"><NAME>Kumar Textiles</NAME><PARENT>Sundry Debtors</PARENT></LEDGER>"),
        msg("<LEDGER NAME=\"Counter Sales\" ACTION=\"Create\"><NAME>Counter Sales</NAME><PARENT>Sales Accounts</PARENT></LEDGER>"),
        msg("<VOUCHERTYPE NAME=\"Shop Sales\" ACTION=\"Create\"><NAME>Shop Sales</NAME><PARENT>Sales</PARENT></VOUCHERTYPE>"),
        msg("<VOUCHERTYPE NAME=\"Odd Type\" ACTION=\"Create\"><NAME>Odd Type</NAME><PARENT>Attendance</PARENT></VOUCHERTYPE>"),
        msg("<VOUCHERTYPE NAME=\"Sales\" ACTION=\"Create\"><NAME>Sales</NAME><PARENT>Sales</PARENT></VOUCHERTYPE>"),
    ]
    .concat())
}

fn vouchers_file() -> String {
    envelope(&msg(
        "<VOUCHER VCHTYPE=\"Shop Sales\" ACTION=\"Create\"><DATE>20261007</DATE><VOUCHERTYPENAME>Shop Sales</VOUCHERTYPENAME><VOUCHERNUMBER>SS-1</VOUCHERNUMBER><PARTYLEDGERNAME>Kumar Textiles</PARTYLEDGERNAME>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Kumar Textiles</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-20.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Counter Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>20.00</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER>",
    ))
}

#[test]
fn a_voucher_type_named_in_a_masters_file_is_created_from_its_parent() {
    let (dir, mut api) = setup();
    let path = write(dir.path(), "masters.xml", &masters_file());
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &path,
    );
    // Created: two ledgers and Shop Sales; ignored: Sales (the company has it); one exception:
    // Odd Type, whose parent is not a voucher type this build has.
    assert_eq!(counts(&s), [3, 0, 0, 1, 1], "{s}");
    assert!(s.exceptions[0].reason.contains("Attendance"), "{s}");
    let b = books(&api);
    let shop = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Shop Sales")
        .expect("Shop Sales was created");
    assert_eq!(shop.base, BaseVoucherKind::Sales);
    assert_eq!(shop.numbering.method, NumberingMethod::Manual);
    assert!(shop.active);
    assert_eq!(
        b.masters
            .voucher_types
            .values()
            .filter(|t| t.name == "Sales")
            .count(),
        1,
        "the company's own Sales is kept, not doubled"
    );
}

#[test]
fn a_transactions_file_of_a_created_type_then_imports_with_its_number() {
    let (dir, mut api) = setup();
    let masters = write(dir.path(), "masters.xml", &masters_file());
    import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &masters,
    );
    let vouchers = write(dir.path(), "vouchers.xml", &vouchers_file());
    let s = import(&mut api, XmlImport::default_transactions(), &vouchers);
    assert_eq!(counts(&s), [1, 0, 0, 0, 0], "{s}");
    let b = books(&api);
    let v = b.vouchers.values().next().unwrap();
    assert_eq!(v.number.as_deref(), Some("SS-1"));
    assert_eq!(b.masters.voucher_types[&v.type_id].name, "Shop Sales");
}

#[test]
fn importing_the_masters_file_again_ignores_the_type_it_made() {
    let (dir, mut api) = setup();
    let path = write(dir.path(), "masters.xml", &masters_file());
    let what = XmlImport::Masters(MasterBehaviour::IgnoreDuplicates);
    import(&mut api, what, &path);
    let again = import(&mut api, what, &path);
    assert_eq!(again.created, 0, "{again}");
    assert_eq!(
        books(&api)
            .masters
            .voucher_types
            .values()
            .filter(|t| t.name == "Shop Sales")
            .count(),
        1
    );
}
