//! S86: an imported TDS or TCS duty ledger keeps its type of duty.
//!
//! Sources, read 2026-12-20. `TAXTYPE` takes the display strings `TDS` and `TCS`
//! (`CommonENums.cs` in github.com/Accounting-Companion/TallyConnector). The tags that say what a
//! TDS ledger is for, `TDSRATENAME` (nature of payment) and `ISTDSAPPLICABLE` (an expense ledger
//! TDS applies to), are columns of the Ledger table at
//! <https://cdn.cdata.com/help/HTK/jp/tableau/pg_table-ledger.htm>; their spelling in a file is
//! `pending` an observed capture, and no page read gives a deductee type tag, a "Is TDS
//! Deductable" tag or a nature of goods tag, so none of those is read. Nothing here is `observed`
//! by this project: every file is a hand-made fixture and each expected value is `derived` from
//! the tag and value in the file. The nature and role of a ledger are not imported, so each test
//! that names one checks the note.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, FileImportSummary, ImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{CancelToken, Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Ledger, NegativeStockPolicy, TaxDetails,
    TaxLedgerKind,
};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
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
        Ok(other @ Outcome::Unsupported(_)) => panic!("expected a value, got {other:?}"),
        Err(e) => panic!("expected a value, got {e}"),
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = ok(Api::create_company(
        &dir.path().join("a.ledgerly"),
        &company(),
        clock(),
    ));
    (dir, api)
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

fn ledger(api: &Api, name: &str) -> Ledger {
    books(api)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no ledger {name}"))
        .clone()
}

fn tax_of(api: &Api, name: &str) -> Option<TaxDetails> {
    ledger(api, name).tax
}

fn typed(kind: TaxLedgerKind) -> TaxDetails {
    TaxDetails {
        kind,
        rate_percent: None,
    }
}

fn envelope(messages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{messages}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    )
}

fn import_file(
    api: &mut Api,
    dir: &std::path::Path,
    behaviour: MasterBehaviour,
    body: &str,
) -> FileImportSummary {
    let path: PathBuf = dir.join("masters.xml");
    std::fs::write(&path, envelope(body)).unwrap();
    ok(api.import_tally_xml_file(XmlImport::Masters(behaviour), &path))
}

/// A ledger of the file under `parent`, with the tags given as written (`tags` is raw XML).
fn in_group(name: &str, parent: &str, tags: &str) -> String {
    format!("<LEDGER Action=\"Create\"><NAME>{name}</NAME><PARENT>{parent}</PARENT>{tags}</LEDGER>")
}

fn duty(name: &str, tags: &str) -> String {
    in_group(name, "Duties &amp; Taxes", tags)
}

fn notes(s: &FileImportSummary, name: &str) -> Vec<String> {
    let object = format!("ledger '{name}'");
    s.warnings
        .iter()
        .filter(|n| n.object == object)
        .map(|n| n.note.clone())
        .collect()
}

#[test]
fn each_ledger_kind_of_the_file_import_keeps_what_the_sources_name() {
    let (dir, mut api) = setup();
    let body = format!(
        "{}{}{}",
        duty(
            "TDS Payable",
            "<TAXTYPE>TDS</TAXTYPE><TDSRATENAME>Fees for Professional Services</TDSRATENAME>"
        ),
        duty("TCS Payable", "<TAXTYPE>TCS</TAXTYPE>"),
        in_group(
            "Professional Charges",
            "Indirect Expenses",
            "<ISTDSAPPLICABLE>Yes</ISTDSAPPLICABLE>\
             <TDSRATENAME>Fees for Professional Services</TDSRATENAME>"
        )
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    assert_eq!((s.created, s.errors), (3, 0), "{s}");
    // derived: `TAXTYPE` TDS and TCS are the types of duty; an expense ledger has no type of duty,
    // so it stays without one.
    assert_eq!(tax_of(&api, "TDS Payable"), Some(typed(TaxLedgerKind::Tds)));
    assert_eq!(tax_of(&api, "TCS Payable"), Some(typed(TaxLedgerKind::Tcs)));
    assert_eq!(tax_of(&api, "Professional Charges"), None);
    // The nature and role are not imported, and each note says what to set.
    let tds = notes(&s, "TDS Payable");
    assert!(
        tds.iter()
            .any(|t| t.contains("TDS ledger") && t.contains("'Fees for Professional Services'")),
        "{tds:?}"
    );
    let tcs = notes(&s, "TCS Payable");
    assert!(tcs.iter().any(|t| t.contains("TCS ledger")), "{tcs:?}");
    let expense = notes(&s, "Professional Charges");
    assert!(
        expense
            .iter()
            .any(|t| t.contains("TDS applies") && t.contains("'Fees for Professional Services'")),
        "{expense:?}"
    );
}

#[test]
fn an_unknown_nature_is_named_and_the_type_is_still_imported() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty(
            "TDS Odd",
            "<TAXTYPE>TDS</TAXTYPE><TDSRATENAME>No Such Nature</TDSRATENAME>",
        ),
    );
    // derived: no nature is read from the file, whatever its value, so an unknown one is only
    // named; the type of duty does not depend on it.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "TDS Odd"), Some(typed(TaxLedgerKind::Tds)));
    let n = notes(&s, "TDS Odd");
    assert!(n.iter().any(|t| t.contains("'No Such Nature'")), "{n:?}");
}

#[test]
fn a_type_that_disagrees_with_a_gst_head_stays_plain() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty(
            "TDS Mixed",
            "<TAXTYPE>TDS</TAXTYPE><GSTDUTYHEAD>CGST</GSTDUTYHEAD>",
        ),
    );
    // derived: a head of GST beside a type of TDS says two things, so neither is imported.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "TDS Mixed"), None);
    let n = notes(&s, "TDS Mixed");
    assert!(n.iter().any(|t| t.contains("disagree")), "{n:?}");
}

#[test]
fn a_missing_flag_says_nothing_and_a_rate_on_a_tds_ledger_is_not_kept() {
    let (dir, mut api) = setup();
    let body = format!(
        "{}{}{}",
        in_group(
            "Rent Paid",
            "Indirect Expenses",
            "<TDSRATENAME>Fees for Professional Services</TDSRATENAME>"
        ),
        in_group(
            "Travel",
            "Indirect Expenses",
            "<ISTDSAPPLICABLE>No</ISTDSAPPLICABLE>"
        ),
        duty(
            "TDS Rated",
            "<TAXTYPE>TDS</TAXTYPE><RATEOFTAXCALCULATION>5</RATEOFTAXCALCULATION>"
        )
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    assert_eq!((s.created, s.errors), (3, 0), "{s}");
    // derived: without the flag set to Yes, a nature on its own does not say TDS applies, and
    // `No` says it does not, so neither ledger has a note; a TDS ledger's rate is worked out from
    // its nature, so the 5 in the file is named and not kept.
    assert_eq!(notes(&s, "Rent Paid"), Vec::<String>::new());
    assert_eq!(notes(&s, "Travel"), Vec::<String>::new());
    assert_eq!(tax_of(&api, "TDS Rated"), Some(typed(TaxLedgerKind::Tds)));
    let n = notes(&s, "TDS Rated");
    assert!(n.iter().any(|t| t.contains("'5'")), "{n:?}");
}

#[test]
fn modify_sets_a_missing_type_and_keeps_one_the_books_hold() {
    let (dir, mut api) = setup();
    import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &format!(
            "{}{}",
            duty("TDS A", ""),
            duty("TDS B", "<TAXTYPE>TCS</TAXTYPE>")
        ),
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::ModifyWithNewData,
        &format!(
            "{}{}",
            duty("TDS A", "<TAXTYPE>TDS</TAXTYPE>"),
            duty("TDS B", "<TAXTYPE>TDS</TAXTYPE>")
        ),
    );
    assert_eq!(s.errors, 0, "{s}");
    // derived: A had no type, so the file's is set; B was TCS here, so it is kept and the
    // difference is named.
    assert_eq!(tax_of(&api, "TDS A"), Some(typed(TaxLedgerKind::Tds)));
    assert_eq!(tax_of(&api, "TDS B"), Some(typed(TaxLedgerKind::Tcs)));
    let n = notes(&s, "TDS B");
    assert!(n.iter().any(|t| t.contains("differs")), "{n:?}");
}

fn wrap(inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
         <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

/// A served export with only ledgers.
struct Fake {
    ledgers: String,
}

impl TallyTransport for Fake {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if between(xml_request, "SVFROMDATE").is_some() {
            return Ok(wrap(""));
        }
        let body = match between(xml_request, "ID").unwrap_or_default() {
            "LedgerlyLedgers" => self.ledgers.clone(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

fn pulled_duty(name: &str, guid: &str, alter: u32, tags: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>{guid}</GUID><ALTERID>{alter}</ALTERID>\
         <NAME>{name}</NAME><PARENT>Duties &amp; Taxes</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>\
         {tags}</LEDGER>"
    )
}

fn committed(out: Result<Outcome<ImportSummary>, ApiError>) -> ImportSummary {
    match out.unwrap() {
        Outcome::Value(s) => s,
        other @ Outcome::Unsupported(_) => panic!("expected a committed import, got {other:?}"),
    }
}

#[test]
fn the_live_pull_keeps_the_type_of_duty_and_names_what_is_not_imported() {
    let (_dir, mut api) = setup();
    let export = Fake {
        ledgers: format!(
            "{}{}",
            pulled_duty(
                "TDS Payable",
                "l-tds",
                11,
                "<TAXTYPE>TDS</TAXTYPE><TDSRATENAME>No Such Nature</TDSRATENAME>"
            ),
            pulled_duty("TCS Payable", "l-tcs", 12, "<TAXTYPE>TCS</TAXTYPE>")
        ),
    };
    let summary = committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    // derived: as the file import; the pull's warnings name the ledger and the value.
    assert_eq!(tax_of(&api, "TDS Payable"), Some(typed(TaxLedgerKind::Tds)));
    assert_eq!(tax_of(&api, "TCS Payable"), Some(typed(TaxLedgerKind::Tcs)));
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("TDS Payable") && w.contains("'No Such Nature'")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn a_pull_again_takes_a_missing_type() {
    let (_dir, mut api) = setup();
    let first = Fake {
        ledgers: pulled_duty("Duty One", "l-1", 11, ""),
    };
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    assert_eq!(tax_of(&api, "Duty One"), None);
    // derived: the books hold no type, so the export's is taken.
    let second = Fake {
        ledgers: pulled_duty("Duty One", "l-1", 12, "<TAXTYPE>TDS</TAXTYPE>"),
    };
    committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    assert_eq!(tax_of(&api, "Duty One"), Some(typed(TaxLedgerKind::Tds)));
}

// A test of its own: a pull again takes a backup named by the second, and the clock here is fixed.
#[test]
fn a_pull_again_keeps_the_type_the_books_hold() {
    let (_dir, mut api) = setup();
    let first = Fake {
        ledgers: pulled_duty("Duty One", "l-1", 12, "<TAXTYPE>TDS</TAXTYPE>"),
    };
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    assert_eq!(tax_of(&api, "Duty One"), Some(typed(TaxLedgerKind::Tds)));
    // derived: the books hold TDS, so an export that says TCS does not change it.
    let second = Fake {
        ledgers: pulled_duty("Duty One", "l-1", 13, "<TAXTYPE>TCS</TAXTYPE>"),
    };
    committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    assert_eq!(tax_of(&api, "Duty One"), Some(typed(TaxLedgerKind::Tds)));
}
