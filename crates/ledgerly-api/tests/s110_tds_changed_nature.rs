//! S110: a ledger given another nature of payment after bills were saved on it.
//!
//! Provenance: `derived`, by hand in each test from the rules `ledgerly-tds/src/pack.rs` cites,
//! for 2025-26: s.194J(1)(a) professional fees 10% above Rs 50,000 for the year; s.194C contracts
//! 2% for a firm above Rs 30,000 for one sum or Rs 1,00,000 for the year; s.194Q 0.1% of what the
//! year's purchases exceed Rs 50 lakh by. Shah Builders is a firm with a PAN.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{TDS_WORKING_KEY, stored_tds_working};
use ledgerly_core::{LedgerId, Outcome, SignedAmount};
use ledgerly_model::Voucher;
use s25_tds_fixture::*;
use time::macros::date;

fn role(api: &mut Api, ledger: LedgerId, nature: TdsNature) {
    assert_eq!(
        api.set_tds_ledger_role(ledger, Some(&TdsLedgerRole::Expense { nature }))
            .unwrap(),
        Outcome::Value(())
    );
}

/// The company as a buyer for 2025-26.
fn buyer_file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let mut details = deductor();
    details.buyer_years.insert(2025, true);
    api.set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap();
    (dir, api)
}

fn worked(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn an_old_bill_keeps_the_nature_it_was_worked_with() {
    // derived: professional fees 60,000 > 50,000: 10% = 6,000. The ledger then becomes purchase of
    // goods. Goods 55,00,000 from the same party: 0.1% of 55,00,000 - 50,00,000 is 500. With the
    // fees counted as goods the year would be 55,60,000 and the tax 560.
    let (_dir, mut api) = buyer_file();
    let fees = worked(
        &api,
        journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 60_000),
    );
    assert_eq!(amount_on(&fees, TDS_ANY), Some(SignedAmount::cr(rs(6_000))));
    post(&mut api, fees);
    role(&mut api, PROFESSIONAL, TdsNature::PurchaseOfGoods);
    let goods = worked(
        &api,
        journal(2, date!(2025 - 09 - 01), PROFESSIONAL, BUILDER, 5_500_000),
    );
    assert_eq!(amount_on(&goods, TDS_ANY), Some(SignedAmount::cr(rs(500))));
    let w = stored_tds_working(&goods).unwrap().unwrap();
    assert_eq!(w.year_total, rs(5_500_000));
}

#[test]
fn an_old_bill_with_no_working_is_read_with_the_nature_of_today() {
    // derived: the same bills, the first saved without a working (as one entered before the
    // ledger had a nature). Nothing says what it was but the ledger's nature today, goods: the
    // year is 55,60,000 and the tax 0.1% of 5,60,000 = 560.
    let (_dir, mut api) = buyer_file();
    let plain = journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 60_000);
    assert!(!plain.rare.extra.contains_key(TDS_WORKING_KEY));
    post(&mut api, plain);
    role(&mut api, PROFESSIONAL, TdsNature::PurchaseOfGoods);
    let goods = worked(
        &api,
        journal(2, date!(2025 - 09 - 01), PROFESSIONAL, BUILDER, 5_500_000),
    );
    assert_eq!(amount_on(&goods, TDS_ANY), Some(SignedAmount::cr(rs(560))));
}

#[test]
fn an_old_bill_within_its_limit_is_not_caught_up_under_another_nature() {
    // derived: fees of 45,000 stay within 50,000: no tax. The ledger becomes contracts. A contract
    // of 28,000 is within 30,000 and the year's contracts are 28,000: no tax. A second of 28,000
    // makes them 56,000: no tax. Counted as contracts the fees would make 1,01,000, above
    // 1,00,000, and tax would be taken on all three.
    let (_dir, mut api) = buyer_file();
    let fees = worked(
        &api,
        journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 45_000),
    );
    post(&mut api, fees);
    role(&mut api, PROFESSIONAL, TdsNature::Contractor);
    let first = worked(
        &api,
        journal(2, date!(2025 - 09 - 01), PROFESSIONAL, BUILDER, 28_000),
    );
    post(&mut api, first);
    let second = worked(
        &api,
        journal(3, date!(2025 - 10 - 01), PROFESSIONAL, BUILDER, 28_000),
    );
    let w = stored_tds_working(&second).unwrap().unwrap();
    assert_eq!(w.year_total, rs(56_000));
    assert!(w.total_tax.is_zero());
}
