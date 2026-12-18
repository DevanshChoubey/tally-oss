//! S48: the accounting product's XML import and live pull read a ledger's GST details.
//!
//! Source. TallyPrime Release 3.0 "Schema Changes in GST Details"
//! (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-07) lists,
//! among the common GST Details fields a Ledger holds as its "GST Details" aggregate,
//! `GSTNatureofTransaction`, `Taxability` and `IsReverseChargeApplicable`. The XML spelling used
//! here (upper case inside `GSTDETAILS.LIST`, the nature as the product's label) is `derived` by
//! the export's convention for the fields the importer already reads (see `s24_import_rcm.rs`);
//! it is not observed from a real export: `pending` an observed capture.
//!
//! The books keep one undated GST classification per ledger, so details that differ by date are
//! not imported (a note says so) rather than put on the wrong dates.
//!
//! Every file and export here is a fictional, hand-built fixture. Expected values are `derived`,
//! with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, ApiError, FileImportSummary, ImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{CancelToken, Clock, CompanyId, Decimal, Hsn, Outcome, Rate, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Ledger, NatureOfTransaction,
    NegativeStockPolicy, Taxability,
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

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("books unsupported: {u:?}"),
    }
}

fn ledger(b: &Books, name: &str) -> Ledger {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no ledger {name}"))
        .clone()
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

fn import_file(
    api: &mut Api,
    dir: &Path,
    behaviour: MasterBehaviour,
    body: &str,
) -> FileImportSummary {
    let path = write(dir, "masters.xml", &envelope(body));
    match api
        .import_tally_xml_file(XmlImport::Masters(behaviour), &path)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("import unsupported: {u:?}"),
    }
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

struct Fake {
    ledgers: String,
    stock_items: String,
}

impl TallyTransport for Fake {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if between(xml_request, "SVFROMDATE").is_some() {
            return Ok(wrap(""));
        }
        let body = match between(xml_request, "ID").unwrap_or_default() {
            "LedgerlyLedgers" => self.ledgers.clone(),
            "LedgerlyStockItems" => self.stock_items.clone(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

fn committed(out: Result<Outcome<ImportSummary>, ApiError>) -> ImportSummary {
    match out {
        Ok(Outcome::Value(summary)) => summary,
        other => panic!("expected a committed import, got {other:?}"),
    }
}

fn live_setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock()).unwrap();
    (dir, api)
}

/// One `GSTDETAILS.LIST` entry from `from` (YYYYMMDD) with `taxability`, an IGST `rate` on the
/// `Any` state (none when empty) and `inner` written inside it as given.
fn details(from: &str, taxability: &str, rate: &str, inner: &str) -> String {
    let rate = if rate.is_empty() {
        String::new()
    } else {
        format!(
            "<STATEWISEDETAILS.LIST><STATENAME>&#4; Any</STATENAME><RATEDETAILS.LIST>\
             <GSTRATEDUTYHEAD>IGST</GSTRATEDUTYHEAD><GSTRATE>{rate}</GSTRATE></RATEDETAILS.LIST>\
             </STATEWISEDETAILS.LIST>"
        )
    };
    format!(
        "<GSTDETAILS.LIST><APPLICABLEFROM>{from}</APPLICABLEFROM>\
         <TAXABILITY>{taxability}</TAXABILITY>{inner}{rate}</GSTDETAILS.LIST>"
    )
}

const YES: &str = "<ISREVERSECHARGEAPPLICABLE>Yes</ISREVERSECHARGEAPPLICABLE>";
const NO: &str = "<ISREVERSECHARGEAPPLICABLE>No</ISREVERSECHARGEAPPLICABLE>";

fn file_ledger(name: &str, parent: &str, gst: &str) -> String {
    format!("<LEDGER Action=\"Create\"><NAME>{name}</NAME><PARENT>{parent}</PARENT>{gst}</LEDGER>")
}

fn notes(s: &FileImportSummary, object: &str) -> Vec<String> {
    s.warnings
        .iter()
        .filter(|n| n.object == object)
        .map(|n| n.note.clone())
        .collect()
}

#[test]
fn a_file_ledgers_gst_details_are_imported_with_nature_and_hsn() {
    let (dir, mut api) = setup();
    let gst = format!(
        "{}<HSNDETAILS.LIST><HSNCODE>5208</HSNCODE></HSNDETAILS.LIST>",
        details(
            "20260401",
            "Taxable",
            "5",
            &format!(
                "{NO}<GSTNATUREOFTRANSACTION>Exports \u{2013} LUT/Bond</GSTNATUREOFTRANSACTION>"
            )
        )
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger("Export Sales", "Sales Accounts", &gst),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    // derived: one dated entry, Taxable, IGST 5% on the `Any` state; the nature is the product's
    // label "Exports – LUT/Bond"; the HSN from HSNDETAILS.LIST; the flag says No.
    let got = ledger(&books(&api), "Export Sales")
        .gst
        .expect("GST details");
    assert_eq!(got.taxability, Taxability::Taxable);
    assert_eq!(got.rate_percent, Some(Rate(Decimal::from(5))));
    assert_eq!(got.nature, Some(NatureOfTransaction::ExportsLutBond));
    assert_eq!(got.hsn, Some(Hsn::parse("5208").unwrap()));
    assert!(!got.reverse_charge);
    let n = notes(&s, "ledger 'Export Sales'");
    assert!(
        !n.iter().any(|t| t.contains("GST") || t.contains("nature")),
        "{n:?}"
    );
}

#[test]
fn a_file_ledger_whose_dated_rates_differ_is_created_without_gst_and_a_note() {
    let (dir, mut api) = setup();
    let gst = format!(
        "{}{}",
        details("20260401", "Taxable", "5", ""),
        details("20260701", "Taxable", "12", "")
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger("Freight", "Indirect Expenses", &gst),
    );
    // derived: 5% from 1 April and 12% from 1 July cannot be one undated rate; either would be
    // wrong on some dates, so neither is imported and the ledger says so.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    let n = notes(&s, "ledger 'Freight'");
    assert!(
        n.iter().any(|t| t.contains("dated GST details differ")),
        "{n:?}"
    );
}

#[test]
fn a_file_ledger_marked_reverse_charge_whose_dated_rates_differ_is_refused() {
    let (dir, mut api) = setup();
    let gst = format!(
        "{}{}",
        details("20260401", "Taxable", "5", YES),
        details("20260701", "Taxable", "12", YES)
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger("Legal Fees", "Indirect Expenses", &gst),
    );
    // derived: the Yes is held with the classification, which cannot be imported (above), so it
    // would be lost and a purchase taken as forward charge: the ledger is an exception.
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
    assert!(
        s.exceptions[0]
            .reason
            .contains("Applicable for Reverse Charge")
            || s.exceptions[0]
                .object
                .contains("Applicable for Reverse Charge"),
        "{s}"
    );
}

#[test]
fn a_file_ledger_with_another_taxability_is_created_with_a_note() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger(
            "Milk Sales",
            "Sales Accounts",
            &details("20260401", "Exempt", "", ""),
        ),
    );
    // derived: only a Taxable classification with its rate is read (as for an item); an exempt
    // ledger is an everyday ledger, so it is created, without GST details, and noted.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(ledger(&books(&api), "Milk Sales").gst, None);
    let n = notes(&s, "ledger 'Milk Sales'");
    assert!(n.iter().any(|t| t.contains("'Exempt'")), "{n:?}");
}

#[test]
fn modify_with_new_data_takes_a_ledgers_gst_details_from_the_file() {
    let (dir, mut api) = setup();
    let plain = file_ledger("Freight", "Indirect Expenses", "");
    import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &plain,
    );
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::ModifyWithNewData,
        &file_ledger(
            "Freight",
            "Indirect Expenses",
            &details("20260401", "Taxable", "12", NO),
        ),
    );
    // derived: "Modify with New Data" takes what the file gives: the ledger now holds IGST 12%.
    assert_eq!(s.altered, 1, "{s}");
    let got = ledger(&books(&api), "Freight").gst.expect("GST details");
    assert_eq!(got.rate_percent, Some(Rate(Decimal::from(12))));
}

#[test]
fn the_live_pull_reads_a_ledgers_gst_details_and_notes_an_unknown_nature() {
    let (_dir, mut api) = live_setup();
    let export = Fake {
        ledgers: format!(
            "<LEDGER NAME=\"Deemed Sales\" RESERVEDNAME=\"\"><GUID>l-deemed</GUID>\
             <ALTERID>11</ALTERID><NAME>Deemed Sales</NAME><PARENT>Sales Accounts</PARENT>\
             <OPENINGBALANCE>0</OPENINGBALANCE>{}</LEDGER>",
            details(
                "20260401",
                "Taxable",
                "18",
                &format!(
                    "{NO}<GSTNATUREOFTRANSACTION>Deemed Exports Exempt</GSTNATUREOFTRANSACTION>"
                )
            )
        ),
        stock_items: String::new(),
    };
    let summary = committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    // derived: Taxable at IGST 18%; "Deemed Exports Exempt" is not one of the natures the books
    // hold, so it is left out (a sale asks the choice) and the pull says so. (Round s67: this
    // used "Deemed Exports Taxable", which the books now hold; see the next test.)
    let got = ledger(&books(&api), "Deemed Sales")
        .gst
        .expect("GST details");
    assert_eq!(got.rate_percent, Some(Rate(Decimal::from(18))));
    assert_eq!(got.nature, None);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("Deemed Exports Exempt")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn the_live_pull_reads_the_deemed_exports_natures() {
    // provenance: derived — round s67: the books hold "Deemed Exports Taxable" and "Intrastate
    // Deemed Exports Taxable", the product's labels
    // (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
    // read 2026-12-09), so each ledger keeps its nature and nothing is noted about it.
    let (_dir, mut api) = live_setup();
    let one = |name: &str, guid: &str, nature: &str| {
        format!(
            "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>{guid}</GUID>\
             <ALTERID>11</ALTERID><NAME>{name}</NAME><PARENT>Sales Accounts</PARENT>\
             <OPENINGBALANCE>0</OPENINGBALANCE>{}</LEDGER>",
            details(
                "20260401",
                "Taxable",
                "18",
                &format!("{NO}<GSTNATUREOFTRANSACTION>{nature}</GSTNATUREOFTRANSACTION>")
            )
        )
    };
    let export = Fake {
        ledgers: format!(
            "{}{}",
            one("Deemed Sales", "l-deemed", "Deemed Exports Taxable"),
            one(
                "Deemed Sales Local",
                "l-deemed-local",
                "Intrastate Deemed Exports Taxable"
            )
        ),
        stock_items: String::new(),
    };
    let summary = committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    let b = books(&api);
    assert_eq!(
        ledger(&b, "Deemed Sales").gst.expect("GST details").nature,
        Some(NatureOfTransaction::DeemedExportsTaxable)
    );
    assert_eq!(
        ledger(&b, "Deemed Sales Local")
            .gst
            .expect("GST details")
            .nature,
        Some(NatureOfTransaction::IntrastateDeemedExportsTaxable)
    );
    assert!(
        !summary.warnings.iter().any(|w| w.contains("Deemed")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn a_file_ledger_whose_taxable_details_leave_the_flag_out_is_created_without_them() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger(
            "Freight",
            "Indirect Expenses",
            &details("20260401", "Taxable", "5", ""),
        ),
    );
    // derived: neither page says what a missing "Applicable for Reverse Charge" means, so it is
    // never taken as No (the rule for an item, s24); the flag lives in the classification, so the
    // ledger comes in without its GST details and a note names the flag. Not refused: the ledger
    // is an everyday one and nothing is put on it that the file did not say.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    let n = notes(&s, "ledger 'Freight'");
    assert!(
        n.iter()
            .any(|t| t.contains("Applicable for Reverse Charge")),
        "{n:?}"
    );
}

fn live_ledger(gst: &str) -> Fake {
    Fake {
        ledgers: format!(
            "<LEDGER NAME=\"Freight\" RESERVEDNAME=\"\"><GUID>l-freight</GUID><ALTERID>11</ALTERID>\
             <NAME>Freight</NAME><PARENT>Indirect Expenses</PARENT>\
             <OPENINGBALANCE>0</OPENINGBALANCE>{gst}</LEDGER>"
        ),
        stock_items: String::new(),
    }
}

#[test]
fn a_pull_again_takes_the_ledgers_gst_details_the_export_now_gives() {
    let (_dir, mut api) = live_setup();
    committed(api.import_tally_with(&live_ledger(""), "Test Traders", &CancelToken::new()));
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    let second = live_ledger(&details("20260401", "Taxable", "12", NO));
    let again = committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    // derived: a pull again replaces a master as "Modify with new data" does; the export now
    // gives IGST 12%, so the ledger is altered (one event) and holds it.
    assert_eq!(again.events, 1, "{again:?}");
    let got = ledger(&books(&api), "Freight").gst.expect("GST details");
    assert_eq!(got.rate_percent, Some(Rate(Decimal::from(12))));
}

#[test]
fn a_pull_again_keeps_the_ledgers_gst_details_when_the_export_gives_none() {
    let (_dir, mut api) = live_setup();
    let with = live_ledger(&details("20260401", "Taxable", "12", NO));
    committed(api.import_tally_with(&with, "Test Traders", &CancelToken::new()));
    let again =
        committed(api.repull_tally_with(&live_ledger(""), "Test Traders", &CancelToken::new()));
    // derived: the export says nothing of GST, so the company's details are kept and the ledger
    // is unchanged: no event.
    assert_eq!(again.events, 0, "{again:?}");
    let got = ledger(&books(&api), "Freight").gst.expect("GST details");
    assert_eq!(got.rate_percent, Some(Rate(Decimal::from(12))));
}

#[test]
fn a_file_ledger_whose_taxable_details_have_no_rate_is_created_with_a_note() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger(
            "Freight",
            "Indirect Expenses",
            &details("20260401", "Taxable", "", NO),
        ),
    );
    // derived: the rate is not guessed, so the details are left out; the ledger itself is an
    // everyday one, so it is created (not refused) with a note.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    let n = notes(&s, "ledger 'Freight'");
    assert!(n.iter().any(|t| t.contains("no IGST rate")), "{n:?}");
}

#[test]
fn the_live_pull_takes_a_ledger_whose_taxable_details_have_no_rate_with_a_warning() {
    let (_dir, mut api) = live_setup();
    let export = live_ledger(&details("20260401", "Taxable", "", NO));
    let summary = committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    // derived: as above; the pull is not refused for it.
    assert_eq!(ledger(&books(&api), "Freight").gst, None);
    assert!(
        summary.warnings.iter().any(|w| w.contains("no IGST rate")),
        "{:?}",
        summary.warnings
    );
}

#[test]
fn a_file_ledger_marked_reverse_charge_whose_taxable_details_have_no_rate_is_refused() {
    let (dir, mut api) = setup();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &file_ledger(
            "Legal Fees",
            "Indirect Expenses",
            &details("20260401", "Taxable", "", YES),
        ),
    );
    // derived: the Yes would be lost with the details, so the ledger is an exception.
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
}
