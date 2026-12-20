//! Round s100: the stored form of a ledger's closing values.
//!
//! Provenance: `derived`. With no closing value the field is left out of the stored form, so a
//! ledger record written before this round has the same bytes (and record hash) when read and
//! written back; a record without the field reads as an empty list.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_core::{GroupId, LedgerId, Paise, SignedAmount};
use ledgerly_model::{ClosingValue, Ledger};
use time::macros::date;

fn ledger(values: Vec<ClosingValue>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(1),
        name: "Godown stock".to_owned(),
        aliases: Vec::new(),
        group: Some(GroupId(2)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: values,
    }
}

#[test]
fn an_empty_list_is_left_out_and_reads_back_empty() {
    let json = serde_json::to_string(&ledger(Vec::new())).unwrap();
    assert!(!json.contains("closing_values"));
    let again = serde_json::to_string(&serde_json::from_str::<Ledger>(&json).unwrap()).unwrap();
    assert_eq!(again, json);
}

#[test]
fn a_value_is_stored_with_its_date_and_paise() {
    let with = ledger(vec![ClosingValue {
        date: date!(2026 - 03 - 31),
        amount: Paise::new(4_000_000),
    }]);
    let json = serde_json::to_string(&with).unwrap();
    assert!(json.contains("\"closing_values\":[{"));
    assert_eq!(serde_json::from_str::<Ledger>(&json).unwrap(), with);
}
