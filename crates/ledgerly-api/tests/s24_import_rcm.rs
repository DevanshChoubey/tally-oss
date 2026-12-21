//! S24: the accounting product's XML import and live pull read "Applicable for Reverse Charge".
//!
//! Source. TallyPrime Release 3.0 "Schema Changes in GST Details"
//! (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-11-29) lists the
//! common object GST Details, held by the Stock Item (row 84) and the Ledger (row 103) as the
//! aggregate "GST Details", with `ApplicableFrom` (Date), `Taxability` (String) and
//! `IsReverseChargeApplicable` (Logical). The XML spelling used here, an upper-case
//! `<ISREVERSECHARGEAPPLICABLE>Yes</ISREVERSECHARGEAPPLICABLE>` inside `GSTDETAILS.LIST`, is
//! `derived` from the storage name by the export's own convention for the fields the importer
//! already reads (`APPLICABLEFROM`, `TAXABILITY` inside `GSTDETAILS.LIST`, observed by a third
//! party in "Export Data from Tally Prime Using XML",
//! <https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//! read 2026-11-27). It is not observed from a real export: `pending` an observed capture.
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

use ledgerly_api::{
    Api, ApiError, Command, FileImportSummary, ImportSummary, MasterBehaviour, XmlImport,
};
use ledgerly_core::{CancelToken, Clock, CompanyId, Decimal, Outcome, Rate, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Ledger, NegativeStockPolicy, StockItem,
    Taxability,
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

fn item(b: &Books, name: &str) -> StockItem {
    b.masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no item {name}"))
        .clone()
}

/// One `GSTDETAILS.LIST` entry, taxable at 5% IGST from `from` (YYYYMMDD), with `rcm` written
/// inside it as given (an empty string leaves the flag out).
fn gst_details(from: &str, rcm: &str) -> String {
    format!(
        "<GSTDETAILS.LIST><APPLICABLEFROM>{from}</APPLICABLEFROM><TAXABILITY>Taxable</TAXABILITY>\
         {rcm}<STATEWISEDETAILS.LIST><STATENAME>&#4; Any</STATENAME><RATEDETAILS.LIST>\
         <GSTRATEDUTYHEAD>IGST</GSTRATEDUTYHEAD><GSTRATE>5</GSTRATE></RATEDETAILS.LIST>\
         </STATEWISEDETAILS.LIST></GSTDETAILS.LIST>"
    )
}

const YES: &str = "<ISREVERSECHARGEAPPLICABLE>Yes</ISREVERSECHARGEAPPLICABLE>";
const NO: &str = "<ISREVERSECHARGEAPPLICABLE>No</ISREVERSECHARGEAPPLICABLE>";

// ------------------------------------------------------------------------------------------
// File import
// ------------------------------------------------------------------------------------------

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

const UNIT: &str = "<UNIT Action=\"Create\"><NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
<ORIGINALNAME>Numbers</ORIGINALNAME><DECIMALPLACES>0</DECIMALPLACES></UNIT>";

fn file_item(name: &str, details: &str) -> String {
    format!(
        "<STOCKITEM Action=\"Create\"><NAME>{name}</NAME><BASEUNITS>nos</BASEUNITS>{details}\
         </STOCKITEM>"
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

#[test]
fn a_file_item_whose_gst_details_say_reverse_charge_is_imported_marked() {
    let (dir, mut api) = setup();
    let body = [
        UNIT.to_owned(),
        file_item("Legal advice", &gst_details("20260401", YES)),
        file_item("Steel rod", &gst_details("20260401", NO)),
    ]
    .concat();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    // derived: one unit and two items created, nothing refused.
    assert_eq!((s.created, s.errors), (3, 0), "{s}");
    let b = books(&api);
    // derived: IsReverseChargeApplicable Yes is the item's "Applicable for Reverse Charge" Yes;
    // No is No.
    assert!(item(&b, "Legal advice").reverse_charge);
    assert!(!item(&b, "Steel rod").reverse_charge);
    // derived: the flag is read, so no note says it is not.
    assert!(
        !s.warnings.iter().any(|w| w.note.contains("Reverse Charge")),
        "{s}"
    );
}

#[test]
fn a_file_item_whose_dated_gst_details_disagree_on_reverse_charge_is_refused() {
    let (dir, mut api) = setup();
    let details = [gst_details("20260401", NO), gst_details("20260901", YES)].concat();
    let body = [UNIT.to_owned(), file_item("Transport", &details)].concat();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    // derived: the books keep one undated flag per item (PARITY-GAPS "NOT BUILT a dated history
    // of the item's or ledger's reverse-charge flag"), so a flag that changes on 1 September
    // cannot be held: the item is an exception, not imported with either value.
    assert_eq!((s.created, s.errors), (1, 1), "{s}");
    assert_eq!(s.exceptions[0].object, "stock item 'Transport'");
    assert!(
        s.exceptions[0]
            .reason
            .contains("Applicable for Reverse Charge"),
        "{s}"
    );
    assert!(
        !books(&api)
            .masters
            .stock_items
            .values()
            .any(|i| i.name == "Transport")
    );
}

#[test]
fn a_new_file_item_with_a_rate_whose_gst_details_leave_the_flag_out_is_refused() {
    let (dir, mut api) = setup();
    let body = [
        UNIT.to_owned(),
        file_item("Cement", &gst_details("20260401", "")),
    ]
    .concat();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    // derived: neither the schema page nor the product's help says what a missing
    // IsReverseChargeApplicable means, so No would be a guess, and the item's 5% rate would then
    // price a purchase of it as forward charge. The item is an exception; the unit goes in.
    assert_eq!((s.created, s.errors), (1, 1), "{s}");
    assert_eq!(s.exceptions[0].object, "stock item 'Cement'");
    assert!(
        s.exceptions[0]
            .reason
            .contains("Applicable for Reverse Charge"),
        "{s}"
    );
    assert!(
        !books(&api)
            .masters
            .stock_items
            .values()
            .any(|i| i.name == "Cement")
    );
}

#[test]
fn a_new_file_item_with_no_rate_here_and_no_flag_is_created_with_a_note() {
    let (dir, mut api) = setup();
    // GST details taken from the stock group: no taxability of their own, so no rate is
    // imported and no purchase of the item can be priced until it is set on the item form.
    let details = "<GSTDETAILS.LIST><APPLICABLEFROM>20260401</APPLICABLEFROM></GSTDETAILS.LIST>";
    let body = [UNIT.to_owned(), file_item("Sand", details)].concat();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    let sand = item(&books(&api), "Sand");
    // derived: no rate, so the flag prices nothing yet; a note names it for the user to set.
    assert_eq!(sand.gst_history.len(), 0);
    assert!(
        s.warnings
            .iter()
            .any(|w| w.object == "stock item 'Sand'"
                && w.note.contains("Applicable for Reverse Charge")),
        "{s}"
    );
}

// Round s110, derived: a rate applies until the next one's date. 5 per cent from 1 April followed by
// an exemption from 1 July, which is not imported, would tax the item at 5 per cent in July, so
// neither is taken and the import says so. The other way round, exempt from 1 April and 5 per cent
// from 1 July, the 5 per cent is right on every date it covers.
#[test]
fn a_rate_does_not_run_on_past_a_later_one_that_is_not_imported() {
    let exempt = |from: &str| {
        format!(
            "<GSTDETAILS.LIST><APPLICABLEFROM>{from}</APPLICABLEFROM>\
             <TAXABILITY>Exempt</TAXABILITY>{NO}</GSTDETAILS.LIST>"
        )
    };
    let (april, july) = ("20260401", "20260701");
    for (details, kept) in [
        ([gst_details(april, NO), exempt(july)].concat(), None),
        (
            [exempt(april), gst_details(july, NO)].concat(),
            Some(date!(2026 - 07 - 01)),
        ),
    ] {
        let (dir, mut api) = setup();
        let body = [UNIT.to_owned(), file_item("Salt", &details)].concat();
        let s = import_file(
            &mut api,
            dir.path(),
            MasterBehaviour::IgnoreDuplicates,
            &body,
        );
        assert_eq!((s.created, s.errors), (2, 0), "{s}");
        let from: Vec<_> = item(&books(&api), "Salt")
            .gst_history
            .iter()
            .map(|h| h.effective_from)
            .collect();
        assert_eq!(from, Vec::from_iter(kept));
        let said = s
            .warnings
            .iter()
            .any(|w| w.note.contains("rates up to 2026-07-01"));
        assert_eq!(said, kept.is_none(), "{s}");
    }
}

// Round s110, derived: an earlier version read the 5 per cent alone, which then ran on past the
// exemption of 1 July. The same details again hold that rate and an entry that is not taken, so the
// rate goes and that is said. Set right here first, with the exemption, the rates are the user's:
// they stay, and are to be checked. A file with no GST details says nothing and changes nothing.
#[test]
fn a_rate_an_earlier_import_let_run_on_is_taken_away_and_one_set_here_is_not() {
    let details = [
        gst_details("20260401", NO),
        format!(
            "<GSTDETAILS.LIST><APPLICABLEFROM>20260701</APPLICABLEFROM>\
             <TAXABILITY>Exempt</TAXABILITY>{NO}</GSTDETAILS.LIST>"
        ),
    ]
    .concat();
    for set_here in [false, true] {
        let (dir, mut api) = setup();
        let first = [
            UNIT.to_owned(),
            file_item("Salt", &gst_details("20260401", NO)),
        ]
        .concat();
        let ignore = MasterBehaviour::IgnoreDuplicates;
        import_file(&mut api, dir.path(), ignore, &first);
        let mut salt = item(&books(&api), "Salt");
        assert_eq!(salt.gst_history.len(), 1);
        if set_here {
            salt.gst_history.push(ledgerly_model::GstHistory {
                effective_from: date!(2026 - 07 - 01),
                taxability: ledgerly_model::Taxability::Exempt,
                rate_percent: None,
            });
            match api.execute(Command::AlterStockItem(salt.clone())).unwrap() {
                Outcome::Value(_) => {}
                Outcome::Unsupported(u) => panic!("{u:?}"),
            }
        }
        let modify = MasterBehaviour::ModifyWithNewData;
        let silent = import_file(&mut api, dir.path(), modify, &file_item("Salt", ""));
        assert_eq!((silent.altered, silent.errors), (0, 0), "{silent}");
        assert_eq!(item(&books(&api), "Salt"), salt);

        let s = import_file(&mut api, dir.path(), modify, &file_item("Salt", &details));
        assert_eq!(s.errors, 0, "{s}");
        let after = item(&books(&api), "Salt").gst_history;
        let said = |part: &str| s.warnings.iter().any(|w| w.note.contains(part));
        if set_here {
            assert_eq!(after, salt.gst_history);
            assert!(said("set here were kept"), "{s}");
        } else {
            assert_eq!(after, Vec::new());
            assert!(said("from 2026-04-01 was taken away here"), "{s}");
        }
    }
}

#[test]
fn modify_with_new_data_keeps_the_flag_set_here_when_the_file_leaves_it_out() {
    let (dir, mut api) = setup();
    let first = [
        UNIT.to_owned(),
        file_item("Cement", &gst_details("20260401", NO)),
    ]
    .concat();
    import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &first,
    );
    let mut cement = item(&books(&api), "Cement");
    cement.reverse_charge = true;
    match api.execute(Command::AlterStockItem(cement)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    // The same item again, with a new HSN so the file changes something.
    let again = file_item(
        "Cement",
        &[
            gst_details("20260401", ""),
            "<HSNDETAILS.LIST><HSNCODE>2523</HSNCODE></HSNDETAILS.LIST>".to_owned(),
        ]
        .concat(),
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::ModifyWithNewData,
        &again,
    );
    assert_eq!((s.altered, s.errors), (1, 0), "{s}");
    let after = item(&books(&api), "Cement");
    // derived: the file does not carry the flag, so the company's Yes is kept, as the item's
    // standard costs and alternate unit are; the HSN the file carries is taken.
    assert!(after.reverse_charge);
    assert_eq!(
        after.hsn.as_ref().map(ledgerly_core::Hsn::as_str),
        Some("2523")
    );
}

#[test]
fn modify_with_new_data_takes_the_flag_the_file_says() {
    let (dir, mut api) = setup();
    let first = [
        UNIT.to_owned(),
        file_item("Cement", &gst_details("20260401", NO)),
    ]
    .concat();
    import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &first,
    );
    assert!(!item(&books(&api), "Cement").reverse_charge);
    let again = file_item("Cement", &gst_details("20260401", YES));
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::ModifyWithNewData,
        &again,
    );
    assert_eq!((s.altered, s.errors), (1, 0), "{s}");
    // derived: the file says Yes now.
    assert!(item(&books(&api), "Cement").reverse_charge);
}

#[test]
fn a_file_ledger_whose_gst_details_say_reverse_charge_is_imported_marked() {
    let (dir, mut api) = setup();
    let body = format!(
        "<LEDGER Action=\"Create\"><NAME>Legal Fees</NAME><PARENT>Indirect Expenses</PARENT>{}\
         </LEDGER><LEDGER Action=\"Create\"><NAME>Rent</NAME><PARENT>Indirect Expenses</PARENT>{}\
         </LEDGER>",
        gst_details("20260401", YES),
        gst_details("20260401", NO),
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    // derived (round s48): a ledger's GST details are imported (taxable, IGST 5% on the `Any`
    // state, the one date they give), the Yes with them, so a purchase through Legal Fees is
    // marked reverse charge; Rent's No is held as not applicable. Before s48 the Yes ledger was
    // refused, since the details were not imported and the mark would have been lost.
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    let b = books(&api);
    let gst = |name: &str| {
        ledger(&b, name)
            .gst
            .unwrap_or_else(|| panic!("{name}: no GST"))
    };
    let legal = gst("Legal Fees");
    assert!(legal.reverse_charge);
    assert_eq!(legal.taxability, Taxability::Taxable);
    assert_eq!(legal.rate_percent, Some(Rate(Decimal::from(5))));
    assert!(!gst("Rent").reverse_charge);
}

// ------------------------------------------------------------------------------------------
// Live pull and pull again
// ------------------------------------------------------------------------------------------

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

const LIVE_UNIT: &str = "<UNIT NAME=\"nos\" RESERVEDNAME=\"\"><GUID>u-nos</GUID><ALTERID>1</ALTERID>\
<NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><ORIGINALNAME>Numbers</ORIGINALNAME>\
<DECIMALPLACES>0</DECIMALPLACES></UNIT>";

fn live_item(name: &str, guid: &str, details: &str) -> String {
    format!(
        "<STOCKITEM NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>{guid}</GUID><ALTERID>9</ALTERID>\
         <NAME>{name}</NAME><BASEUNITS>nos</BASEUNITS>{details}</STOCKITEM>"
    )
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
            "LedgerlyUnits" => LIVE_UNIT.to_owned(),
            "LedgerlyStockItems" => self.stock_items.clone(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

fn fake(stock_items: String) -> Fake {
    Fake {
        ledgers: String::new(),
        stock_items,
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

#[test]
fn the_live_pull_reads_the_items_reverse_charge_flag() {
    let (_dir, mut api) = live_setup();
    let items = [
        live_item("Legal advice", "si-legal", &gst_details("20260401", YES)),
        live_item("Steel rod", "si-steel", &gst_details("20260401", NO)),
    ]
    .concat();
    committed(api.import_tally_with(&fake(items), "Test Traders", &CancelToken::new()));
    let b = books(&api);
    // derived: Yes and No as the export says.
    assert!(item(&b, "Legal advice").reverse_charge);
    assert!(!item(&b, "Steel rod").reverse_charge);
}

#[test]
fn a_pull_again_keeps_the_flag_set_here_when_the_export_leaves_it_out() {
    let (_dir, mut api) = live_setup();
    let first = fake(live_item("Cement", "si-cem", &gst_details("20260401", NO)));
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    let mut cement = item(&books(&api), "Cement");
    cement.reverse_charge = true;
    match api.execute(Command::AlterStockItem(cement)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let before = books(&api);
    let silent = fake(live_item("Cement", "si-cem", &gst_details("20260401", "")));
    let again = committed(api.repull_tally_with(&silent, "Test Traders", &CancelToken::new()));
    // derived: the export no longer says, so the company's Yes stays, as its other fields the
    // export does not carry do; nothing else changed, so nothing is committed.
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(books(&api), before);
    // derived: the pull warns about the flag by name.
    assert!(
        again
            .warnings
            .iter()
            .any(|w| w.contains("Cement") && w.contains("Applicable for Reverse Charge")),
        "{again:?}"
    );
}

// Round s110, derived: as with a file. The books were pulled when the export had the 5 per cent
// alone; it has an exemption after it now, which is not imported, so the rate goes, with a warning,
// and the same export once more changes nothing.
#[test]
fn a_pull_again_takes_away_a_rate_that_would_run_on() {
    let (_dir, mut api) = live_setup();
    let april = gst_details("20260401", NO);
    let first = fake(live_item("Cement", "si-cem", &april));
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    assert_eq!(item(&books(&api), "Cement").gst_history.len(), 1);
    let exempt = format!(
        "{april}<GSTDETAILS.LIST><APPLICABLEFROM>20260701</APPLICABLEFROM>\
         <TAXABILITY>Exempt</TAXABILITY>{NO}</GSTDETAILS.LIST>"
    );
    let second = fake(live_item("Cement", "si-cem", &exempt));
    let again = committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    assert_eq!(item(&books(&api), "Cement").gst_history, Vec::new());
    assert!(
        again
            .warnings
            .iter()
            .any(|w| w.contains("Cement") && w.contains("was taken away here")),
        "{:?}",
        again.warnings
    );
    let third = committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    assert_eq!(third.events, 0, "{third:?}");
}

#[test]
fn the_live_pull_refuses_a_new_item_with_a_rate_whose_export_leaves_the_flag_out() {
    let (_dir, mut api) = live_setup();
    let export = fake(live_item("Cement", "si-cem", &gst_details("20260401", "")));
    match api.import_tally_with(&export, "Test Traders", &CancelToken::new()) {
        // derived: No would be a guess that prices the 5% item as forward charge.
        Ok(Outcome::Unsupported(u)) => {
            let text = format!("{} {}", u.what, u.reason);
            assert!(text.contains("Cement"), "{u:?}");
            assert!(text.contains("Applicable for Reverse Charge"), "{u:?}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_pull_again_takes_the_flag_the_export_says() {
    let (_dir, mut api) = live_setup();
    let first = fake(live_item("Cement", "si-cem", &gst_details("20260401", NO)));
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    assert!(!item(&books(&api), "Cement").reverse_charge);
    let second = fake(live_item("Cement", "si-cem", &gst_details("20260401", YES)));
    let again = committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    // derived: one item altered, to Yes.
    assert_eq!(again.events, 1, "{again:?}");
    assert!(item(&books(&api), "Cement").reverse_charge);
}

#[test]
fn a_pull_again_takes_no_when_the_export_says_no() {
    let (_dir, mut api) = live_setup();
    let first = fake(live_item("Cement", "si-cem", &gst_details("20260401", YES)));
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    assert!(item(&books(&api), "Cement").reverse_charge);
    let second = fake(live_item("Cement", "si-cem", &gst_details("20260401", NO)));
    let again = committed(api.repull_tally_with(&second, "Test Traders", &CancelToken::new()));
    // derived: one item altered, to No.
    assert_eq!(again.events, 1, "{again:?}");
    assert!(!item(&books(&api), "Cement").reverse_charge);
}

#[test]
fn the_live_pull_reads_a_ledgers_reverse_charge_from_its_gst_details() {
    let (_dir, mut api) = live_setup();
    let export = Fake {
        ledgers: format!(
            "<LEDGER NAME=\"Legal Fees\" RESERVEDNAME=\"\"><GUID>l-legal</GUID><ALTERID>11</ALTERID>\
             <NAME>Legal Fees</NAME><PARENT>Indirect Expenses</PARENT>\
             <OPENINGBALANCE>0</OPENINGBALANCE>{}</LEDGER>",
            gst_details("20260401", YES)
        ),
        stock_items: String::new(),
    };
    committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    // derived (round s48): as the file import above, the details and their Yes are imported.
    // Before s48 the pull was refused, since the mark could not be held.
    let legal = ledger(&books(&api), "Legal Fees")
        .gst
        .expect("Legal Fees has GST details");
    assert!(legal.reverse_charge);
    assert_eq!(legal.taxability, Taxability::Taxable);
    assert_eq!(legal.rate_percent, Some(Rate(Decimal::from(5))));
}
