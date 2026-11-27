//! S23: a renamed reserved group or a renamed Profit & Loss A/c is found by its reserved name.
//!
//! Provenance: `observed` (third party). A TallyPrime export captured in "Export Data from Tally
//! Prime Using XML" (<https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//! read 2026-11-27) carries the reserved name as an attribute of the master element:
//! `<LEDGER NAME="Profit &amp; Loss A/c" RESERVEDNAME="Profit &amp; Loss A/c">`,
//! `<LEDGER NAME="Cash" RESERVEDNAME="">` and `<GROUP NAME="Bank Accounts" RESERVEDNAME="Bank
//! Accounts">`. An empty attribute is an ordinary master. The predefined Profit & Loss A/c is
//! "grouped under the Primary group"
//! (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>, read
//! 2026-11-27), so a ledger under Primary whose reserved name is "Profit & Loss A/c" is that ledger
//! whatever the user renamed it to.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{Ledger, MasterSnapshot, ReservedGroup, ReservedLedger};
use ledgerly_store::Event;
use ledgerly_tally_bridge::mapping::{MapError, map_to_events};
use ledgerly_tally_xml::masters::{TallyMaster, parse_masters_text};

fn masters(body: &str) -> Vec<TallyMaster> {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA>\
         <TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{body}</TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    parse_masters_text(&xml).unwrap().masters
}

fn ledgers(events: &[Event]) -> Vec<&Ledger> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::MasterCreated(MasterSnapshot::Ledger(l)) => Some(l),
            _ => None,
        })
        .collect()
}

#[test]
fn a_renamed_profit_and_loss_ledger_is_found_by_its_reserved_name_attribute() {
    let m = masters(
        "<LEDGER NAME=\"Profit and Loss\" RESERVEDNAME=\"Profit &amp; Loss A/c\"><GUID>g-pl</GUID>\
         <ALTERID>1</ALTERID><NAME>Profit and Loss</NAME><PARENT>&#4; Primary</PARENT>\
         <OPENINGBALANCE>0.00</OPENINGBALANCE></LEDGER>",
    );
    let events = map_to_events(&m, &[]).unwrap();
    let l = ledgers(&events)[0];
    assert_eq!(
        (l.name.as_str(), l.group, l.reserved),
        ("Profit and Loss", None, Some(ReservedLedger::ProfitAndLoss))
    );
}

#[test]
fn an_empty_reserved_name_on_a_ledger_under_primary_is_still_refused() {
    let m = masters(
        "<LEDGER NAME=\"Stray\" RESERVEDNAME=\"\"><GUID>g-1</GUID><ALTERID>1</ALTERID>\
         <NAME>Stray</NAME><PARENT>&#4; Primary</PARENT><OPENINGBALANCE>0.00</OPENINGBALANCE>\
         </LEDGER>",
    );
    assert_eq!(
        map_to_events(&m, &[]).unwrap_err(),
        MapError::LedgerWithoutGroup {
            ledger: "Stray".to_owned()
        }
    );
}

#[test]
fn a_renamed_reserved_group_is_found_by_its_reserved_name_attribute() {
    let m = masters(
        "<GROUP NAME=\"Customers\" RESERVEDNAME=\"Sundry Debtors\"><GUID>g-sd</GUID>\
         <ALTERID>3</ALTERID><NAME>Customers</NAME><PARENT>Current Assets</PARENT></GROUP>\
         <LEDGER NAME=\"Sharma Hardware\" RESERVEDNAME=\"\"><GUID>g-led</GUID><ALTERID>1</ALTERID>\
         <NAME>Sharma Hardware</NAME><PARENT>Customers</PARENT>\
         <OPENINGBALANCE>0.00</OPENINGBALANCE></LEDGER>",
    );
    let events = map_to_events(&m, &[]).unwrap();
    let debtors = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors))
        .unwrap();
    assert_eq!(ledgers(&events)[0].group, Some(debtors.id));
}
