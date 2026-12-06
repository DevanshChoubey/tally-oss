//! S27: a specified person's higher rate before 1-4-2025 through the API: TDS under 1961
//! s.206AB and TCS on a sale under s.206CCA, from the party's answer for the year.
//!
//! Provenance: `derived` from s.206AB and s.206CCA as amended by the Finance Act 2024 (No. 2),
//! incometaxindia.gov.in/income-tax-act, read 2026-12-01 (cited in
//! `ledgerly-tds/tests/s27_non_filer.rs`). Form 26Q v7.8 Annexure remark U, "deduction is on
//! higher rate in view of section 206AB" (not for statements from FY 2025-26 Q1).
//!
//! Seen failing: each test failed against `set_tds_non_filer` storing nothing and the API
//! passing `non_filer: Some(false)` to the engine.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{StatementContact, TdsLedgerRole, TdsRoleChoice};
use ledgerly_api::tds::rules::{DeducteeType, PayeeAge, TdsWorking};
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_core::{Clock, Outcome, Pan, SignedAmount, StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

/// The fixture with books from 1-4-2024 and the statement contact filled in.
fn file() -> (tempfile::TempDir, Api) {
    let mut details = deductor();
    *details.statement = StatementContact {
        branch: "Pune works".to_owned(),
        email: "accounts@fictional.example".to_owned(),
        phone_country: "91".to_owned(),
        phone: "2027120000".to_owned(),
        responsible_pan: "ABCPK1234D".to_owned(),
        responsible_address: vec!["7 Lake View".to_owned()],
        responsible_state: Some(StateCode::new(27).unwrap()),
        responsible_pin: "411001".to_owned(),
        responsible_email: "asha@fictional.example".to_owned(),
        responsible_country: String::new(),
        responsible_phone_country: "91".to_owned(),
        responsible_mobile: "9800000001".to_owned(),
    };
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    company.pan = Some(Pan::parse("AABCF1234E").unwrap());
    company.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    tds_file_with(&company, &details)
}

fn tds_working(api: &Api, rupees: i64) -> Outcome<Option<TdsWorking>> {
    api.tds_working(&journal(
        1,
        date!(2024 - 08 - 01),
        CONTRACT,
        BUILDER,
        rupees,
    ))
    .unwrap()
}

#[test]
fn a_specified_contractor_is_deducted_at_five_per_cent_and_its_row_takes_remark_u() {
    // provenance: derived — s.194C 2% for a firm; s.206AB: higher of 4% or 5%: 5%; 1,00,000 x
    // 5% = 5,000.00. The 26Q row: tax 5000.00, rate 5.0000, remark U (DD fields 14, 26, 30).
    let (_dir, mut api) = file();
    assert_eq!(
        api.set_tds_non_filer(BUILDER, 2024, Some(true)).unwrap(),
        Outcome::Value(())
    );
    let v = applied(
        &api,
        journal(1, date!(2024 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2024 - 08 - 01),
            date!(2024 - 08 - 31),
            &by_neft(BANK),
            date!(2024 - 09 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00456", date!(2024 - 09 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2024-10-15 10:00 UTC)));
    let options = StatementOptions {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        collectees_confirmed: false,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    };
    let f = match api.statement_file(TaxKind::Tds, 2024, 2, &options).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(
        (dd[13], dd[25], dd[29], dd[32]),
        ("5000.00", "5.0000", "U", "94C")
    );
}

#[test]
fn an_unanswered_year_is_refused() {
    let (_dir, mut api) = file();
    assert_eq!(
        api.set_tds_non_filer(BUILDER, 2024, None).unwrap(),
        Outcome::Value(())
    );
    assert!(matches!(
        tds_working(&api, 100_000),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_specified_buyer_of_scrap_pays_five_per_cent() {
    // provenance: derived — s.206C(1) scrap 1%; s.206CCA: higher of 2% or 5%: 5%; 5% of the
    // sale with its IGST (1,18,000) = 5,900.00.
    let (_dir, mut api) = file();
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, Some(true))
            .unwrap(),
        Outcome::Value(())
    );
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2024 - 08 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let w = match api.tcs_working(&v).unwrap() {
        Outcome::Value(Some(w)) => w,
        Outcome::Value(None) => panic!("expected a working"),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(w.tax, rs(5_900));
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2024, None).unwrap(),
        Outcome::Value(())
    );
    assert!(matches!(
        api.tcs_working(&v).unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn the_answer_is_set_only_on_a_deductee_and_kept_by_a_new_type() {
    let (_dir, mut api) = file();
    assert!(matches!(
        api.set_tds_non_filer(CONTRACT, 2024, Some(true)).unwrap(),
        Outcome::Unsupported(_)
    ));
    assert_eq!(
        api.set_tds_non_filer(BUILDER, 2024, Some(true)).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.alter_tds_ledger_role(BUILDER, TdsRoleChoice::Deductee(DeducteeType::Company))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tds_payee_age(BUILDER, PayeeAge::NotAnIndividual)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&BUILDER),
        Some(&TdsLedgerRole::Deductee {
            deductee: DeducteeType::Company,
            certificates: Vec::new(),
            age: PayeeAge::NotAnIndividual,
            non_filer_years: BTreeMap::from([(2024, true)]),
            non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
        })
    );
}
