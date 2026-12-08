//! S51: the refusal of TDS on a voucher in a foreign currency says what rule 207 covers.
//!
//! Source: Income-tax Rules, rule 207 (incometaxindia.gov.in/w/rule-207-1, read 2026-12-07 in
//! the browser pane by round s51). Sub-rule (1) values TDS on income payable in foreign currency
//! at the telegraphic transfer buying rate "as on the date on which such tax is required to be
//! deducted" (the last published rate where none is published that day); sub-rule (2) applies it
//! only to income payable to an assessee outside India, or to or by a unit in an International
//! Financial Services Centre. So a deductee in India gets no rate from the rule, and for one
//! outside India the rate is kept (round s50) but how the party's foreign amount falls once tax
//! in rupees comes off it is not built (no worked example in the product's TDS pages, read
//! 2026-12-07 by round s50). Both stay refused, each with its own reason.
//!
//! Every company and figure here is a fictional fixture.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Rate};
use ledgerly_model::{ForexAmount, ForexTarget, LineForex, Voucher};
use ledgerly_tds::{NonResidentAnswers, NonResidentIncome};
use s25_tds_fixture::*;
use time::macros::date;

fn living_in(api: &mut Api, party: LedgerId, country: &str) {
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&party).unwrap().clone();
    country.clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// A contract bill of USD 1,000 at 83 (Rs 83,000) crediting the builder in dollars.
fn dollar_bill() -> Voucher {
    let mut v = journal(1, date!(2026 - 06 - 10), CONTRACT, BUILDER, 83_000);
    v.rare.forex = vec![LineForex {
        target: ForexTarget::Line(1),
        amount: ForexAmount {
            currency: CurrencyId(1),
            amount: Decimal::new(1000, 0),
            rate: Rate(Decimal::new(83, 0)),
        },
    }]
    .into();
    v
}

fn refusal(api: &Api) -> String {
    match api.tds_working(&dollar_bill()).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("working given: {w:?}"),
    }
}

// provenance: derived: rule 207(2) (module docs) covers a deductee outside India or an IFSC
// unit only; the builder's address is in India.
#[test]
fn a_deductee_in_india_is_told_the_rule_covers_only_parties_outside_india() {
    let (_dir, api) = tds_file();
    let why = refusal(&api);
    assert!(why.contains("rule 207"), "{why}");
    assert!(why.contains("outside India"), "{why}");
    assert!(
        why.contains("International Financial Services Centre"),
        "{why}"
    );
    // Even at a rate, taking tax in rupees off the party's foreign amount is not built.
    assert!(why.contains("amount in the foreign currency"), "{why}");
}

// provenance: derived: rule 207(1) (module docs) gives the rate for a party outside India; the
// rate is kept, the foreign amount's fall is what is not built.
#[test]
fn a_deductee_outside_india_is_told_what_is_not_built() {
    let (_dir, mut api) = tds_file();
    living_in(&mut api, BUILDER, "United States of America");
    let answers = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    };
    assert_eq!(
        api.set_tds_non_resident(BUILDER, answers).unwrap(),
        Outcome::Value(())
    );
    let why = refusal(&api);
    assert!(why.contains("telegraphic transfer buying rate"), "{why}");
    assert!(why.contains("Rates of exchange"), "{why}");
    assert!(why.contains("amount in the foreign currency"), "{why}");
}
