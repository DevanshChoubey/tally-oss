//! S27: the Form 27Q (Form 144 under the 2025 Act) return and statement file over a company file:
//! the quarter's s.195 rows, kept apart from Form 26Q (Form 140).
//!
//! Provenance: `derived`. The records are laid out by hand from Protean's file formats for Form
//! 27Q, `File_Format_27Q_Regular_Q1_to_Q4_Version_7.5` (version 7.5), and for Form 144, version
//! 1.1, both from <https://tinpan.proteantech.in/downloads/e-tds/> and read 2026-12-01 (cited in
//! `ledgerly-tds/tests/statement_file.rs`, which lays out the same fields). The figures are
//! those of `s27_non_resident`: a firm outside India, other income, 1,00,000 x 30% = 30,000.00
//! income-tax, surcharge nil, cess 4% = 1,200.00, deducted 31,200.00 (Part II of the First
//! Schedule to the Finance Act 2025 and 2026, read 2026-12-01 on incometaxindia.gov.in).
//! DELIBERATE: DD field 26 (Form 144 field 28), "Rate at which Tax Deducted", is refused, never
//! written. The format's rule text gives only the precision ("decimal precision of 4 point").
//! Read 2026-12-01 in the built-in browser, none says whether surcharge and cess are in the
//! rate: Form No. 144 as notified (Gazette, Rule 219(1); tinpan.proteantech.in/downloads/e-tds/
//! "FN 144-27Q.pdf"), whose Note 12 puts surcharge and cess in column (S), total tax deducted,
//! but gives column (W), the rate, no note; the Form 27Q of the 1962 Rules on the same site
//! (`download/27Q_04012018.pdf`), whose rate column carries no note either; the Form No. 144 FAQs
//! and the comprehensive note on Form 27Q/144 (incometaxindia.gov.in/documents/d/guest/
//! form-144-faqs and fn-144); Protean's e-TDS FAQs (tinpan.proteantech.in/faqs/e-tds/). The
//! TRACES tutorials page (tdscpc.gov.in) did not render. Protean's sample 27Q file for statements
//! up to 2009-10 (`download/uat/27QQ1_Sample.zip`) writes 20.0000 beside income-tax 2,000.00 and
//! cess 40.00 on 10,000.00, but it is an illustration for an old format, not a rule. Writing
//! 30.0000 or 31.2000 would be a guess, so the file is refused (wrong-number risk).
//! Deductee code 07 / status 7 is a firm (the PAN's fourth character F); country 264 is the
//! United Arab Emirates (Annexure 9 of 27Q, Annexure 10 of 144).
//!
//! Written with the code, so break-checked rather than seen failing first: with the India check
//! off, `a_party_that_now_lives_in_india_is_refused_in_the_file` failed (country 113 written);
//! with a challan row counting every voucher it pays, `a_shared_challan_counts_only_each_returns_rows`
//! failed; with grossing up written "Y", both file layout tests failed; with the
//! deductees-confirmed check off, and with the split not passed from the options,
//! `the_file_needs_the_deductees_confirmed_and_the_challan_split` failed; with an unmatched
//! country written as 264, `a_country_the_file_list_does_not_name_is_refused` failed. The two
//! file layout tests then asserted the full CD and DD records; when the rate field was made a
//! refusal they failed (a file came back where none may), and they now assert that refusal.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeMap;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact};
use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
use ledgerly_api::tds::statement::{ChallanSplit, StatementOptions};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, LedgerId, Outcome, Pan, SignedAmount, StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Company, ReservedGroup};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn full_details() -> DeductorDetails {
    DeductorDetails {
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        statement: Box::new(StatementContact {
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
        }),
        ..deductor()
    }
}

fn living_in(api: &mut Api, party: LedgerId, country: &str) {
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&party).unwrap().clone();
    country.clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

const SPLIT: ChallanSplit = ChallanSplit {
    income_tax: ledgerly_core::Paise::new(3_000_000),
    surcharge: ledgerly_core::Paise::ZERO,
    cess: ledgerly_core::Paise::new(120_000),
};

/// Shah Builders (a firm, PAN AAAFS1234K) in the United Arab Emirates, answered for s.195: a
/// contract bill of 1,00,000.00 on `on`, paid with challan 00123 at BSR 0510308 on `paid`.
fn abroad_paid(on: time::Date, paid: time::Date) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(&full_company(), &full_details());
    living_in(&mut api, BUILDER, "United Arab Emirates");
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
    let v = applied(&api, journal(1, on, CONTRACT, BUILDER, 100_000));
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(TaxKind::Tds, on, on, &by_neft(BANK), paid, VoucherId(2))
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00123", paid)
        .unwrap();
    (dir, api)
}

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        deductees_confirmed: true,
        challan_splits: BTreeMap::from([(VoucherId(2), SPLIT)]),
        ..StatementOptions::default()
    }
}

fn refusal(api: &Api, fy: i32, q: u8, o: &StatementOptions) -> String {
    match api.non_resident_statement_file(fy, q, o).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(f) => panic!("expected a refusal, got {}", f.text),
    }
}

/// Q2 of 2025-26 with every question answered and the challan's split given: the file reaches
/// the writer, which refuses it for DD field 26, "Rate at which Tax Deducted" (DELIBERATE: no
/// source read says whether surcharge and cess are in it; see the file header). The record
/// layout itself is checked in `ledgerly-tds/tests/statement_file.rs`, which gives the writer a
/// rate.
#[test]
fn the_27q_file_is_refused_for_its_rate_field() {
    let (_dir, mut api) = abroad_paid(date!(2025 - 08 - 01), date!(2025 - 09 - 05));
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let r = refusal(&api, 2025, 2, &options());
    assert!(
        r.contains("Form 27Q asks the \"Rate at which Tax Deducted\""),
        "{r}"
    );
}

/// Q1 of 2026-27 (the 2025 Act): Form 144, refused the same way for its DD field 28.
#[test]
fn the_form_144_file_is_refused_for_its_rate_field() {
    let (_dir, mut api) = abroad_paid(date!(2026 - 05 - 04), date!(2026 - 06 - 05));
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));
    let r = refusal(&api, 2026, 1, &options());
    assert!(
        r.contains("Form 144 asks the \"Rate at which Tax Deducted\""),
        "{r}"
    );
}

#[test]
fn the_file_needs_the_deductees_confirmed_and_the_challan_split() {
    let (_dir, mut api) = abroad_paid(date!(2025 - 08 - 01), date!(2025 - 09 - 05));
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let o = StatementOptions {
        deductees_confirmed: false,
        ..options()
    };
    assert!(refusal(&api, 2025, 2, &o).contains("opted out"));
    let o = StatementOptions {
        challan_splits: BTreeMap::new(),
        ..options()
    };
    let why = refusal(&api, 2025, 2, &o);
    assert!(why.contains("CD fields 22 to 24"), "{why}");
    // A split that does not add up to the deposit.
    let o = StatementOptions {
        challan_splits: BTreeMap::from([(
            VoucherId(2),
            ChallanSplit {
                cess: ledgerly_core::Paise::ZERO,
                ..SPLIT
            },
        )]),
        ..options()
    };
    let why = refusal(&api, 2025, 2, &o);
    assert!(why.contains("do not add up"), "{why}");
}

/// The United Kingdom's name on the address list has no exact match in the file's country
/// list, so the row is refused rather than given a guessed code.
#[test]
fn a_country_the_file_list_does_not_name_is_refused() {
    let (_dir, mut api) = abroad_paid(date!(2025 - 08 - 01), date!(2025 - 09 - 05));
    living_in(
        &mut api,
        BUILDER,
        "United Kingdom of Great Britain and Northern Ireland",
    );
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let why = refusal(&api, 2025, 2, &options());
    assert!(why.contains("country list"), "{why}");
}

/// The row was deducted under s.195; an address changed to India afterwards does not make the
/// file write India as a non-resident's country.
#[test]
fn a_party_that_now_lives_in_india_is_refused_in_the_file() {
    let (_dir, mut api) = abroad_paid(date!(2025 - 08 - 01), date!(2025 - 09 - 05));
    living_in(&mut api, BUILDER, "India");
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let why = refusal(&api, 2025, 2, &options());
    assert!(why.contains("now names India"), "{why}");
}

/// A challan paying a resident's tax and a non-resident's: each return's challan row counts
/// only its own rows.
#[test]
fn a_shared_challan_counts_only_each_returns_rows() {
    let (_dir, mut api) = tds_file_with(&full_company(), &full_details());
    living_in(&mut api, BUILDER, "United Arab Emirates");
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
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2025 - 08 - 02),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    let Outcome::Value(abroad) = api.non_resident_return(2025, 2).unwrap() else {
        panic!()
    };
    let Outcome::Value(home) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!()
    };
    assert_eq!(abroad.deductees.len(), 1);
    assert_eq!(abroad.deductees[0].party, Some(BUILDER));
    assert_eq!(home.deductees.len(), 1);
    assert_eq!(home.deductees[0].party, Some(CONSULTANT_NO_PAN));
    assert_eq!(
        (abroad.challans[0].deductions, abroad.challans[0].amount),
        (1, rs(31_200))
    );
    assert_eq!(
        (home.challans[0].deductions, home.challans[0].amount),
        (1, home.deductees[0].tax)
    );
}

#[test]
fn a_treaty_rate_is_saved_as_the_refusal_says_paid_and_named_in_the_non_resident_return() {
    // derived: 1,00,000.00 to a payee in the United Arab Emirates that claims a treaty rate, taken
    // here as 10%: 10,000.00, so the party is credited with 90,000.00. The rate is the user's: the
    // engine works no treaty rate out. On a ledger with a nature of payment it is refused, with or without a typed
    // tax line; on one with none it is saved as typed. It is a sum to a non-resident, so Form 144
    // names it, and Form 140, for residents, does not.
    const FEES: LedgerId = LedgerId(90);
    let on = date!(2026 - 07 - 01);
    let (_dir, mut api) = tds_file_with(&full_company(), &full_details());
    living_in(&mut api, BUILDER, "United Arab Emirates");
    let answers = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(true),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    };
    assert_eq!(
        api.set_tds_non_resident(BUILDER, answers).unwrap(),
        Outcome::Value(())
    );
    let fees = ledger(FEES, "Fees abroad", ReservedGroup::IndirectExpenses);
    assert!(matches!(
        api.execute(Command::CreateLedger(fees)).unwrap(),
        Outcome::Value(_)
    ));
    let typed = |expense: LedgerId| {
        voucher(
            1,
            BaseVoucherKind::Journal,
            on,
            vec![
                line(expense, SignedAmount::dr(rs(100_000))),
                line(BUILDER, SignedAmount::cr(rs(90_000))),
                line(TDS_ANY, SignedAmount::cr(rs(10_000))),
            ],
        )
    };
    match api.apply_tax_at_source(typed(CONTRACT)).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("no nature of payment"), "{u:?}");
            assert!(u.reason.contains("statement file"), "{u:?}");
        }
        Outcome::Value(v) => panic!("worked: {v:?}"),
    }
    let saved = applied(&api, typed(FEES));
    assert_eq!(saved, typed(FEES));
    post(&mut api, saved);
    let Outcome::Value(pending) = api.pending_deductions(TaxKind::Tds).unwrap() else {
        panic!("no pending list")
    };
    let sums: Vec<_> = pending.iter().map(|p| p.pending).collect();
    assert_eq!(sums, [rs(10_000)]);
    let told = |data| match data {
        Outcome::Value(ledgerly_api::tds::reports::ReturnData { uncertain, .. }) => uncertain,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let abroad: Vec<String> = told(api.non_resident_return(2026, 2).unwrap());
    assert_eq!(abroad.len(), 1, "{abroad:?}");
    assert!(abroad[0].contains("without the engine's working"));
    let resident: Vec<String> = told(api.quarterly_return(TaxKind::Tds, 2026, 2).unwrap());
    assert_eq!(resident, [] as [String; 0]);
}
