//! S25: TDS and TCS masters over a company file, and the deduction on a voucher.
//!
//! Provenance: `derived` by hand in each test from the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in/income-tax-act, read 2026-11-29): s.194C(1) 1% individual/HUF, 2%
//! others; s.194C(5) Rs 30,000 for one sum and its proviso Rs 1,00,000 for the year; s.194J(1)
//! 10% professional fees with a Rs 50,000 limit from 1-4-2025; s.206AA 20% without PAN;
//! s.206C(1)(vi) 1% on scrap. The voucher shape follows the product's TDS-on-expenses and TCS
//! pages (help.tallysolutions.com/tally/record-tds-on-expenses/, /tcs-transactions-tally/, read
//! 2026-11-29): the duty ledger is credited and the party's credit falls by the tax; on a sale
//! the buyer is debited with the TCS.
//!
//! Seen failing (round s25): these tests were written after the code, so each was checked by
//! breaking the code one way, watching the test fail, and restoring it:
//! - M1 `duty_ledger` skips the nature-specific ledger: `a_bill_over_rs_30000_credits_the_contract_duty_ledger`.
//! - M2 earlier credits replaced by none: `the_year_crossing_rs_100000_catches_up_the_posted_bills`.
//! - M3 PAN always taken as furnished: `a_party_without_pan_suffers_twenty_percent`.
//! - M4 existing duty lines not stripped: `applying_twice_gives_the_same_voucher`.
//! - M5 missing deductor details replaced by defaults: `without_tds_enabled_the_working_is_unsupported`.
//! - M6 several-natures check off (the check is gone since round s110).
//! - M7 a working stored on a voucher with no nature: `a_voucher_without_a_nature_of_payment_is_unchanged`.
//! - M8 TCS base lowered to the goods line: `scrap_sale_collects_one_percent_on_the_amount_payable`.
//! - M9 TAN check off: `deductor_details_are_stored_and_a_bad_tan_is_refused`.
//! - M10 duty-kind check off: `a_duty_role_needs_a_tds_type_of_duty`.
//! - M11 `from_code` skips the last nature: `tds_natures_have_stable_codes` (a first attempt,
//!   renaming a code, still passed and was replaced).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, TdsLedgerRole};
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature};
use ledgerly_api::tds::voucher::{TCS_WORKING_KEY, TDS_WORKING_KEY, stored_tds_working};
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::BaseVoucherKind;
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn deductor_details_are_stored_and_a_bad_tan_is_refused() {
    // provenance: derived — the details read back are the ones stored; a TAN has ten characters.
    let (dir, mut api) = bare_file();
    assert_eq!(api.deductor_details(TaxKind::Tds).unwrap(), None);
    let mut bad = deductor();
    bad.tan = "PNE12".to_owned();
    assert!(
        api.set_deductor_details(TaxKind::Tds, Some(&bad))
            .unwrap()
            .is_unsupported()
    );
    api.set_deductor_details(TaxKind::Tds, Some(&deductor()))
        .unwrap();
    drop(api);
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let read: Option<DeductorDetails> = api.deductor_details(TaxKind::Tds).unwrap();
    assert_eq!(read, Some(deductor()));
    assert_eq!(api.deductor_details(TaxKind::Tcs).unwrap(), None);
}

#[test]
fn a_duty_role_needs_a_tds_type_of_duty() {
    // provenance: derived — the product's duty ledger has "Type of duty/tax" TDS; Contract
    // Charges has none.
    let (_dir, mut api) = bare_file();
    let role = TdsLedgerRole::Duty { nature: None };
    assert!(
        api.set_tds_ledger_role(CONTRACT, Some(&role))
            .unwrap()
            .is_unsupported()
    );
    assert_eq!(
        api.set_tds_ledger_role(TDS_ANY, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.tds_ledger_roles().unwrap().get(&TDS_ANY), Some(&role));
    api.set_tds_ledger_role(TDS_ANY, None).unwrap();
    assert_eq!(api.tds_ledger_roles().unwrap().get(&TDS_ANY), None);
}

#[test]
fn a_bill_over_rs_30000_credits_the_contract_duty_ledger() {
    // provenance: derived — s.194C: 35,000 > 30,000; firm 2%: 700.00. Party credit 35,000 -
    // 700 = 34,300.00. The duty ledger for the nature is preferred over the one for any nature.
    let (_dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::cr(rs(34_300))));
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(700))));
    assert_eq!(amount_on(&v, TDS_ANY), None);
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!(w.section, "194C");
    assert_eq!(w.total_tax, rs(700));
    post(&mut api, v);
}

#[test]
fn the_year_crossing_rs_100000_catches_up_the_posted_bills() {
    // provenance: derived — s.194C proviso: 25,000 + 25,000 + 28,000 + 29,000 = 1,07,000 >
    // 1,00,000; firm 2%: 580.00 on this bill, catch-up 500.00 + 500.00 + 560.00; total 2,140.00.
    // A fifth bill of 10,000: the year is past 1,00,000 and the earlier bills are all taxed, so
    // 10,000 x 2% = 200.00 only.
    let (_dir, mut api) = tds_file();
    for (id, on, r) in [
        (1, date!(2025 - 05 - 01), 25_000),
        (2, date!(2025 - 06 - 01), 25_000),
        (3, date!(2025 - 07 - 01), 28_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, r));
        let w = stored_tds_working(&v).unwrap().unwrap();
        assert_eq!(w.status, DeductionStatus::BelowThreshold);
        assert_eq!(amount_on(&v, TDS_CONTRACT), None);
        post(&mut api, v);
    }
    let v = applied(
        &api,
        journal(4, date!(2025 - 11 - 01), CONTRACT, BUILDER, 29_000),
    );
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!(w.tax_on_bill, rs(580));
    let ids: Vec<&str> = w.catch_up.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["1", "2", "3"]);
    assert_eq!(w.total_tax, rs(2_140));
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::cr(rs(26_860))));
    post(&mut api, v);
    let v = applied(
        &api,
        journal(5, date!(2025 - 12 - 01), CONTRACT, BUILDER, 10_000),
    );
    assert_eq!(stored_tds_working(&v).unwrap().unwrap().total_tax, rs(200));
}

#[test]
fn a_party_without_pan_suffers_twenty_percent() {
    // provenance: derived — s.206AA: higher of 10% and 20%; 60,000 x 20% = 12,000.00; no duty
    // ledger for professional fees, so the one for any nature takes it.
    let (_dir, api) = tds_file();
    let v = applied(
        &api,
        journal(
            1,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    assert_eq!(amount_on(&v, TDS_ANY), Some(SignedAmount::cr(rs(12_000))));
    assert_eq!(
        amount_on(&v, CONSULTANT_NO_PAN),
        Some(SignedAmount::cr(rs(48_000)))
    );
}

#[test]
fn applying_twice_gives_the_same_voucher() {
    // provenance: derived — the TDS line is taken out and worked again: the same 700.00.
    let (_dir, api) = tds_file();
    let once = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    let twice = applied(&api, once.clone());
    assert_eq!(once, twice);
}

#[test]
fn without_tds_enabled_the_working_is_unsupported() {
    // provenance: derived — the product asks for the company's TDS details before deducting.
    let (_dir, mut api) = tds_file();
    api.set_deductor_details(TaxKind::Tds, None).unwrap();
    let r = api
        .apply_tds(journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000))
        .unwrap();
    assert!(r.is_unsupported());
}

#[test]
fn two_natures_in_one_voucher_are_worked_apart() {
    // Refused until round s110, which works each nature of payment on its own.
    // provenance: derived: s.194C(5): 35,000 is above 30,000, a firm at 2% = 700.00; s.194J(1)
    // proviso: 1,000 is within the year's 50,000, nothing. The party's 36,000 falls to 35,300.
    let (_dir, api) = tds_file();
    let mut v = journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000);
    v.push_ledger_line(line(PROFESSIONAL, SignedAmount::dr(rs(1_000))));
    v.ledger_lines[1].amount = SignedAmount::cr(rs(36_000));
    let v = applied(&api, v);
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(700))));
    assert_eq!(amount_on(&v, TDS_ANY), None);
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::cr(rs(35_300))));
}

#[test]
fn a_voucher_without_a_nature_of_payment_is_unchanged() {
    let (_dir, api) = tds_file();
    let v = journal(1, date!(2025 - 08 - 01), BANK, BUILDER, 35_000);
    let out = applied(&api, v.clone());
    assert_eq!(out, v);
    assert!(!out.rare.extra.contains_key(TDS_WORKING_KEY));
}

#[test]
fn scrap_sale_collects_one_percent_on_the_amount_payable() {
    // provenance: derived — s.206C(1)(vi): 1% of the amount payable by the buyer, 1,18,000
    // (sale 1,00,000 + IGST 18,000) = 1,180.00; the buyer is debited 1,19,180.00.
    let (_dir, mut api) = tds_file();
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let v = match api.apply_tcs(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(119_180)))
    );
    assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(1_180))));
    assert!(v.rare.extra.contains_key(TCS_WORKING_KEY));
    let again = match api.apply_tcs(v.clone()).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(again, v);
    post(&mut api, v);
}

#[test]
fn tds_natures_have_stable_codes() {
    // provenance: derived — codes are stored with masters, so each round-trips.
    for n in TdsNature::ALL {
        assert_eq!(TdsNature::from_code(n.code()), Some(n));
    }
}
