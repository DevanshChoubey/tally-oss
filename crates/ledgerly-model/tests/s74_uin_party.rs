//! Round s74: the party's optional UIN. Old company files carry no `uin` key and must open with
//! `None`; a stored party without a UIN must write exactly the bytes it wrote before.
//!
//! Provenance: derived. The UIN layout is the `22YYAAA99999UN*` (see `ledgerly_core::Uin`) (registration FAQ section 2.2
//! MF-15, <https://cbic-gst.gov.in/pdf/faq-manual/faqs-registration-part2.pdf>, read 2026-12-20);
//! the number below is made up to it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_core::Uin;
use ledgerly_model::{Address, PartyDetails, RegistrationType};

fn party(uin: Option<&str>) -> PartyDetails {
    PartyDetails {
        registration: RegistrationType::Uin,
        gstin: None,
        pan: None,
        state: None,
        address: Address::default(),
        price_level: None,
        uin: uin.map(|u| Uin::parse(u).unwrap()),
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    }
}

#[test]
fn a_party_without_a_uin_writes_no_uin_key_and_an_old_file_reads_back_with_none() {
    let old = party(None);
    let text = serde_json::to_string(&old).unwrap();
    assert!(!text.contains("uin"), "{text}");
    // An old file's party has no `uin` key at all: the same text decodes with `None`.
    let back: PartyDetails = serde_json::from_str(&text).unwrap();
    assert_eq!(back, old);
    assert_eq!(back.uin, None);
}

#[test]
fn a_uin_is_stored_as_text_and_read_back() {
    let with = party(Some("0724XYZ00124UN2"));
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains(r#""uin":"0724XYZ00124UN2""#), "{text}");
    let back: PartyDetails = serde_json::from_str(&text).unwrap();
    assert_eq!(back, with);
}

#[test]
fn a_stored_uin_that_is_not_a_uin_is_refused_on_reading() {
    let text = serde_json::to_string(&party(Some("0724XYZ00124UN2"))).unwrap();
    let bad = text.replace("0724XYZ00124UN2", "29ABCDE1234F1ZW");
    assert!(serde_json::from_str::<PartyDetails>(&bad).is_err());
}
