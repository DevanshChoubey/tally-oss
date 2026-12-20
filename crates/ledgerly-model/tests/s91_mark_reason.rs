//! Round s91: a purchase line's mark "ineligible for input credit" may carry a reason. The reason
//! is optional when read, so a line stored before it opens as it was, and it is left out of the
//! stored form while unset, so a saved line keeps its bytes.
//!
//! Provenance: derived. The JSON strings below are the stored forms of a line before and after the
//! field: the old form has the keys `ledger`, `amount`, `bills`, `cost`, `bank` and
//! `ineligible_itc` (see `s65_line_rare_stored_form.rs`), the new one adds `ineligible_reason`.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_model::{ItcMarkReason, LedgerLine};

const OLD_MARKED: &str = r#"{"ledger":8,"amount":{"amount":600000,"side":"Dr"},"bills":[],"cost":[],"bank":null,"ineligible_itc":true}"#;

const WITH_REASON: &str = r#"{"ledger":8,"amount":{"amount":600000,"side":"Dr"},"bills":[],"cost":[],"bank":null,"ineligible_itc":true,"ineligible_reason":"TimeLimit"}"#;

#[test]
fn a_line_stored_before_the_reason_opens_without_one() {
    let line: LedgerLine = serde_json::from_str(OLD_MARKED).unwrap();
    assert_eq!(line.rare.ineligible_itc, Some(true));
    assert_eq!(line.rare.ineligible_reason, None);
}

#[test]
fn a_line_without_a_reason_is_written_as_it_was() {
    let line: LedgerLine = serde_json::from_str(OLD_MARKED).unwrap();
    let written = serde_json::to_value(&line).unwrap();
    let given: serde_json::Value = serde_json::from_str(OLD_MARKED).unwrap();
    assert_eq!(written, given);
}

#[test]
fn a_reason_is_stored_and_read_back() {
    let line: LedgerLine = serde_json::from_str(WITH_REASON).unwrap();
    assert_eq!(line.rare.ineligible_reason, Some(ItcMarkReason::TimeLimit));
    let written = serde_json::to_value(&line).unwrap();
    let given: serde_json::Value = serde_json::from_str(WITH_REASON).unwrap();
    assert_eq!(written, given);
}
