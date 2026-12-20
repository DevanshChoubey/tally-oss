//! Round s74: a UIN in a party's number field of an XML masters file is kept as the party's UIN.
//!
//! Provenance. The file is a fictional, hand-built fixture in the import form of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27). The product's own field is
//! named "GSTIN/UIN" (<https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-creating-party-ledgers-for-gst-tally/>,
//! read 2026-12-20), which the file's `PARTYGSTIN` carries. The UIN is made up to GSTN's
//! `22YYAAA99999UN*` (see `ledgerly_core::Uin`) layout (registration FAQ section 2.2 MF-15, read 2026-12-20). Whether the
//! product writes a UIN holder's registration type as Regular is not known: the import takes the
//! number's own layout as the answer and says so.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Gstin, Outcome, StateCode, Uin};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, NegativeStockPolicy, RegistrationType,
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
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2016 - 04 - 01),
        books_begin: date!(2016 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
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
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{messages}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    )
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

fn imported_party(registration: &str, number: &str) -> ledgerly_model::PartyDetails {
    let (dir, mut api) = setup();
    let masters = format!(
        "<LEDGER Action=\"Create\"><NAME>Fictional Mission</NAME><PARENT>Sundry Debtors</PARENT>\
         <LEDSTATENAME>Maharashtra</LEDSTATENAME><COUNTRYNAME>India</COUNTRYNAME>\
         <GSTREGISTRATIONTYPE>{registration}</GSTREGISTRATIONTYPE>\
         <PARTYGSTIN>{number}</PARTYGSTIN></LEDGER>"
    );
    let path = write(dir.path(), "masters.xml", &envelope(&masters));
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &path,
    );
    assert_eq!(counts(&s), [1, 0, 0, 0, 0], "{s}");
    let b = books(&api);
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == "Fictional Mission")
        .unwrap()
        .party
        .clone()
        .unwrap()
}

#[test]
fn a_uin_in_the_number_field_is_kept_as_the_parties_uin() {
    // derived: 2724XYZ00123UN2 is not a GSTIN (no PAN shape) but has the UIN layout, so the party
    // is a UIN holder holding that UIN and no GSTIN, whichever registration type the file names.
    for registration in ["Regular", "Unregistered"] {
        let p = imported_party(registration, "2724XYZ00123UN2");
        assert_eq!(p.registration, RegistrationType::Uin, "{registration}");
        assert_eq!(p.uin.as_ref().map(Uin::as_str), Some("2724XYZ00123UN2"));
        assert_eq!(p.gstin, None);
    }
}

#[test]
fn a_gstin_in_the_number_field_is_still_a_gstin() {
    let p = imported_party("Regular", "29ABCDE1234F1ZW");
    assert_eq!(p.registration, RegistrationType::Regular);
    assert_eq!(p.gstin, Gstin::parse("29ABCDE1234F1ZW").ok());
    assert_eq!(p.uin, None);
}
