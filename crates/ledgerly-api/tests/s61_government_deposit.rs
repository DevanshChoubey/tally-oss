//! Round s61: the due date of tax an office of the Government deducted, from how it deposits.
//!
//! provenance: derived from Income-tax Rules 1962 r.30(1) (wm.incometaxindia.gov.in/w/rule-30-7,
//! read 2026-12-08; cited in `ledgerly-tds/tests/s61_government_deposit.rs`): without an
//! income-tax challan the same day; with one, seven days from the end of the month. 700.00
//! deducted on 1-8-2025 (s.194C, 2% of 35,000.00) is due 1-8-2025 or 7-9-2025.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_core::Outcome;
use s25_tds_fixture::*;
use time::macros::date;

fn government(challan: Option<bool>) -> (tempfile::TempDir, Api) {
    let mut details = deductor();
    details.office = DeductorOffice::Government;
    details.government_challan = challan;
    let (dir, mut api) = tds_file_with(&company(), &details);
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    (dir, api)
}

fn due(api: &Api) -> Outcome<time::Date> {
    match api.pending_deductions(TaxKind::Tds).unwrap() {
        Outcome::Value(p) => {
            assert_eq!(p.len(), 1);
            assert_eq!(p[0].pending, rs(700));
            p[0].due.clone()
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn without_a_challan_it_is_due_the_day_it_was_deducted() {
    let (_dir, api) = government(Some(false));
    assert_eq!(due(&api), Outcome::Value(date!(2025 - 08 - 01)));
}

#[test]
fn with_a_challan_it_is_due_seven_days_after_the_month() {
    let (_dir, api) = government(Some(true));
    assert_eq!(due(&api), Outcome::Value(date!(2025 - 09 - 07)));
}

#[test]
fn unanswered_it_is_not_worked_out() {
    let (_dir, api) = government(None);
    match due(&api) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("challan"), "{}", u.reason),
        Outcome::Value(d) => panic!("{d}"),
    }
}
