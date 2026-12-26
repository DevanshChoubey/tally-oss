//! Round s111: a debit note with stock lines comes in from an export file.
//!
//! Provenance: `derived`. The export is fictional and hand-written, in the shape of the help's
//! sample invoice (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25), whose table of
//! tags says of a stock line's `ISDEEMEDPOSITIVE`: "This tag is set to NO for outward
//! transactions". A purchase return is a debit note with the item, quantity and rate sent back
//! (<https://help.tallysolutions.com/tally-prime/inventory/purchase-returns/>, read 2026-12-25).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, DrCr, Outcome, Paise};
use ledgerly_model::Voucher;
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use time::macros::date;

fn ledger(name: &str, parent: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
    )
}

/// 10 Widgets in stock at 100 each, a supplier, a buyer and the ledgers the notes post to.
fn masters() -> String {
    [
        "<UNIT NAME=\"nos\"><GUID>u-nos</GUID><ALTERID>1</ALTERID><NAME>nos</NAME>\
         <ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
         <STOCKITEM NAME=\"Widget\"><GUID>si-w</GUID><ALTERID>1</ALTERID><NAME>Widget</NAME>\
         <PARENT/><BASEUNITS>nos</BASEUNITS><OPENINGBALANCE> 10 nos</OPENINGBALANCE>\
         <OPENINGVALUE>-1000.00</OPENINGVALUE><OPENINGRATE>100.00/nos</OPENINGRATE></STOCKITEM>"
            .to_owned(),
        ledger("Supplier", "Sundry Creditors"),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Purchase", "Purchase Accounts"),
        ledger("Sales", "Sales Accounts"),
        ledger("IGST", "Duties &amp; Taxes"),
        "<VOUCHERTYPE NAME=\"Debit Note\"><GUID>vt-dn</GUID><ALTERID>1</ALTERID>\
         <NAME>Debit Note</NAME></VOUCHERTYPE>"
            .to_owned(),
    ]
    .concat()
}

/// The party debited 236, 2 Widgets at 100 on `account`, and IGST 36 (18 per cent of 200).
/// `flag` and `sign` are the stock line's, `more` goes on its godown allocation.
fn note(party: &str, account: &str, flag: &str, sign: &str, more: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Debit Note\"><GUID>v-1</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>Debit Note</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>D1</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>Yes</ISINVOICE>\
         <LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-236.00</AMOUNT></LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><RATE>100.00/nos</RATE>\
         <AMOUNT>{sign}200.00</AMOUNT><ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME><AMOUNT>{sign}200.00</AMOUNT>\
         <ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>{more}\
         </BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{account}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><AMOUNT>{sign}200.00</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>IGST</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>36.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

fn import(voucher: &str) -> Outcome<ImportedTally> {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}\
         </TALLYMESSAGE><TALLYMESSAGE>{voucher}</TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        masters()
    );
    let period = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    import_export_file(xml.as_bytes(), "books.xml", period).unwrap()
}

fn posted(voucher: &str) -> Voucher {
    let Outcome::Value(imported) = import(voucher) else {
        panic!("refused");
    };
    let mut all = imported.events.iter().filter_map(|e| {
        if let Event::VoucherPosted(v) = e {
            Some(v.clone())
        } else {
            None
        }
    });
    all.next().unwrap()
}

/// Why the note is left out, alone and by name (a voucher that cannot be taken stops nothing else).
fn refused(voucher: &str) -> String {
    let Outcome::Value(got) = import(voucher) else {
        panic!("the whole file is refused");
    };
    assert_eq!(got.left_out.len(), 1);
    let posted = |e: &Event| matches!(e, Event::VoucherPosted(_));
    assert!(!got.events.iter().any(posted));
    got.left_out[0].to_string()
}

#[test]
fn a_purchase_return_with_items_brings_its_goods_and_its_purchase_ledger() {
    for more in ["", "<TRACKINGNUMBER>&#4; Not Applicable</TRACKINGNUMBER>"] {
        let v = posted(&note("Supplier", "Purchase", "No", "", more));
        // derived: 2 nos at 100 is 200.00, 20,000 paise, on Purchase.
        let line = &v.inventory_lines[0];
        assert_eq!(line.qty.0, Decimal::from(2));
        assert_eq!(line.rate.0, Decimal::from(100));
        assert_eq!(line.amount, Paise::new(20_000));
        assert!(line.ledger.is_some());
        // derived: Dr 236.00 = Cr 200.00 + Cr 36.00.
        let side = |s| {
            v.ledger_lines
                .iter()
                .filter(|l| l.amount.side == s)
                .map(|l| l.amount.amount.get())
                .sum::<i64>()
        };
        assert_eq!((side(DrCr::Dr), side(DrCr::Cr)), (23_600, 23_600));
        assert!(!v.rare.customer_debit_note);
    }
}

#[test]
fn a_stock_line_written_as_goods_coming_in_is_refused() {
    let why = refused(&note("Supplier", "Purchase", "Yes", "-", ""));
    assert!(why.contains("Widget"), "{why}");
}

#[test]
fn goods_on_the_sales_ledger_of_a_debit_note_are_refused() {
    let why = refused(&note("Buyer", "Sales", "No", "", ""));
    assert!(why.contains("sales ledger"), "{why}");
}

#[test]
fn goods_tracked_with_a_rejections_out_are_refused() {
    let tracked = "<TRACKINGNUMBER>RO/7</TRACKINGNUMBER>";
    let why = refused(&note("Supplier", "Purchase", "No", "", tracked));
    assert!(why.contains("Rejections Out"), "{why}");
}
