//! S23: importing from an XML file: masters and transactions beyond groups and ledgers, and the
//! predefined Profit & Loss A/c found when the file renames it.
//!
//! Provenance. Every file here is a fictional, hand-built fixture in the import form of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27); none was captured from the
//! other program, so nothing is `observed` unless a test says so. Expected values are `derived`,
//! with the working in each test:
//! - the three choices for a master that exists (Combine Opening Balance, Ignore Duplicates,
//!   Modify with New Data) are from <https://help.tallysolutions.com/import-data-faq/>;
//! - a master's `OPENINGBALANCE` is negative for a debit (the bridge's derived convention);
//! - the reserved name of a master is the `RESERVEDNAME` attribute an export writes on it
//!   (`<LEDGER NAME="Profit &amp; Loss A/c" RESERVEDNAME="Profit &amp; Loss A/c">`, observed in a
//!   third-party capture: <https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//!   read 2026-11-27).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, Command, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Outcome, Paise, SignedAmount, StateCode};
use ledgerly_model::{Address, Books, Company, EntityKind, Features, NegativeStockPolicy};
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

fn profit_and_loss(api: &Api) -> ledgerly_model::Ledger {
    books(api)
        .masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ledgerly_model::ReservedLedger::ProfitAndLoss))
        .unwrap()
        .clone()
}

const RENAMED_PL: &str = "<LEDGER NAME=\"Profit and Loss\" RESERVEDNAME=\"Profit &amp; Loss A/c\" \
     ACTION=\"Create\"><NAME>Profit and Loss</NAME><PARENT/>\
     <OPENINGBALANCE>-500.00</OPENINGBALANCE></LEDGER>";

#[test]
fn a_renamed_profit_and_loss_ledger_in_the_file_is_the_predefined_one() {
    let (dir, mut api) = setup();
    let path = write(dir.path(), "pl.xml", &envelope(&msg(RENAMED_PL)));
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &path,
    );
    // derived: the file's ledger is the company's Profit & Loss A/c (its reserved name), which
    // exists, so Ignore Duplicates keeps it: ignored 1, no exception.
    assert_eq!(counts(&s), [0, 0, 0, 1, 0], "{s}");
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &path,
    );
    // derived: Modify with New Data takes the file's name and opening: -500.00 is Rs 500 Dr.
    assert_eq!(counts(&s), [0, 1, 0, 0, 0], "{s}");
    let pl = profit_and_loss(&api);
    assert_eq!(pl.name, "Profit and Loss");
    assert_eq!(pl.group, None);
    assert_eq!(pl.opening, SignedAmount::dr(Paise::new(50_000)));
}

#[test]
fn a_profit_and_loss_ledger_with_its_guid_is_the_predefined_one() {
    let (dir, mut api) = setup();
    let mut pl = profit_and_loss(&api);
    pl.tally = Some(ledgerly_core::TallyRef {
        guid: "guid-pl-1".to_owned(),
        alter_id: Some(1),
    });
    api.execute(Command::AlterLedger(pl)).unwrap();
    let file = envelope(&msg(
        "<LEDGER NAME=\"P and L\" ACTION=\"Create\"><GUID>guid-pl-1</GUID><NAME>P and L</NAME>\
         <PARENT/><OPENINGBALANCE>250.00</OPENINGBALANCE></LEDGER>",
    ));
    let path = write(dir.path(), "pl.xml", &file);
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &path,
    );
    // derived: the GUID is the Profit & Loss A/c's own, so it is altered; 250.00 is Rs 250 Cr.
    assert_eq!(counts(&s), [0, 1, 0, 0, 0], "{s}");
    let pl = profit_and_loss(&api);
    assert_eq!(pl.name, "P and L");
    assert_eq!(pl.opening, SignedAmount::cr(Paise::new(25_000)));
}
