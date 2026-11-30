//! S27: TDS on a resident nature is refused for a party whose address is outside India.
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
//! s.194C's 2% (2,000.00) for a party in the United States of America.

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
