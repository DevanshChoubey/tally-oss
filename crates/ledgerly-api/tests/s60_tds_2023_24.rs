//! Round s60: a 2023-24 voucher through the API takes the 2023-24 rule and the party's answer for
//! 2023-24, never the answer for another year.
//!
//! provenance: derived from s.194C and s.206AB as they stood in 2023
//! (wm.incometaxindia.gov.in/w/section-194c-51 and section-206ab-2, read 2026-12-08; cited in
//! `ledgerly-tds/tests/s60_fy_2023_24.rs`): 2% to a party other than an individual or HUF; for
//! a specified person the higher of twice the rate and 5%.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::TdsWorking;
use ledgerly_core::{Outcome, Paise};
use s25_tds_fixture::*;
use time::macros::date;

fn file() -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2023 - 04 - 01);
    tds_file_with(&company, &deductor())
}

fn working(api: &Api) -> Outcome<Option<TdsWorking>> {
    api.tds_working(&journal(
        1,
        date!(2023 - 08 - 01),
        CONTRACT,
        BUILDER,
        100_000,
    ))
    .unwrap()
}

fn tax(api: &Api) -> Paise {
    match working(api) {
        Outcome::Value(Some(w)) => w.total_tax,
        Outcome::Value(None) => panic!("no TDS on the voucher"),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_2023_24_contract_takes_the_2023_24_rate_and_answer() {
    let (_dir, mut api) = file();
    // Answered for 2023-24 only: 1,00,000 x 2% = 2,000.00.
    api.set_tds_non_filer(BUILDER, 2023, Some(false)).unwrap();
    assert_eq!(tax(&api), Paise::new(200_000));
    // A specified person in 2023-24: higher of 4% and 5%; 1,00,000 x 5% = 5,000.00.
    api.set_tds_non_filer(BUILDER, 2023, Some(true)).unwrap();
    assert_eq!(tax(&api), Paise::new(500_000));
}

#[test]
fn the_answer_for_2024_25_is_not_read_for_2023_24() {
    let (_dir, mut api) = file();
    api.set_tds_non_filer(BUILDER, 2024, Some(false)).unwrap();
    assert!(matches!(working(&api), Outcome::Unsupported(_)));
}

/// Round s61 opened the 2023-24 statements (Protean's Form 26Q format v7.8 takes any year from
/// 2007-08; `s61_statements_2023_24.rs`): this assertion moved from Q2 of 2023-24, refused until
/// then, to Q4 of 2022-23, the last quarter before Ledgerly's rules start.
#[test]
fn a_statement_before_2023_24_is_refused() {
    let (_dir, api) = file();
    assert!(
        api.quarterly_return(TaxKind::Tds, 2022, 4)
            .unwrap()
            .is_unsupported()
    );
    assert!(matches!(
        api.quarterly_return(TaxKind::Tds, 2023, 2).unwrap(),
        Outcome::Value(_)
    ));
}
