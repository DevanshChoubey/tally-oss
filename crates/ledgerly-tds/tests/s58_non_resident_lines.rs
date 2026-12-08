//! Round s58: the Part II lines for interest, royalty, fees for technical services and
//! dividends on a sum to a non-resident (1961 s.195; 2025 Act s.393(2) Table Sl. 17), and their
//! Form 27Q / Form 144 codes.
//!
//! Provenance (derived):
//! * Rates, read 2026-12-08 in the browser pane (notes in claude-tmp/s32-sources/
//!   s54-finance-act-2025-part-ii.md): Part II of the First Schedule to the Finance (No. 2) Act
//!   2024 (wm.incometaxindia.gov.in/w/first-schedule-101), the Finance Act 2025
//!   (/w/first-schedule-100) and the Finance Act 2026 (/w/first-schedule-104), the same in all
//!   three for these lines: interest by Government or an Indian concern on money borrowed or debt
//!   incurred in foreign currency 20% (1(b)(i)(F), 1(b)(ii)(A), 2(b)(iv)); royalty (book or
//!   software, or an approved agreement) and fees for technical services 20% (1(b)(i)(G)-(I),
//!   1(b)(ii)(B)-(D), 2(b)(v), (vi)(B), (vii)(B)); for a foreign company, royalty under an
//!   agreement made after 31 March 1961 but before 1 April 1976 and fees for technical services
//!   under one made after 29 February 1964 but before 1 April 1976 50% (2(b)(vi)(A),
//!   (vii)(A)); dividend under the proviso to s.115A(1)(a)(A) (2026: s.207(1) Table Sl. 2) 10%
//!   (1(b)(i)(M), 1(b)(ii)(L), 2(b)(xii)); other dividend 20% (1(b)(i)(N), 1(b)(ii)(M),
//!   2(b)(xiii)). Cess 4% of tax and surcharge.
//! * Codes: Form 27Q file format version 7.5 (form27Q-format-v7.5.xls, sheet `File Format_R`,
//!   from tinpan.proteantech.in, downloaded 2026-12-08): Annexure 2 row 264 (s.195 is section
//!   code "195"), Annexure 8 rows 437 (DIVIDEND 16), 438 (FEES FOR TECHNICAL SERVICES 21), 439
//!   (INTEREST PAYMENT 27), 446 (ROYALTY 49). Form No. 144 (27Q) file format version 1.1
//!   (form144-27Q-format-v1.2.xlsx, sheet `FIleformat_R`, same source and date): Annexure 2 row
//!   261 (s.393(2) Table Sl. 17 is "1057"), Annexure 9 under 1057 rows 546 (Interest income 27),
//!   547 (dividend in s.207(1) Table Sl. 1, 73), 548 (dividend in s.207(1) Table Sl. 2, 16), 555
//!   (fees for technical services, agreement after 31 March 1976, 21), 556 (after 29 February
//!   1964 but before 1 April 1976, 74), 557 (royalty, agreement after 31 March 1976, 49), 558
//!   (after 31 March 1961 but before 1 April 1976, 75).

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{StatementForm, non_resident_section_code, remittance_code};
use ledgerly_tds::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, deduct_non_resident,
};
use time::macros::date;

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn input(
    date: Date,
    deductee: DeducteeType,
    income: NonResidentIncome,
    amount: Paise,
) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount,
        pan_furnished: true,
        year_so_far: Paise::new(0),
        answers: NonResidentAnswers {
            income: Some(income),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
        non_filer: Some(false),
    }
}

/// (rate, income-tax, cess, total).
fn figures(i: &NonResidentInput) -> (Rate, Paise, Paise, Paise) {
    match deduct_non_resident(i) {
        Ok(Outcome::Value(w)) => (w.rate, w.income_tax, w.cess, w.total),
        other => panic!("expected a working, got {other:?}"),
    }
}

fn refused(i: &NonResidentInput) -> String {
    match deduct_non_resident(i) {
        Ok(Outcome::Unsupported(u)) => format!("{} | {}", u.what, u.reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

const YEARS: [Date; 3] = [
    date!(2024 - 08 - 01),
    date!(2025 - 08 - 01),
    date!(2026 - 08 - 01),
];

const PAYEES: [DeducteeType; 4] = [
    DeducteeType::IndividualHuf,
    DeducteeType::Firm,
    DeducteeType::Other,
    DeducteeType::Company,
];

#[test]
fn the_twenty_per_cent_lines_are_20_per_cent_plus_4_per_cent_cess_for_every_payee_and_year() {
    // Derived: 1,00,000 x 20% = 20,000 tax; surcharge nil (within the first threshold); cess 4%
    // of 20,000 = 800; total 20,800.
    for income in [
        NonResidentIncome::ForeignCurrencyInterest,
        NonResidentIncome::Royalty,
        NonResidentIncome::TechnicalServices,
        NonResidentIncome::OtherDividend,
    ] {
        for day in YEARS {
            for payee in PAYEES {
                let got = figures(&input(day, payee, income, rupees(100_000)));
                assert_eq!(
                    got,
                    (
                        Rate(Decimal::from(20)),
                        rupees(20_000),
                        rupees(800),
                        rupees(20_800)
                    ),
                    "{income:?} {day} {payee:?}"
                );
            }
        }
    }
}

#[test]
fn a_dividend_under_the_proviso_is_10_per_cent_plus_cess() {
    // Derived: 1,00,000 x 10% = 10,000; cess 4% = 400; total 10,400.
    for day in YEARS {
        for payee in PAYEES {
            let got = figures(&input(
                day,
                payee,
                NonResidentIncome::DividendProviso,
                rupees(100_000),
            ));
            assert_eq!(
                got,
                (
                    Rate(Decimal::from(10)),
                    rupees(10_000),
                    rupees(400),
                    rupees(10_400)
                ),
                "{day} {payee:?}"
            );
        }
    }
}

#[test]
fn without_a_pan_the_ten_per_cent_dividend_is_refused_not_deducted_at_ten() {
    // Derived: without a PAN the deduction is at the higher of the rate in force and 20%
    // (1961 s.206AA(1)(iii), 2025 s.397(2)(b)(i)(C)), unless a non-resident exception applies,
    // which is not worked out: so 10% would be a wrong figure.
    let mut i = input(
        date!(2026 - 08 - 01),
        DeducteeType::IndividualHuf,
        NonResidentIncome::DividendProviso,
        rupees(100_000),
    );
    i.pan_furnished = false;
    assert!(refused(&i).contains("PAN"));
}

#[test]
fn a_foreign_company_pays_50_per_cent_under_an_agreement_of_before_1_april_1976() {
    // Derived: 1,00,000 x 50% = 50,000; cess 4% = 2,000; total 52,000.
    for income in [
        NonResidentIncome::RoyaltyAgreementBefore1976,
        NonResidentIncome::TechnicalServicesAgreementBefore1976,
    ] {
        for day in YEARS {
            let got = figures(&input(day, DeducteeType::Company, income, rupees(100_000)));
            assert_eq!(
                got,
                (
                    Rate(Decimal::from(50)),
                    rupees(50_000),
                    rupees(2_000),
                    rupees(52_000)
                ),
                "{income:?} {day}"
            );
        }
    }
}

#[test]
fn an_agreement_of_before_1_april_1976_is_refused_for_a_payee_other_than_a_company() {
    // Derived: Part II gives the agreement-date split only for a foreign company (2(b)(vi),
    // (vii)); the lines for other non-residents, as read, do not name such an agreement.
    for income in [
        NonResidentIncome::RoyaltyAgreementBefore1976,
        NonResidentIncome::TechnicalServicesAgreementBefore1976,
    ] {
        for payee in [
            DeducteeType::IndividualHuf,
            DeducteeType::Firm,
            DeducteeType::Other,
        ] {
            let why = refused(&input(
                date!(2025 - 08 - 01),
                payee,
                income,
                rupees(100_000),
            ));
            assert!(why.contains("1976"), "{why}");
        }
    }
}

#[test]
fn every_line_is_section_195_in_form_27q_and_1057_in_form_144() {
    for income in [
        NonResidentIncome::ForeignCurrencyInterest,
        NonResidentIncome::Royalty,
        NonResidentIncome::RoyaltyAgreementBefore1976,
        NonResidentIncome::TechnicalServices,
        NonResidentIncome::TechnicalServicesAgreementBefore1976,
        NonResidentIncome::DividendProviso,
        NonResidentIncome::OtherDividend,
    ] {
        assert_eq!(
            non_resident_section_code(StatementForm::Form27Q, income),
            Outcome::Value("195")
        );
        assert_eq!(
            non_resident_section_code(StatementForm::Form144, income),
            Outcome::Value("1057")
        );
    }
}

#[test]
fn the_nature_of_remittance_codes_are_the_annexures() {
    use NonResidentIncome as N;
    for (income, q27, f144) in [
        (N::ForeignCurrencyInterest, "27", "27"),
        (N::Royalty, "49", "49"),
        (N::RoyaltyAgreementBefore1976, "49", "75"),
        (N::TechnicalServices, "21", "21"),
        (N::TechnicalServicesAgreementBefore1976, "21", "74"),
        (N::DividendProviso, "16", "16"),
    ] {
        assert_eq!(
            remittance_code(StatementForm::Form27Q, income),
            Outcome::Value(q27),
            "{income:?}"
        );
        assert_eq!(
            remittance_code(StatementForm::Form144, income),
            Outcome::Value(f144),
            "{income:?}"
        );
    }
    assert_eq!(
        remittance_code(StatementForm::Form27Q, N::OtherDividend),
        Outcome::Value("16")
    );
}

#[test]
fn form_144_codes_other_dividend_as_the_first_serial_of_s207_table() {
    // Derived: the 2025 Act s.207(1) Table (incometaxindia.gov.in, Income-tax Act 2025 as
    // amended by the Finance Act 2026, section 207, read 2026-12-08) has Sl. No. 1 "Dividend
    // [other than dividends specified against serial number 2]" at 20% and Sl. No. 2 the dividend
    // from a unit in an International Financial Services Centre at 10%. Part II's "other
    // dividend" (20%) is therefore Sl. No. 1, which Form No. 144 (27Q) version 1.1, sheet
    // "FIleformat_R", Annexure 9 under section code 1057 (row 547) codes "73".
    assert_eq!(
        remittance_code(StatementForm::Form144, NonResidentIncome::OtherDividend),
        Outcome::Value("73")
    );
}
