//! Round s111: a rejection voucher comes in under the name the help gives it.
//!
//! Provenance: `derived`. The help writes "Rejections In"
//! (<https://help.tallysolutions.com/sales-return-tally/>, read 2026-12-25) and "Rejections Out"
//! (<https://help.tallysolutions.com/receipt-note/>, read 2026-12-25), the names our export writes
//! too, so a file with them must come in as those kinds.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Outcome;
use ledgerly_model::BaseVoucherKind;
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::import_export_file;
use time::macros::date;

fn kind_of_type_under(parent: &str) -> BaseVoucherKind {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>\
         <VOUCHERTYPE NAME=\"Goods back\"><GUID>vt-1</GUID><ALTERID>1</ALTERID>\
         <NAME>Goods back</NAME><PARENT>{parent}</PARENT></VOUCHERTYPE>\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    let period = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    let got = import_export_file(xml.as_bytes(), "books.xml", period)
        .unwrap_or_else(|e| panic!("{parent}: {e}"));
    let Outcome::Value(imported) = got else {
        panic!("{parent}: refused");
    };
    imported
        .events
        .iter()
        .find_map(|e| {
            if let Event::MasterCreated(ledgerly_model::MasterSnapshot::VoucherType(t)) = e
                && t.name == "Goods back"
            {
                Some(t.base)
            } else {
                None
            }
        })
        .unwrap()
}

#[test]
fn rejections_in_and_out_come_in_under_the_names_of_the_help() {
    for name in ["Rejections In", "Rejection In"] {
        assert_eq!(kind_of_type_under(name), BaseVoucherKind::RejectionIn);
    }
    for name in ["Rejections Out", "Rejection Out"] {
        assert_eq!(kind_of_type_under(name), BaseVoucherKind::RejectionOut);
    }
}
