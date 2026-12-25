//! Round s111: a list with nothing in it is no entry, and a quantity in two units is read.
//!
//! Provenance: observed. An answer of TallyPrime 7.2 (2026-11-03) writes a voucher with no stock with
//! an `ALLINVENTORYENTRIES.LIST` of spaces, and a stock item (2026-12-16) with empty lists for what it
//! does not have: the captures `stock_movement_mixed_window_stock_lines_shape_lab_live` and
//! `master-feature-data/stock-items-every-field` of github.com/ComplyEaze/bridge at `3b34a8dd`, read
//! 2026-12-25. ` 30 Nos =  3 Box` is that repository's note of a stock item's closing balance. The
//! documents here are hand-written in those shapes.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Decimal;
use ledgerly_tally_xml::masters::parse_import_masters_bytes;
use ledgerly_tally_xml::vouchers::{parse_quantity, parse_vouchers_xml};

#[test]
fn a_voucher_with_empty_lists_has_no_such_lines() {
    let xml = "<ENVELOPE><VOUCHER VCHTYPE=\"Receipt\"><DATE>20260520</DATE>\
        <VOUCHERTYPENAME>Receipt</VOUCHERTYPENAME>\
        <ALLINVENTORYENTRIES.LIST>      </ALLINVENTORYENTRIES.LIST>\
        <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><AMOUNT>-10.00</AMOUNT>\
        <BILLALLOCATIONS.LIST>       </BILLALLOCATIONS.LIST>\
        <CATEGORYALLOCATIONS.LIST/></ALLLEDGERENTRIES.LIST>\
        <ALLLEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME><AMOUNT>10.00</AMOUNT>\
        </ALLLEDGERENTRIES.LIST><AUDITENTRIES.LIST>     </AUDITENTRIES.LIST></VOUCHER></ENVELOPE>";
    let (vouchers, _) = parse_vouchers_xml(xml).unwrap();
    let v = &vouchers[0];
    assert_eq!(v.inventory_entries.len(), 0);
    assert_eq!(v.ledger_entries.len(), 2);
    assert_eq!(v.ledger_entries[0].bill_allocations.len(), 0);
    assert_eq!(v.ledger_entries[0].extra.len(), 0);
    assert_eq!(v.extra.len(), 0);
}

#[test]
fn a_master_with_empty_lists_has_no_such_fields() {
    let xml = "<ENVELOPE><TALLYMESSAGE><STOCKITEM NAME=\"Pen\"><BASEUNITS>Nos</BASEUNITS>\
        <BATCHALLOCATIONS.LIST>     </BATCHALLOCATIONS.LIST><GSTDETAILS.LIST>     </GSTDETAILS.LIST>\
        </STOCKITEM></TALLYMESSAGE></ENVELOPE>";
    let parsed = parse_import_masters_bytes(xml.as_bytes()).unwrap();
    let tags: Vec<&str> = parsed.masters[0]
        .extra
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(tags, ["BASEUNITS"]);
}

#[test]
fn a_quantity_in_two_units_keeps_both() {
    let q = parse_quantity("OPENINGBALANCE", " 30 Nos =  3 Box").unwrap();
    assert_eq!(q.qty.0, Decimal::from(30));
    assert_eq!(q.unit, "Nos =  3 Box");
}
