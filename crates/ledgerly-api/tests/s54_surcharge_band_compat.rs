//! Round s54: answers for a party outside India saved before the surcharge band was asked still
//! read, with no band answered, so a stored "not within the first threshold" stays refused until
//! the band is answered (never mapped to a band).
//!
//! Provenance: the stored shape is the JSON `serde_json` wrote for `NonResidentAnswers` before
//! round s54 (`income`, `treaty_claimed`, `within_surcharge_threshold`; `snake_case` income name),
//! as `ledgerly-api/src/tds/masters.rs` keeps a deductee role.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome, SurchargeBand};

#[test]
fn answers_saved_before_the_band_read_with_no_band() {
    let old =
        r#"{"income":"other_income","treaty_claimed":false,"within_surcharge_threshold":false}"#;
    let read: NonResidentAnswers = serde_json::from_str(old).unwrap();
    assert_eq!(
        read,
        NonResidentAnswers {
            income: Some(NonResidentIncome::OtherIncome),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(false),
            past_threshold: None,
        }
    );
}

#[test]
fn a_band_is_written_and_read_back() {
    let a = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(false),
        past_threshold: Some(SurchargeBand::Over10Crore),
    };
    let text = serde_json::to_string(&a).unwrap();
    assert!(
        text.contains(r#""past_threshold":"over10_crore""#),
        "{text}"
    );
    assert_eq!(
        serde_json::from_str::<NonResidentAnswers>(&text).unwrap(),
        a
    );
}
