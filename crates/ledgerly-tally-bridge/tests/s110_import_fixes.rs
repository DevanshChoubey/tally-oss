//! Round s110: what an import says or refuses about customers' debit notes, repeated ledger
//! lines and units.
//!
//! Provenance: `derived`. Every export is fictional and hand-written, in the shape of the help's
//! sample vouchers (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-21). The working is
//! in each test; amounts are the fixture's rupees times 100.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Outcome;
use ledgerly_model::Voucher;
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use time::macros::date;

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

fn masters() -> String {
    [
        "<GROUP NAME=\"Export Sales\"><GUID>g-exp</GUID><ALTERID>1</ALTERID>\
         <NAME>Export Sales</NAME><PARENT>Sales Accounts</PARENT></GROUP>"
            .to_owned(),
        ledger("Buyer", "Sundry Debtors", ""),
        ledger("Supplier", "Sundry Creditors", ""),
        ledger("Sales", "Sales Accounts", ""),
        ledger("Sales Abroad", "Export Sales", ""),
        ledger("Purchase", "Purchase Accounts", ""),
        ledger("IGST", "Duties &amp; Taxes", ""),
        voucher_type("Debit Note"),
        voucher_type("Purchase"),
    ]
    .concat()
}

/// A line of `rupees`, a debit when negative (the sample's sign rule).
fn line(name: &str, rupees: i64) -> String {
    let deemed = if rupees < 0 { "Yes" } else { "No" };
    format!(
        "<LEDGERENTRIES.LIST><LEDGERNAME>{name}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{rupees}.00</AMOUNT>\
         </LEDGERENTRIES.LIST>"
    )
}

fn voucher(kind: &str, number: &str, party: &str, body: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\" ACTION=\"Create\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>Yes</ISINVOICE>{body}</VOUCHER>"
    )
}

fn import(masters: &str, vouchers: &str) -> ImportedTally {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{masters}\
         </TALLYMESSAGE><TALLYMESSAGE>{vouchers}</TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    let period = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    match import_export_file(xml.as_bytes(), "books.xml", period).unwrap() {
        Outcome::Value(imported) => imported,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn posted(imported: &ImportedTally) -> Vec<Voucher> {
    imported
        .events
        .iter()
        .filter_map(|e| {
            if let Event::VoucherPosted(v) = e {
                Some(v.clone())
            } else {
                None
            }
        })
        .collect()
}

/// The warnings that name voucher `number`.
fn said_of(imported: &ImportedTally, number: &str) -> Vec<String> {
    imported
        .warnings
        .iter()
        .filter(|w| w.place.contains(&format!("voucher {number} ")))
        .map(|w| w.message.clone())
        .collect()
}

// derived: Dr customer 1,180 = Cr sales 1,000 + Cr IGST 180 (18 per cent of 1,000). The help's
// post-sale price rise debits the buyer and names the sales ledger, so the note is the
// customer's; a sales ledger in a group of the user's own under Sales Accounts is one too.
#[test]
fn a_debit_note_that_debits_a_customer_and_credits_sales_is_a_customers_note() {
    for sales in ["Sales", "Sales Abroad"] {
        let body = [line("Buyer", -1180), line(sales, 1000), line("IGST", 180)].concat();
        let got = import(&masters(), &voucher("Debit Note", "D1", "Buyer", &body));
        assert!(posted(&got)[0].rare.customer_debit_note, "{sales}");
        assert_eq!(said_of(&got, "D1"), Vec::<String>::new());
    }
}

// derived: the same amounts with the supplier debited and the purchase ledger credited are a
// purchase return: no fact, and nothing to say.
#[test]
fn a_purchase_return_stays_one() {
    let body = [
        line("Supplier", -1180),
        line("Purchase", 1000),
        line("IGST", 180),
    ]
    .concat();
    let got = import(&masters(), &voucher("Debit Note", "D2", "Supplier", &body));
    assert!(!posted(&got)[0].rare.customer_debit_note);
    assert_eq!(said_of(&got, "D2"), Vec::<String>::new());
}

// derived: a customer debited against purchases, and a supplier debited against sales, are each
// half of a customer's note: not marked, and the warning names the voucher.
#[test]
fn a_debit_note_that_may_be_a_customers_is_named() {
    for (party, value) in [("Buyer", "Purchase"), ("Supplier", "Sales")] {
        let body = [line(party, -1180), line(value, 1000), line("IGST", 180)].concat();
        let got = import(&masters(), &voucher("Debit Note", "D3", party, &body));
        assert!(!posted(&got)[0].rare.customer_debit_note, "{party}");
        let said = said_of(&got, "D3");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("GSTR-1 leaves out"), "{said:?}");
    }
}
