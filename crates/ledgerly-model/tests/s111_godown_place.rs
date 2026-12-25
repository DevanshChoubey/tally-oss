//! Round s111: a godown stored before it could say which GSTIN it is under reads, and is written,
//! as it was, so the audit chain over it still holds.
//!
//! Provenance: `derived`: the first text is the form a godown had before the field existed.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Gstin, StateCode};
use ledgerly_model::{Godown, GodownPlace};

#[test]
fn a_godown_stored_before_the_field_is_unchanged() {
    let old = r#"{"id":2,"name":"Pune Store","parent":null,"tally":null}"#;
    let mut godown: Godown = serde_json::from_str(old).unwrap();
    assert_eq!(godown.gst_place, None);
    assert_eq!(serde_json::to_string(&godown).unwrap(), old);
    for place in [
        GodownPlace::Registration(Gstin::parse("27ABCDE1234F1Z0").unwrap()),
        GodownPlace::Unregistered(StateCode::new(33).unwrap()),
        GodownPlace::ThirdParty,
    ] {
        godown.gst_place = Some(place);
        let text = serde_json::to_string(&godown).unwrap();
        assert_eq!(serde_json::from_str::<Godown>(&text).unwrap(), godown);
    }
}
