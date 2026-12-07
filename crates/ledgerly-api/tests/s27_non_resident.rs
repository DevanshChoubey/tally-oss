//! S27: TDS for a party whose address is outside India: never worked at the resident rate; worked
//! under s.195 once the party's answers are in, refused until then.
//!
//! Provenance: `derived` from the Income-tax Act 1961 on incometaxindia.gov.in/income-tax-act,
//! as amended by the Finance Act 2024 (No. 2), read 2026-12-01 in the built-in browser: s.194C(1)
//! applies to "any sum to any resident"; a sum to a non-resident is under s.195, whose rates the
//! pack does not hold. Whether a party is resident (s.6) is a fact outside the books; an address
//! outside India is the one sign the books carry, so such a party is refused, never worked at
//! the resident rate. An address in India, or none, is worked as before (the nature is for
//! residents; see `design/PARITY-GAPS.md`).
//!
//! Seen failing: `a_party_with_an_address_outside_india_is_refused` failed with the working at
//! s.194C's 2% (2,000.00) for a party in the United States of America. Once s.195 was built it
//! failed again (the unanswered refusal's reason no longer named s.195) and the engine's reason
//! was made to name the provision; the test is unchanged.
//! `an_unlisted_country_is_refused_even_with_the_answers_given` failed with a s.195 working at
//! 30% for a party in "Indea" once answered; an unlisted name is now refused outright.
//! `a_s195_row_goes_in_27q_not_26q_and_stays_there` replaces `the_26q_return_refuses_a_s195_row`,
//! which asserted the 26Q return refused while Form 27Q was not built; the row is still kept out
//! of 26Q, and the test now also checks 27Q holds it. Break-checked: with the return's split
//! between 26Q and 27Q rows off, it failed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{LedgerId, Outcome};
use s25_tds_fixture::*;
use time::macros::date;

/// `party`'s address country set to `country`.
fn living_in(api: &mut Api, party: LedgerId, country: &str) {
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&party).unwrap().clone();
    country.clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn working(api: &Api) -> Outcome<Option<ledgerly_api::tds::rules::TdsWorking>> {
    api.tds_working(&journal(
        1,
        date!(2025 - 08 - 01),
        CONTRACT,
        BUILDER,
        100_000,
    ))
    .unwrap()
}

#[test]
fn a_party_with_an_address_outside_india_is_refused() {
    let (_dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "United States of America");
    let Outcome::Unsupported(u) = working(&api) else {
        panic!("expected a refusal");
    };
    assert!(u.reason.contains("s.195"), "{u:?}");
}

#[test]
fn a_country_name_not_on_the_list_is_not_taken_as_india() {
    // Checked by breaking the code: with an unlisted name taken as India, it got a working.
    let (_dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "Indea");
    assert!(matches!(working(&api), Outcome::Unsupported(_)));
}

#[test]
fn an_unlisted_country_is_refused_even_with_the_answers_given() {
    // A misspelt "India" must not be worked at the s.195 rate: the books cannot tell a typo from
    // a country outside India, so only a country on the list is taken as outside India.
    let (_dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "Indea");
    assert_eq!(
        api.set_tds_non_resident(BUILDER, answered()).unwrap(),
        Outcome::Value(())
    );
    let Outcome::Unsupported(u) = working(&api) else {
        panic!("expected a refusal, got {:?}", working(&api));
    };
    assert!(u.what.contains("country"), "{u:?}");
}

#[test]
fn a_party_in_india_or_with_no_country_is_worked() {
    // provenance: derived — s.194C(1)(ii) 2% for a firm on 1 August 2025; 1,00,000 x 2% =
    // 2,000.00.
    for country in ["", "India", "india"] {
        let (_dir, mut api) = tds_file();
        living_in(&mut api, BUILDER, country);
        let Outcome::Value(Some(w)) = working(&api) else {
            panic!("expected a working for {country:?}");
        };
        assert_eq!(w.total_tax, rs(2_000), "{country:?}");
    }
}

// s.195 for a party outside India. Provenance: derived from Part II of the First Schedule to
// the Finance Act 2025 (read 2026-12-01; see ledgerly-tds/tests/s27_non_resident.rs): a firm,
// "the whole of the other income" 30%, surcharge nil within one crore rupees, cess 4%:
// 1,00,000 x 30% = 30,000; cess 1,200; deducted 31,200.
//
// Break-checked (written with the code, so not seen failing first): with the s.195 branch
// skipped, the first five below and the 26Q test failed; with the stored answers ignored and a
// non-deductee's answers accepted, the working, posting, 26Q and non-deductee tests failed;
// with the return's s.195 check off, the 26Q test failed.

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};

fn answered() -> NonResidentAnswers {
    NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    }
}

fn abroad_and_answered() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "United States of America");
    assert_eq!(
        api.set_tds_non_resident(BUILDER, answered()).unwrap(),
        Outcome::Value(())
    );
    (dir, api)
}

#[test]
fn an_answered_party_outside_india_is_worked_under_s195_with_cess() {
    let (_dir, api) = abroad_and_answered();
    let Outcome::Value(Some(w)) = working(&api) else {
        panic!("expected a working, got {:?}", working(&api));
    };
    assert_eq!(w.section, "195");
    assert_eq!(w.total_tax, rs(31_200));
    let nr = w.non_resident.expect("the s.195 working is kept");
    assert_eq!(nr.income_tax, rs(30_000));
    assert_eq!(nr.cess, rs(1_200));
}

#[test]
fn an_unanswered_party_outside_india_is_asked_the_kind_of_income() {
    let (_dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "United States of America");
    let Outcome::Unsupported(u) = working(&api) else {
        panic!("expected a refusal");
    };
    assert!(u.what.contains("195: the kind of income"), "{u:?}");
}

#[test]
fn applying_posts_tax_and_cess_to_the_duty_ledger() {
    let (_dir, api) = abroad_and_answered();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(ledgerly_core::SignedAmount::cr(rs(31_200)))
    );
    assert_eq!(
        amount_on(&v, BUILDER),
        Some(ledgerly_core::SignedAmount::cr(rs(68_800)))
    );
}

/// Replaces `the_26q_return_refuses_a_s195_row` now that Form 27Q is built: the s.195 row is
/// left out of Form 26Q (as before, it never reaches it) and held by Form 27Q, and a later
/// change of the party's address does not move it, since the voucher keeps its working.
#[test]
fn a_s195_row_goes_in_27q_not_26q_and_stays_there() {
    let (_dir, mut api) = abroad_and_answered();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    for country in ["United States of America", "India"] {
        living_in(&mut api, BUILDER, country);
        let Outcome::Value(home) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
            panic!("expected the 26Q return");
        };
        assert!(home.deductees.is_empty(), "{country}: {:?}", home.deductees);
        assert_eq!(home.form, "Form 26Q");
        let Outcome::Value(abroad) = api.non_resident_return(2025, 2).unwrap() else {
            panic!("expected the 27Q return");
        };
        assert_eq!(abroad.form, "Form 27Q");
        assert_eq!(abroad.deductees.len(), 1, "{country}");
        let row = &abroad.deductees[0];
        assert_eq!((row.section.as_str(), row.tax), ("195", rs(31_200)));
        let a = row.abroad.as_ref().unwrap();
        assert_eq!((a.income_tax, a.cess), (rs(30_000), rs(1_200)));
        assert_eq!(a.country, country);
    }
}

#[test]
fn answers_on_a_ledger_that_is_not_a_deductee_are_refused() {
    let (_dir, mut api) = tds_file();
    assert!(matches!(
        api.set_tds_non_resident(CONTRACT, answered()).unwrap(),
        Outcome::Unsupported(_)
    ));
}
