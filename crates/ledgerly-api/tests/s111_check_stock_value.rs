//! Round s111: the check after a live pull compares the closing value of each stock item, and the
//! pull takes a debit note with items.
//!
//! Provenance. A fictional company served by a fake transport, in the forms `s23_live_stock.rs`
//! documents. `$ClosingValue` of a stock item is "the closing value" in the example of the `Line`
//! attribute (<https://help.tallysolutions.com/line-definition-attributes/>, read 2026-12-25); its
//! tag and its sign, a debit negative as an exported `OPENINGVALUE` is, are pending observation.
//! Expected values are `derived`: 10 Widgets open at 100 each, 1,000, and a debit note sends 2
//! back at 100. At average cost 8 are left at 100, 800, whether the 2 leave at the average or
//! their 200 comes off the pool (1,000 - 200 over 8 is 100 too).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, MigrationCheck};
use ledgerly_core::{CancelToken, Clock, CompanyId, Decimal, Outcome, Paise, Period, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_tally_bridge::reconcile::{LineStatus, ReconLine};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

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

fn ledger(name: &str, parent: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID>\
         <NAME>{name}</NAME><PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
    )
}

const ITEM: &str = "<STOCKITEM NAME=\"Widget\" RESERVEDNAME=\"\"><GUID>si-w</GUID>\
    <ALTERID>1</ALTERID><NAME>Widget</NAME><PARENT/><BASEUNITS>nos</BASEUNITS>\
    <OPENINGBALANCE> 10 nos</OPENINGBALANCE><OPENINGVALUE>-1000.00</OPENINGVALUE>\
    <OPENINGRATE>100.00/nos</OPENINGRATE></STOCKITEM>";

const NOTE: &str = "<VOUCHER VCHTYPE=\"Debit Note\"><GUID>v-1</GUID><ALTERID>1</ALTERID>\
    <DATE>20260510</DATE><VOUCHERTYPENAME>Debit Note</VOUCHERTYPENAME>\
    <VOUCHERNUMBER>D1</VOUCHERNUMBER><PARTYLEDGERNAME>Supplier</PARTYLEDGERNAME>\
    <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
    <ISINVOICE>Yes</ISINVOICE><LEDGERENTRIES.LIST><LEDGERNAME>Supplier</LEDGERNAME>\
    <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-200.00</AMOUNT></LEDGERENTRIES.LIST>\
    <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
    <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE>100.00/nos</RATE><AMOUNT>200.00</AMOUNT>\
    <ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
    <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Purchase</LEDGERNAME>\
    <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>200.00</AMOUNT>\
    </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST></VOUCHER>";

/// The other program; the field holds what its Widget's closing answer has after the quantity.
struct Other(&'static str);

impl TallyTransport for Other {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        let id = between(xml_request, "ID").unwrap_or_default();
        let body = match id {
            "Trial Balance" => return Ok("<ENVELOPE></ENVELOPE>".to_owned()),
            "LedgerlyLedgerClosing" => String::new(),
            "LedgerlyStockItemClosing" => {
                assert!(xml_request.contains("ClosingValue"), "{xml_request}");
                format!(
                    "<STOCKITEM NAME=\"Widget\" RESERVEDNAME=\"\"><GUID>si-w</GUID>\
                     <ALTERID>1</ALTERID><NAME>Widget</NAME><CLOSINGBALANCE> 8 nos\
                     </CLOSINGBALANCE>{}</STOCKITEM>",
                    self.0
                )
            }
            "LedgerlyUnits" => "<UNIT NAME=\"nos\" RESERVEDNAME=\"\"><GUID>u-nos</GUID>\
                 <ALTERID>1</ALTERID><NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
                 <DECIMALPLACES>0</DECIMALPLACES></UNIT>"
                .to_owned(),
            "LedgerlyStockItems" => ITEM.to_owned(),
            "LedgerlyLedgers" => [
                ledger("Supplier", "Sundry Creditors"),
                ledger("Purchase", "Purchase Accounts"),
            ]
            .concat(),
            "LedgerlyVoucherTypes" => "<VOUCHERTYPE NAME=\"Debit Note\" \
                 RESERVEDNAME=\"Debit Note\"><GUID>vt-dn</GUID><ALTERID>1</ALTERID>\
                 <NAME>Debit Note</NAME></VOUCHERTYPE>"
                .to_owned(),
            _ => match (
                between(xml_request, "SVFROMDATE"),
                between(xml_request, "SVTODATE"),
            ) {
                (Some(from), Some(to)) if from <= "20260510" && "20260510" <= to => NOTE.to_owned(),
                _ => String::new(),
            },
        };
        Ok(wrap(&body))
    }
}

/// Pulls the other program's books and checks them against its own closing figures.
fn checked(closing_value: &'static str) -> MigrationCheck {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let other = Other(closing_value);
    let pulled = api.import_tally_with(&other, "Test Traders", &CancelToken::new());
    match pulled.unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let check = api.check_tally_with(&other, "Test Traders", &CancelToken::new());
    match check.unwrap() {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn value_line(check: &MigrationCheck) -> ReconLine {
    let section = check.periods[0].stock_value.as_ref().unwrap();
    assert_eq!(section.lines.len(), 1, "{section:?}");
    section.lines[0].clone()
}

#[test]
fn the_closing_value_of_an_item_is_compared_after_a_purchase_return_came_in() {
    let check = checked("<CLOSINGVALUE>-800.00</CLOSINGVALUE>");
    // derived: 10 - 2 = 8 nos held.
    assert_eq!(check.periods[0].stock.lines[0].ours, Some(Decimal::from(8)));
    let line = value_line(&check);
    assert_eq!(line.status, LineStatus::Match, "{line:?}");
    assert_eq!(line.ours.unwrap().debit, Paise::new(80_000));
    assert!(
        !check.to_string().contains("Closing stock value"),
        "{check}"
    );
}

#[test]
fn a_closing_value_that_differs_is_named_with_both_figures() {
    let check = checked("<CLOSINGVALUE>-750.00</CLOSINGVALUE>");
    // derived: 800 less 750 is 50.
    assert!(
        check.to_string().contains(
            "Closing stock value: Widget: ours Dr 800.00, theirs Dr 750.00: debit differs by 50.00"
        ),
        "{check}"
    );
    assert!(!check.is_green());
}

#[test]
fn an_answer_without_a_closing_value_leaves_it_not_compared_and_says_so() {
    let check = checked("");
    assert_eq!(check.periods[0].stock_value, None);
    assert!(
        check
            .to_string()
            .contains("Closing stock value: not compared, because"),
        "{check}"
    );
}

#[test]
fn a_closing_value_that_cannot_be_read_is_never_a_zero() {
    let line = value_line(&checked("<CLOSINGVALUE>eight hundred</CLOSINGVALUE>"));
    assert!(
        matches!(line.status, LineStatus::Unreadable { .. }),
        "{line:?}"
    );
    assert_eq!(line.theirs, None);
}

#[test]
fn a_year_whose_answer_had_no_closing_value_is_named_beside_one_that_had_it() {
    let mut check = checked("<CLOSINGVALUE>-800.00</CLOSINGVALUE>");
    // A second and a third year, whose answers carried no closing value.
    for (from, to) in [
        (date!(2027 - 04 - 01), date!(2028 - 03 - 31)),
        (date!(2028 - 04 - 01), date!(2029 - 03 - 31)),
    ] {
        let mut year = check.periods[0].clone();
        year.period = Period::new(from, to).unwrap();
        year.stock_value = None;
        check.periods.push(year);
    }
    let left: Vec<String> = check
        .not_compared()
        .into_iter()
        .filter(|(what, _)| what.contains("Closing stock value"))
        .map(|(what, _)| what)
        .collect();
    assert_eq!(
        left,
        ["Closing stock value for 01-04-2027 to 31-03-2028, 01-04-2028 to 31-03-2029"]
    );
    assert!(
        check.to_string().contains(
            "Closing stock value for 01-04-2027 to 31-03-2028, 01-04-2028 to 31-03-2029: \
             not compared, because"
        ),
        "{check}"
    );
}
