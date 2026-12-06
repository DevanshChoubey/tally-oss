//! S27: interest paid by a bank reaches a voucher's TDS working, and the statement row, through
//! the API.
//!
//! Provenance: `derived` from the Acts as cited in `ledgerly-tds/src/pack.rs` (read 2026-11-30 on
//! incometaxindia.gov.in): 1961 s.194A(3)(i)(a) as substituted by Act No. 7 of 2025 w.e.f.
//! 1-4-2025, Rs 1,00,000 for a senior citizen payee and Rs 50,000 otherwise where the payer is a
//! bank; 10 per cent (Finance Act 2025 First Schedule Part II). Form 140 code 1020 for
//! "393(1) [Table: Sl. No. 5(ii).D(a)]" (Form 140 file format version 1.1, Annexure 2, read
//! 2026-11-30).
//!
//! Seen failing: each test failed with the API passing no bank answer and no age to the engine
//! (`bank_payer: false`, `senior_citizen: None`) before both were read from the TDS details and
//! the party's role, except `a_new_deductee_type_keeps_the_age`, which was written after the
//! alter kept the age and was checked by breaking it (`age: PayeeAge::NotRecorded` in
//! `alter_tds_ledger_role`): it failed, and passes with the age kept.
//! `a_deductees_age_is_set_alone_and_only_on_a_deductee` failed against a stub that stored
//! nothing.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeSet;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{StatementContact, TdsLedgerRole, TdsRoleChoice};
use ledgerly_api::tds::rules::{DeducteeType, DeductionStatus, PayeeAge, TdsNature};
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_core::{Clock, Outcome, StateCode, VoucherId};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

/// A bank company paying interest (the Professional Fees ledger set to interest) to Shah
/// Builders, recorded as an individual with `age`.
fn bank_file(age: PayeeAge) -> (tempfile::TempDir, ledgerly_api::Api) {
    let mut details = deductor();
    details.bank = true;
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
    company.pan = Some(ledgerly_core::Pan::parse("AABCF1234E").unwrap());
    company.address = ledgerly_model::Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    let (dir, mut api) = tds_file_with(&company, &details);
    for (ledger, role) in [
        (
            PROFESSIONAL,
            TdsLedgerRole::Expense {
                nature: TdsNature::Interest,
            },
        ),
        (
            BUILDER,
            TdsLedgerRole::Deductee {
                deductee: DeducteeType::IndividualHuf,
                certificates: Vec::new(),
                age,
                non_filer_years: std::collections::BTreeMap::new(),
                non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
            },
        ),
    ] {
        assert_eq!(
            api.set_tds_ledger_role(ledger, Some(&role)).unwrap(),
            Outcome::Value(())
        );
    }
    (dir, api)
}

fn working(
    api: &ledgerly_api::Api,
    on: time::Date,
    rupees: i64,
) -> ledgerly_api::tds::rules::TdsWorking {
    match api
        .tds_working(&journal(1, on, PROFESSIONAL, BUILDER, rupees))
        .unwrap()
    {
        Outcome::Value(Some(w)) => w,
        Outcome::Value(None) => panic!("expected a working, got none"),
        Outcome::Unsupported(u) => panic!("expected a working, got {u:?}"),
    }
}

#[test]
fn a_bank_paying_a_senior_citizen_uses_the_senior_limit() {
    // provenance: derived — 2025-26, born 1950: sixty or more in the year. 80,000 does not
    // exceed Rs 1,00,000.
    let (_dir, api) = bank_file(PayeeAge::BornOn(date!(1950 - 06 - 15)));
    let w = working(&api, date!(2025 - 08 - 01), 80_000);
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
}

#[test]
fn a_bank_paying_a_younger_individual_uses_the_rs_50000_limit() {
    // provenance: derived — born 1980, not sixty in 2025-26: 40,000 does not exceed the bank's
    // Rs 50,000 (a payer other than a bank would deduct above Rs 10,000); 60,000 does: 60,000 x
    // 10% = 6,000.00.
    let (_dir, api) = bank_file(PayeeAge::BornOn(date!(1980 - 01 - 01)));
    let w = working(&api, date!(2025 - 08 - 01), 40_000);
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    let w = working(&api, date!(2025 - 08 - 01), 60_000);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.total_tax, rs(6_000));
}

#[test]
fn a_bank_paying_an_individual_whose_age_is_not_recorded_is_refused() {
    let (_dir, api) = bank_file(PayeeAge::NotRecorded);
    assert!(matches!(
        api.tds_working(&journal(
            1,
            date!(2025 - 08 - 01),
            PROFESSIONAL,
            BUILDER,
            80_000
        ))
        .unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_new_deductee_type_keeps_the_age() {
    let born = PayeeAge::BornOn(date!(1950 - 06 - 15));
    let (_dir, mut api) = bank_file(born);
    assert_eq!(
        api.alter_tds_ledger_role(BUILDER, TdsRoleChoice::Deductee(DeducteeType::Firm))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&BUILDER),
        Some(&TdsLedgerRole::Deductee {
            deductee: DeducteeType::Firm,
            certificates: Vec::new(),
            age: born,
            non_filer_years: std::collections::BTreeMap::new(),
            non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
        })
    );
}

/// Tax year 2026-27: a bank pays a senior citizen 1,20,000 on 4-5-2026, above Rs 1,00,000:
/// 12,000.00 (Sl. 5(ii) D(a)); the Form 140 row takes code 1020 (DD field 15).
#[test]
fn a_senior_citizens_bank_interest_row_takes_code_1020() {
    let (_dir, mut api) = bank_file(PayeeAge::BornOn(date!(1950 - 06 - 15)));
    let v = applied(
        &api,
        journal(1, date!(2026 - 05 - 04), PROFESSIONAL, BUILDER, 120_000),
    );
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2026 - 05 - 01),
            date!(2026 - 05 - 31),
            &by_neft(BANK),
            date!(2026 - 06 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00789", date!(2026 - 06 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));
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
    let f = match api.statement_file(TaxKind::Tds, 2026, 1, &options).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!((dd[14], dd[19], dd[23]), ("1020", "120000.00", "12000.00"));
}

#[test]
fn a_deductees_age_is_set_alone_and_only_on_a_deductee() {
    let (_dir, mut api) = bank_file(PayeeAge::NotRecorded);
    let born = PayeeAge::BornOn(date!(1950 - 06 - 15));
    assert_eq!(
        api.set_tds_payee_age(BUILDER, born).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&BUILDER),
        Some(&TdsLedgerRole::Deductee {
            deductee: DeducteeType::IndividualHuf,
            certificates: Vec::new(),
            age: born,
            non_filer_years: std::collections::BTreeMap::new(),
            non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
        })
    );
    assert!(matches!(
        api.set_tds_payee_age(PROFESSIONAL, born).unwrap(),
        Outcome::Unsupported(_)
    ));
}
