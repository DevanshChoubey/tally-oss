//! Round s111: voucher shapes met in the vendor's published samples and refused until then.
//!
//! Provenance: `derived`. The XML is invented; its shapes follow
//! - the "Voucher creation" request in the vendor's demo samples (`Integration_Demo_Samples.zip`,
//!   linked from <https://help.tallysolutions.com/getting-started-with-tally-integrations/>, read
//!   2026-12-25), where a line's `ISDEEMEDPOSITIVE` contradicts its sign and the sample response
//!   counts it as created;
//! - the native voucher sample on
//!   <https://help.tallysolutions.com/tally-prime-integration-using-json-1/> (read 2026-12-25),
//!   which holds an empty aggregate.
//!
//! Which side a line is on follows from "the total of debit amounts are equals to the total of
//! credit amounts" (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25): when a voucher
//! balances by the signs and cannot balance by the flags, the signs are right.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "tests"
)]

use ledgerly_core::{DrCr, Paise};
use ledgerly_tally_xml::TallyXmlError;
use ledgerly_tally_xml::vouchers::{parse_vouchers_listed, parse_vouchers_xml};

fn doc(vouchers: &str) -> String {
    format!(
        "<ENVELOPE><BODY><DATA><TALLYMESSAGE>{vouchers}</TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    )
}

fn voucher(body: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\"><DATE>20260610</DATE>\
         <VOUCHERNUMBER>7</VOUCHERNUMBER>{body}</VOUCHER>"
    )
}

fn line(name: &str, flag: &str, amount: &str) -> String {
    format!(
        "<LEDGERENTRIES.LIST><LEDGERNAME>{name}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT></LEDGERENTRIES.LIST>"
    )
}

#[test]
fn a_round_off_down_flagged_credit_is_the_debit_its_sign_says() {
    // derived: 100.40 Cr less 0.40 rounds the bill to 100.00 Dr.
    // By sign: -100.00 + 100.40 - 0.40 = 0. By flag: Dr 100.00 against Cr 100.80, off by 0.80.
    let xml = doc(&voucher(
        &(line("Buyer", "Yes", "-100.00")
            + &line("Fees", "No", "100.40")
            + &line("Round Off", "No", "-0.40")),
    ));
    let (vs, _) = parse_vouchers_xml(&xml).unwrap();
    let e = &vs[0].ledger_entries[2];
    assert_eq!((e.side, e.amount), (DrCr::Dr, Paise::new(40)));
}

#[test]
fn the_accounting_allocations_of_stock_lines_count_in_the_balance() {
    // derived: goods 200.00 Cr less a discount of 20.00 is 180.00 Dr. By sign 200 - 20 - 180 = 0.
    let goods = "<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Pipe</STOCKITEMNAME>\
        <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>200.00</AMOUNT><ACCOUNTINGALLOCATIONS.LIST>\
        <LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\
        <AMOUNT>200.00</AMOUNT></ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>";
    let xml = doc(&voucher(
        &(goods.to_owned() + &line("Discount", "No", "-20.00") + &line("Buyer", "Yes", "-180.00")),
    ));
    let (vs, _) = parse_vouchers_xml(&xml).unwrap();
    let e = &vs[0].ledger_entries[0];
    assert_eq!((e.side, e.amount), (DrCr::Dr, Paise::new(2_000)));
}

#[test]
fn a_voucher_that_balances_both_ways_is_still_refused() {
    // Both lines contradict their flags: by sign and by flag Dr 120.00 = Cr 120.00, on opposite
    // ledgers. Nothing says which is right.
    let both = line("Travel", "Yes", "120.00") + &line("Bank", "No", "-120.00");
    // Off by 1.00 by sign: no proof either.
    let neither = line("Buyer", "Yes", "-101.00")
        + &line("Fees", "No", "100.40")
        + &line("Round Off", "No", "-0.40");
    for body in [both, neither] {
        let read = parse_vouchers_xml(&doc(&voucher(&body)));
        assert!(matches!(read, Err(TallyXmlError::Value { .. })), "{body}");
    }
}

#[test]
fn an_empty_list_holds_no_line_bill_or_batch() {
    let empty = "<BILLALLOCATIONS.LIST>      </BILLALLOCATIONS.LIST>";
    let body = format!(
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME><AMOUNT>-5.00</AMOUNT>{empty}\
         </ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Fees</LEDGERNAME>\
         <AMOUNT>5.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST>      </LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST>      </ALLINVENTORYENTRIES.LIST>"
    );
    let (vs, _) = parse_vouchers_xml(&doc(&voucher(&body))).unwrap();
    assert_eq!(vs[0].ledger_entries.len(), 2);
    assert_eq!(vs[0].ledger_entries[0].bill_allocations, []);
    assert_eq!(vs[0].inventory_entries, []);
}

#[test]
fn a_voucher_that_cannot_be_read_is_listed_and_the_others_are_read() {
    let bad = line("Buyer", "Yes", "-$ 10.00 @ Rs. 83.00/$  = -Rs. 830.00")
        + &line("Fees", "No", "830.00");
    let good = line("Buyer", "Yes", "-5.00") + &line("Fees", "No", "5.00");
    let xml = doc(&(voucher(&bad) + &voucher(&good)));
    assert!(parse_vouchers_xml(&xml).is_err());
    let listed = parse_vouchers_listed(&xml).unwrap();
    assert_eq!(listed.vouchers.len(), 1);
    assert_eq!(listed.unread.len(), 1);
    assert_eq!(listed.unread[0].object, "Sales voucher 7 dated 20260610");
    assert!(
        listed.unread[0].reason.contains("830.00"),
        "{:?}",
        listed.unread
    );
}

#[test]
fn a_request_to_change_a_voucher_is_not_a_voucher() {
    // The page's cancellation request names the voucher by attributes and has no <DATE>.
    let xml = doc(
        "<VOUCHER DATE=\"10-Jun-2026\" TAGNAME=\"VoucherNumber\" TAGVALUE=\"7\" Action=\"Cancel\" \
         VCHTYPE=\"Sales\"><NARRATION>Returned</NARRATION></VOUCHER>",
    );
    let listed = parse_vouchers_listed(&xml).unwrap();
    assert_eq!(listed.vouchers, []);
    assert_eq!(listed.unread[0].object, "Sales voucher 7 dated 10-Jun-2026");
    assert!(
        listed.unread[0].reason.contains("Cancel"),
        "{:?}",
        listed.unread
    );
}

#[test]
fn ledger_lines_in_two_lists_are_not_added_up() {
    // Each list balances alone, so both together would too, at twice the amount. The vendor's
    // samples give a voucher one list or the other.
    let one = line("Buyer", "Yes", "-5.00") + &line("Fees", "No", "5.00");
    let body = one.clone() + &one.replace("LEDGERENTRIES", "ALLLEDGERENTRIES");
    assert!(parse_vouchers_xml(&doc(&voucher(&body))).is_err());
}
