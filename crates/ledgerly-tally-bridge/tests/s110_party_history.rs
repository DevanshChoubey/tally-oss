//! Round s110: the dated GST registration and mailing details of a party ledger in an export.
//!
//! Provenance: `derived`. The entries are fictional and hand-written with the fields of "Led GST
//! Reg Details" and `LedMailingDetails` (rows 100 to 121 of
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21); the tag
//! spelling is pending an observed capture. An entry is in force from its Applicable From.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Gstin, Outcome, Period, StateCode, gstin_check_character};
use ledgerly_model::{MasterSnapshot, PartyDetails, RegistrationType};
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::import_export_file;
use time::macros::date;

fn gstin(first14: &str) -> String {
    format!("{first14}{}", gstin_check_character(first14).unwrap())
}

fn registration(from: &str, kind: &str, number: &str) -> String {
    format!(
        "<LEDGSTREGDETAILS.LIST><APPLICABLEFROM>{from}</APPLICABLEFROM>\
         <GSTREGISTRATIONTYPE>{kind}</GSTREGISTRATIONTYPE><GSTIN>{number}</GSTIN>\
         </LEDGSTREGDETAILS.LIST>"
    )
}

fn mailing(from: &str, state: &str, line: &str, pin: &str) -> String {
    format!(
        "<LEDMAILINGDETAILS.LIST><ADDRESS.LIST TYPE=\"String\"><ADDRESS>{line}</ADDRESS>\
         </ADDRESS.LIST><APPLICABLEFROM>{from}</APPLICABLEFROM><PINCODE>{pin}</PINCODE>\
         <STATE>{state}</STATE><COUNTRY>India</COUNTRY></LEDMAILINGDETAILS.LIST>"
    )
}

/// The party details of a customer with the tags `more`, and what the import said of it.
fn imported(more: &str) -> (Option<PartyDetails>, String) {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>\
         <LEDGER NAME=\"Buyer\"><GUID>l-b</GUID><ALTERID>1</ALTERID><NAME>Buyer</NAME>\
         <PARENT>Sundry Debtors</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>{more}</LEDGER>\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    let period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    let books = match import_export_file(xml.as_bytes(), "books.xml", period).unwrap() {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let party = books
        .events
        .iter()
        .find_map(|e| {
            if let Event::MasterCreated(MasterSnapshot::Ledger(l)) = e
                && l.name == "Buyer"
            {
                Some(l.party.clone())
            } else {
                None
            }
        })
        .expect("the ledger is imported");
    let said = books
        .warnings
        .iter()
        .map(|w| w.message.clone())
        .collect::<Vec<_>>()
        .join("\n");
    (party, said)
}

// Unregistered from 1 April 2026, registered from 15 October in the same place. Entries come in
// any order.
#[test]
fn a_customer_who_registered_in_october_is_dated_so() {
    let number = gstin("29FGHIJ5678K1Z");
    let (party, _) = imported(
        &[
            registration("20261015", "Regular", &number),
            registration("20260401", "Unregistered/Consumer", ""),
            mailing("20260401", "Karnataka", "7 Buyer Lane", "560001"),
        ]
        .concat(),
    );
    let party = party.unwrap();
    assert_eq!(party.registration, RegistrationType::Unregistered);
    assert_eq!(party.gstin, None);
    assert_eq!(party.state, StateCode::new(29).ok());
    assert_eq!(party.address.lines, vec!["7 Buyer Lane".to_owned()]);
    assert_eq!(party.address.pincode.as_deref(), Some("560001"));
    assert_eq!(party.registration_changes.len(), 1);
    let on = party.on(date!(2026 - 10 - 15));
    assert_eq!(on.registration, RegistrationType::Regular);
    assert_eq!(on.gstin, Some(Gstin::parse(&number).unwrap()));
    assert_eq!(on.address, party.address);
}

// The help does not say what applies before the first date: a first entry of 15 October is taken
// from the beginning, and the import names the day.
#[test]
fn a_first_entry_in_mid_year_is_named() {
    let number = gstin("29FGHIJ5678K1Z");
    let (party, said) = imported(&registration("20261015", "Regular", &number));
    let party = party.unwrap();
    assert_eq!(party.registration, RegistrationType::Regular);
    assert_eq!(party.registration_changes, Vec::new());
    assert!(said.contains("2026-10-15"), "{said}");

    let (_, said) = imported(&registration("20260401", "Regular", &number));
    assert!(!said.contains("2026-04-01"), "{said}");
}

// Two GSTINs of two PANs are two persons: the details are left out, so the returns hold the
// party's vouchers back, and the reason is named.
#[test]
fn a_gstin_of_another_pan_leaves_the_details_out() {
    let (party, said) = imported(
        &[
            registration("20260401", "Regular", &gstin("29FGHIJ5678K1Z")),
            registration("20261015", "Regular", &gstin("29ABCDE1234F1Z")),
        ]
        .concat(),
    );
    assert_eq!(party, None);
    assert!(said.contains("two persons"), "{said}");
}

// An export with the undated fields alone reads as it did.
#[test]
fn undated_details_are_from_the_beginning() {
    let number = gstin("29FGHIJ5678K1Z");
    let (party, _) = imported(&format!(
        "<PARTYGSTIN>{number}</PARTYGSTIN><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>\
         <LEDSTATENAME>Karnataka</LEDSTATENAME>"
    ));
    let party = party.unwrap();
    assert_eq!(party.gstin, Some(Gstin::parse(&number).unwrap()));
    assert_eq!(party.registration_changes, Vec::new());
}
