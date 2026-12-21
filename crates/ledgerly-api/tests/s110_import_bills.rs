//! Round s110: a bill reference the books cannot apply is said when it is imported, naming its
//! voucher.
//!
//! Provenance: `derived`. The file is fictional, in the shape of the help's sample vouchers
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-21). Sale S7 opens a bill of 1,180
//! on Buyer, a debit; debit note D1 debits Buyer another 1,180 "Agst Ref" S7. A settlement is on
//! the other side of its bill, so D1's reference cannot be applied and S7's can.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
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

fn ledger(name: &str, parent: &str, more: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>{more}</LEDGER>"
    )
}

fn voucher_type(name: &str) -> String {
    format!(
        "<VOUCHERTYPE NAME=\"{name}\"><GUID>vt-{name}</GUID><ALTERID>1</ALTERID>\
         <NAME>{name}</NAME></VOUCHERTYPE>"
    )
}

/// Dr Buyer 1,180 with one bill reference to S7, Cr Sales 1,180.
fn voucher(kind: &str, number: &str, day: &str, reference: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>{day}</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>Yes</ISINVOICE>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-1180.00</AMOUNT>\
         <BILLALLOCATIONS.LIST><NAME>S7</NAME><BILLTYPE>{reference}</BILLTYPE>\
         <AMOUNT>-1180.00</AMOUNT></BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Sales</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>1180.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

#[test]
fn a_reference_on_the_bills_own_side_is_said_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let body = [
        ledger(
            "Buyer",
            "Sundry Debtors",
            "<ISBILLWISEON>Yes</ISBILLWISEON>",
        ),
        ledger("Sales", "Sales Accounts", ""),
        voucher_type("Sales"),
        voucher_type("Debit Note"),
        voucher("Sales", "S7", "20260501", "New Ref"),
        voucher("Debit Note", "D1", "20260510", "Agst Ref"),
    ]
    .concat();
    let path = dir.path().join("books.xml");
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{body}\
             </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    let prepared = match api.prepare_tally_export_file(&path).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let about_bills: Vec<String> = prepared
        .preview()
        .warnings
        .into_iter()
        .filter(|w| w.contains("cannot be worked out"))
        .collect();
    assert_eq!(about_bills.len(), 1, "{about_bills:?}");
    assert!(
        about_bills
            .iter()
            .all(|w| w.starts_with("Debit Note voucher D1 dated 2026-05-10") && w.contains("S7")),
        "{about_bills:?}"
    );
}
