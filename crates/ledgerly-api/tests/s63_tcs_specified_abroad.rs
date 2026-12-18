//! Round s63 (coordinator ruling 2026-12-08): TCS at the s.206CCA rate on a buyer outside India.
//!
//! provenance: derived from 1961 s.206CCA(3) as substituted by the Finance Act 2023 w.e.f.
//! 1-4-2023 (wm.incometaxindia.gov.in/w/section-206cca-2, read 2026-12-08 in the browser pane):
//! "Provided that the specified person shall not include— (i) a non-resident who does not have
//! a permanent establishment in India; ...". The books do not record whether a buyer outside India
//! has one, so a buyer the books place outside India and answered "specified person: Yes" cannot
//! be collected from at the higher rate: the TCS is refused, naming the reason, as TDS refuses
//! s.206AB on a sum to a non-resident. The section was omitted from 1-4-2025, so the question
//! only arises before then.
//!
//! Controls (they pass before the change too): the same buyer answered "No" is collected at the
//! s.206C(1) scrap rate, 1% (1,00,000 x 1% = 1,000.00); a buyer in India answered "Yes" at the
//! higher of twice the rate and 5% (1,00,000 x 5% = 5,000.00), as in `s61_statements_2023_24.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::masters::TcsSurchargeAnswer;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
use time::Date;
use time::macros::date;

fn file(country: &str, year: i32, specified: bool) -> (tempfile::TempDir, Api) {
    let mut details = deductor();
    details.seller_years.insert(2023, false);
    details.seller_years.insert(2024, false);
    let mut company = company();
    company.books_begin = date!(2023 - 04 - 01);
    let (dir, mut api) = tds_file_with(&company, &details);
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&SCRAP_BUYER).unwrap().clone();
    country.clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("setup: altering the buyer's address: {u:?}"),
    }
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, year, Some(specified))
            .unwrap(),
        Outcome::Value(())
    );
    (dir, api)
}

fn sale(on: Date) -> Voucher {
    let mut sale: Voucher = voucher(
        1,
        BaseVoucherKind::Sales,
        on,
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    sale.party = Some(SCRAP_BUYER);
    sale
}

fn tax(api: &Api, on: Date) -> Outcome<ledgerly_core::Paise> {
    match api.apply_tcs(sale(on)).unwrap() {
        Outcome::Value(v) => {
            let duty = amount_on(&v, TCS_ANY).unwrap();
            assert_eq!(duty.side, ledgerly_core::DrCr::Cr);
            Outcome::Value(duty.amount)
        }
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    }
}

fn refused_for_permanent_establishment(o: Outcome<ledgerly_core::Paise>) {
    match o {
        Outcome::Unsupported(u) => assert!(u.reason.contains("permanent establishment"), "{u:?}"),
        Outcome::Value(t) => panic!("collected {t:?}"),
    }
}

#[test]
fn a_buyer_outside_india_answered_specified_is_refused_in_2023_24() {
    let (_dir, api) = file("United Arab Emirates", 2023, true);
    refused_for_permanent_establishment(tax(&api, date!(2023 - 08 - 01)));
}

#[test]
fn a_buyer_outside_india_answered_specified_is_refused_in_2024_25() {
    let (_dir, api) = file("United Arab Emirates", 2024, true);
    refused_for_permanent_establishment(tax(&api, date!(2024 - 08 - 01)));
}

#[test]
fn a_buyer_whose_country_is_not_on_the_list_answered_specified_is_refused() {
    let (_dir, api) = file("Atlantis", 2023, true);
    refused_for_permanent_establishment(tax(&api, date!(2023 - 08 - 01)));
}

/// Control, corrected in round s68: this expected Rs 1,000 (the rate alone), which left out the
/// 4% Health and Education Cess a non-resident buyer owes on tax collected (Finance Act 2023
/// s.2(12) and its proviso, which leaves out only a domestic company or a resident; read
/// 2026-12-18 at wm.incometaxindia.gov.in/w/section-2-132). Scrap 1% of Rs 1,00,000 = 1,000.00;
/// within Rs 50 lakh no surcharge; cess 4% of 1,000.00 = 40.00; total 1,040.00.
#[test]
fn a_buyer_outside_india_answered_not_specified_is_collected_at_the_rate_with_cess() {
    let (_dir, mut api) = file("United Arab Emirates", 2023, false);
    api.set_tcs_surcharge_answer(
        SCRAP_BUYER,
        2023,
        Some(TcsSurchargeAnswer {
            within_surcharge_threshold: true,
            past_threshold: None,
        }),
    )
    .unwrap();
    assert_eq!(tax(&api, date!(2023 - 08 - 01)), Outcome::Value(rs(1_040)));
}

/// Control.
#[test]
fn a_buyer_in_india_answered_specified_is_collected_at_the_higher_rate() {
    let (_dir, api) = file("India", 2023, true);
    assert_eq!(tax(&api, date!(2023 - 08 - 01)), Outcome::Value(rs(5_000)));
}
