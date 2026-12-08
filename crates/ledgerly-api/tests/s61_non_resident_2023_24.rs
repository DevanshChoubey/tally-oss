//! Round s61: a 2023-24 sum to a party outside India through the API takes the Finance Act 2023
//! Part II rate and the party's s.206AB answer for 2023-24, never the answer for another year.
//!
//! provenance: derived from the Finance Act 2023 First Schedule Part II item 1(b)(ii)(N), the
//! whole of the other income of a non-resident other than a company, 30 per cent, and s.2(12),
//! Health and Education Cess 4% (wm.incometaxindia.gov.in/w/first-schedule-102 and
//! incometaxindia.gov.in/finance-acts, read 2026-12-08; cited in
//! `ledgerly-tds/tests/s61_non_resident_2023_24.rs`): 1,00,000 x 30% = 30,000.00, cess 1,200.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome, TdsWorking};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, Paise};
use s25_tds_fixture::*;
use time::macros::date;

fn abroad() -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2023 - 04 - 01);
    let (dir, mut api) = tds_file_with(&company, &deductor());
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    "United Arab Emirates".clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    assert_eq!(
        api.set_tds_non_resident(
            BUILDER,
            NonResidentAnswers {
                income: Some(NonResidentIncome::OtherIncome),
                treaty_claimed: Some(false),
                within_surcharge_threshold: Some(true),
                past_threshold: None,
            },
        )
        .unwrap(),
        Outcome::Value(())
    );
    (dir, api)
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

#[test]
fn a_2023_24_sum_abroad_takes_the_finance_act_2023_rate() {
    let (_dir, mut api) = abroad();
    api.set_tds_non_filer(BUILDER, 2023, Some(false)).unwrap();
    match working(&api) {
        Outcome::Value(Some(w)) => assert_eq!(w.total_tax, Paise::new(3_120_000)),
        other @ (Outcome::Value(None) | Outcome::Unsupported(_)) => panic!("{other:?}"),
    }
}

#[test]
fn the_2024_25_answer_is_not_read_for_a_2023_24_sum_abroad() {
    let (_dir, mut api) = abroad();
    api.set_tds_non_filer(BUILDER, 2024, Some(false)).unwrap();
    assert!(matches!(working(&api), Outcome::Unsupported(_)));
}

/// The Form 27Q return of a 2023-24 quarter lists the row: Protean's Form 27Q file format version
/// 7.5 (tinpan.proteantech.in/downloads/e-tds/, read 2026-12-08) takes statements for any
/// financial year from 2007-08 (field 17 of the batch header), and the codes a row here takes
/// (section 195, nature of remittance 99, remark C, field 49) carry no later "applicable from".
/// The sum abroad is not a Form 26Q row.
#[test]
fn the_2023_24_form_27q_return_lists_the_row_and_form_26q_does_not() {
    let (_dir, mut api) = abroad();
    api.set_tds_non_filer(BUILDER, 2023, Some(false)).unwrap();
    let v = applied(
        &api,
        journal(1, date!(2023 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    match api.non_resident_return(2023, 2).unwrap() {
        Outcome::Value(r) => {
            assert_eq!(r.form, "Form 27Q");
            assert_eq!(r.deductees.len(), 1);
            assert_eq!(r.deductees.first().unwrap().tax, Paise::new(3_120_000));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    match api.quarterly_return(TaxKind::Tds, 2023, 2).unwrap() {
        Outcome::Value(r) => {
            assert_eq!(r.form, "Form 26Q");
            assert_eq!(r.deductees.len(), 0);
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}
