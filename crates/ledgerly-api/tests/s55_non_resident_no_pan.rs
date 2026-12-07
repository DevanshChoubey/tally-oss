//! Round s55: a sum of other income to a non-resident without a PAN is deducted, and its Form
//! 27Q / Form 144 row reports the missing PAN (law list item 6).
//!
//! Provenance (`derived`; read 2026-12-08 in the browser pane, wm.incometaxindia.gov.in): 1961
//! s.206AA(1) (/w/section-206aa-16) and the 2025 Act s.397(2)(b)(i) (/w/section-397-6) deduct
//! without a PAN at the higher of the provision's rate, the rates in force and 20%; s.195 (2025
//! s.393(2) Sl. 17) deducts at the rates in force, for a firm's other income 30% plus cess 4%
//! (Part II of the First Schedule; `ledgerly-tds/tests/s55_non_resident_no_pan.rs`). 30% is above
//! 20%, so Rao Consultants (a firm, no PAN) in the United Arab Emirates bears on 1,00,000.00:
//! 30,000.00 + 1,200.00 = 31,200.00, the same as with a PAN. The row has no PAN to give, so it
//! reads `PANNOTAVBL` and its basis "no PAN". The statement file asks, with that remark, for the
//! payee's address, e-mail, phone and tax number abroad, which are not recorded, so it is refused
//! (`ledgerly-tds` `check_reason`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome, RateBasis};
use ledgerly_api::{Api, Command};
use ledgerly_core::{LedgerId, Outcome};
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

fn abroad_without_pan(on: time::Date) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    living_in(&mut api, CONSULTANT_NO_PAN, "United Arab Emirates");
    assert_eq!(
        api.set_tds_non_resident(
            CONSULTANT_NO_PAN,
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
    let v = applied(
        &api,
        journal(1, on, PROFESSIONAL, CONSULTANT_NO_PAN, 100_000),
    );
    post(&mut api, v);
    (dir, api)
}

#[test]
fn other_income_to_a_non_resident_without_a_pan_is_deducted_and_reported_so() {
    for (on, fy, q) in [
        (date!(2025 - 08 - 01), 2025, 2),
        (date!(2026 - 05 - 04), 2026, 1),
    ] {
        let (_dir, api) = abroad_without_pan(on);
        let Outcome::Value(abroad) = api.non_resident_return(fy, q).unwrap() else {
            panic!("{on}: the return is refused")
        };
        assert_eq!(abroad.deductees.len(), 1, "{on}");
        let row = &abroad.deductees[0];
        assert_eq!(row.party, Some(CONSULTANT_NO_PAN));
        assert_eq!(row.pan, "PANNOTAVBL");
        assert_eq!(row.rate_basis, RateBasis::NoPan, "{on}");
        assert_eq!(row.tax, rs(31_200), "{on}");
    }
}
