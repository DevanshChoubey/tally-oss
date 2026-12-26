//! Round s111: a whole company's export (masters and vouchers in one file).
//!
//! Provenance: `derived`. The export is invented, in the shape of the help's samples
//! (<https://help.tallysolutions.com/sample-xml/> and
//! <https://help.tallysolutions.com/tally-prime-integration-using-json-1/>, read 2026-12-25).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Outcome, Period};
use ledgerly_model::{MasterSnapshot, ValuationMethod};
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use time::macros::date;

fn import(attributes: &str) -> Outcome<ImportedTally> {
    let xml = format!(
        "<ENVELOPE><BODY><DATA><TALLYMESSAGE>\
         <UNIT NAME=\"nos\"><GUID>u</GUID><ALTERID>1</ALTERID><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
         <ORIGINALNAME>nos</ORIGINALNAME><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
         <STOCKITEM NAME=\"Pump\"><GUID>i</GUID><ALTERID>1</ALTERID>\
         <PARENT>&#4; Primary</PARENT><COSTINGMETHOD>Avg. Cost</COSTINGMETHOD>\
         <BASEUNITS>nos</BASEUNITS></STOCKITEM>\
         <LEDGER NAME=\"Rent\"><GUID>l1</GUID><ALTERID>1</ALTERID>\
         <PARENT>Indirect Expenses</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Till\"><GUID>l2</GUID><ALTERID>1</ALTERID>\
         <PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
         <VOUCHERTYPE NAME=\"Payment\"><GUID>t</GUID><ALTERID>1</ALTERID></VOUCHERTYPE>\
         <VOUCHER VCHTYPE=\"Payment\" {attributes}><GUID>v</GUID><DATE>20260510</DATE>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>No</ISINVOICE>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Rent</LEDGERNAME><AMOUNT>-50.00</AMOUNT>\
         </ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Till</LEDGERNAME>\
         <AMOUNT>50.00</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER>\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    let period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    import_export_file(xml.as_bytes(), "books.xml", period).unwrap()
}

#[test]
fn an_item_costed_at_avg_cost_does_not_stop_the_import() {
    let Outcome::Value(imported) = import("ACTION=\"Create\"") else {
        panic!("the file is imported")
    };
    let methods: Vec<_> = imported
        .events
        .iter()
        .filter_map(|e| {
            if let Event::MasterCreated(MasterSnapshot::StockItem(i)) = e {
                Some(i.valuation)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(methods, [ValuationMethod::AverageCost]);
}

#[test]
fn a_deleted_voucher_is_not_taken_as_a_payment() {
    // One voucher that is not taken stops nothing else: it is left out by name (the whole file was
    // refused until the import's rules were joined).
    let Outcome::Value(got) = import("ACTION=\"Delete\"") else {
        panic!("the rest of the file is imported")
    };
    assert_eq!(got.left_out.len(), 1);
    let why = &got.left_out[0].reason;
    assert!(why.contains("ACTION Delete"), "{why}");
    let posted = |e: &Event| matches!(e, Event::VoucherPosted(_));
    assert!(!got.events.iter().any(posted));
}
