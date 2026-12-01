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
//! Pending: DD field 26 (Form 144 field 28), "Rate at which Tax Deducted", is written as the rate
//! income-tax (field 14) was worked at, 30.0000. The format's rule text says only "Rate at which
//! Tax is deducted, with decimal precision of 4 point" and does not say whether surcharge and cess
//! are in it (31.2000); that value awaits the coordinator's decision. Deductee code 07 / status
//! 7 is a firm (the PAN's fourth character F); country 264 is the United Arab Emirates
//! (Annexure 9 of 27Q, Annexure 10 of 144).
//!
//! Written with the code, so break-checked rather than seen failing first: with the India check
//! off, `a_party_that_now_lives_in_india_is_refused_in_the_file` failed (country 113 written);
//! with a challan row counting every voucher it pays, `a_shared_challan_counts_only_each_returns_rows`
//! failed; with grossing up written "Y", both file layout tests failed; with the
//! deductees-confirmed check off, and with the split not passed from the options,
//! `the_file_needs_the_deductees_confirmed_and_the_challan_split` failed; with an unmatched
//! country written as 264, `a_country_the_file_list_does_not_name_is_refused` failed.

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
use ledgerly_api::tds::statement::{ChallanSplit, StatementFile, StatementOptions};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, LedgerId, Outcome, Pan, StateCode, VoucherId};
use ledgerly_model::{Address, Company};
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
            },
        )
        .unwrap(),
        Outcome::Value(())
    );
    let v = applied(&api, journal(1, on, CONTRACT, BUILDER, 100_000));
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(TaxKind::Tds, on, on, BANK, paid, VoucherId(2))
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

fn file(api: &Api, fy: i32, q: u8, o: &StatementOptions) -> StatementFile {
    match api.non_resident_statement_file(fy, q, o).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refusal(api: &Api, fy: i32, q: u8, o: &StatementOptions) -> String {
    match api.non_resident_statement_file(fy, q, o).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(f) => panic!("expected a refusal, got {}", f.text),
    }
}

fn record(count: usize, set: &[(usize, &str)]) -> String {
    let mut f = vec![String::new(); count];
    for (n, v) in set {
        f[n - 1] = (*v).to_string();
    }
    f.join("^")
}

/// Q2 of 2025-26: the challan's own split in CD 22 to 24 (as answered), the row's in DD 14 to 16
/// and CD 30 to 32; DD 27 "N", 33 "195", 35 "A", 36 "99", 38 "264", 49 "N".
#[test]
fn the_27q_file_lays_out_the_s195_row_under_its_challan() {
    let (_dir, mut api) = abroad_paid(date!(2025 - 08 - 01), date!(2025 - 09 - 05));
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let f = file(&api, 2025, 2, &options());
    assert_eq!(f.form, "Form 27Q");
    assert_eq!(f.file_name, "PNEF12345C_27Q_Q2_2025-26.txt");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let bh: Vec<&str> = lines[1].split('^').collect();
    assert_eq!((bh[4], bh[46]), ("27Q", "31200.00"), "BH fields 5 and 47");
    let cd = record(
        41,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),
            (12, "00123"),
            (16, "0510308"),
            (18, "05092025"),
            (22, "30000.00"),
            (23, "0.00"),
            (24, "1200.00"),
            (25, "0.00"),
            (26, "0.00"),
            (27, "31200.00"),
            (29, "31200.00"),
            (30, "30000.00"),
            (31, "0.00"),
            (32, "1200.00"),
            (33, "31200.00"),
            (34, "0.00"),
            (35, "0.00"),
            (37, "N"),
            (39, "0.00"),
            (40, "200"),
        ],
    );
    let dd = record(
        54,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "O"),
            (8, "07"),
            (10, "AAAFS1234K"),
            (12, "10"),
            (13, "Shah Builders"),
            (14, "30000.00"),
            (15, "0.00"),
            (16, "1200.00"),
            (17, "31200.00"),
            (19, "31200.00"),
            (22, "100000.00"),
            (23, "01082025"),
            (24, "01082025"),
            (26, "30.0000"),
            (27, "N"),
            (33, "195"),
            (35, "A"),
            (36, "99"),
            (38, "264"),
            (49, "N"),
        ],
    );
    assert_eq!((lines[2], lines[3]), (cd.as_str(), dd.as_str()));
}

/// Q1 of 2026-27 (the 2025 Act): Form 144, section code 1057, status 7, country 264.
#[test]
fn tax_year_2026_27_writes_form_144() {
    let (_dir, mut api) = abroad_paid(date!(2026 - 05 - 04), date!(2026 - 06 - 05));
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));
    let f = file(&api, 2026, 1, &options());
    assert_eq!(f.form, "Form 144");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let cd: Vec<&str> = lines[2].split('^').collect();
    assert_eq!(cd.len(), 30);
    assert_eq!(cd[7], "31200.00", "CD field 8, the total tax");
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(dd.len(), 45);
    assert_eq!(
        (
            dd[7], dd[11], dd[13], dd[14], dd[15], dd[16], dd[19], dd[20], dd[23], dd[27], dd[29]
        ),
        (
            "AAAFS1234K",
            "7",
            "N",
            "1057",
            "99",
            "264",
            "100000.00",
            "N",
            "31200.00",
            "30.0000",
            "A"
        )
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
            BANK,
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
