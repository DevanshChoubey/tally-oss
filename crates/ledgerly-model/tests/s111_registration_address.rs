//! Round s111: the address kept with a further GSTIN, and the stored form without one.
//!
//! provenance: derived. CGST Rules, rule 46(a): the invoice shows the "name, address and Goods and
//! Services Tax Identification Number of the supplier"
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25), and
//! CGST Act s.25(4) makes each registration a distinct person, so the address is of the GSTIN the
//! document is issued under. The audit chain holds the stored company record, so a record without
//! the new field has to read and write as it did.

#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Gstin, StateCode};
use ledgerly_model::{Address, GstRegistration};
use time::macros::date;

fn registration(address: Option<Address>) -> GstRegistration {
    GstRegistration {
        gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
        state: StateCode::new(29).unwrap(),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address,
    }
}

#[test]
fn a_registration_with_no_address_is_stored_as_it_was_before_addresses_were_kept() {
    let own = registration(None);
    let written = serde_json::to_value(&own).unwrap();
    let keys: Vec<&String> = written.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 4, "{keys:?}");
    for key in ["gstin", "state", "effective_from", "composition"] {
        assert!(written.get(key).is_some(), "{key}: {keys:?}");
    }
    let read: GstRegistration = serde_json::from_value(written).unwrap();
    assert_eq!(read, own);
}

#[test]
fn an_address_is_read_back_as_it_was_kept() {
    let own = registration(Some(Address {
        lines: vec!["5 Dock Road".to_owned(), "Mumbai".to_owned()],
        pincode: Some("400069".to_owned()),
        ..Address::default()
    }));
    let text = serde_json::to_string(&own).unwrap();
    assert_eq!(serde_json::from_str::<GstRegistration>(&text).unwrap(), own);
}
