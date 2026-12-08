//! Round s55: a non-resident working stored before the `without_pan` mark (round s55) still reads,
//! as worked with a PAN (before round s55 a payee without a PAN was refused, so every stored
//! working had one).
//!
//! Provenance: the stored shape is the JSON `serde_json` writes for the TDS working
//! (`ledgerly-api/src/tds/voucher.rs`, `json`); the working of round s54 had every field of
//! today's but `without_pan`, so the old shape is today's with that key taken out.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::tds::rules::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, NonResidentWorking,
    deduct_non_resident,
};
use ledgerly_core::{Outcome, Paise};
use time::macros::date;

#[test]
fn a_working_stored_before_the_mark_reads_as_with_a_pan() {
    let input = NonResidentInput {
        date: date!(2025 - 09 - 10),
        deductee: DeducteeType::Firm,
        amount: Paise::new(10_000_000),
        pan_furnished: true,
        year_so_far: Paise::new(0),
        answers: NonResidentAnswers {
            income: Some(NonResidentIncome::OtherIncome),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
        non_filer: Some(false),
    };
    let Ok(Outcome::Value(working)) = deduct_non_resident(&input) else {
        panic!("worked")
    };
    let mut stored = serde_json::to_value(&working).unwrap();
    let removed = stored.as_object_mut().unwrap().remove("without_pan");
    assert_eq!(removed, Some(serde_json::Value::Bool(false)));
    let read: NonResidentWorking = serde_json::from_value(stored).unwrap();
    assert_eq!(read, working);
    assert!(!read.without_pan);
}
