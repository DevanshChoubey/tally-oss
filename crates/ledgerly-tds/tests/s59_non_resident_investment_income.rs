//! Round s59: the Part II line for a non-resident Indian's investment income on a sum to a
//! non-resident (1961 s.195; 2025 Act s.393(2) Table Sl. 17), and its Form 27Q / Form 144 codes.
//!
//! Provenance (derived):
//! * Rate, read 2026-12-08 in the browser pane: Part II of the First Schedule to the Finance
//!   (No. 2) Act 2024 (wm.incometaxindia.gov.in/w/first-schedule-101), the Finance Act 2025
//!   (/w/first-schedule-100) and the Finance Act 2026 (/w/first-schedule-104), the same in all
//!   three: item 1(b)(i)(A), in the case of a non-resident Indian, "on investment income" 20%;
//!   its Explanation takes "investment income" and "non-resident Indian" from Chapter XII-A of
//!   the 1961 Act (2026: s.212 of the 2025 Act). Cess 4% of tax and surcharge. No line for any
//!   other payee.
//! * Definitions, the 2025 Act s.212 (incometaxindia.gov.in, Income-tax Act 2025 as amended by
//!   the Finance Act 2026, section 212, read 2026-12-08): "investment income" means any income
//!   derived from a foreign exchange asset; a "non-resident Indian" is an individual, not a
//!   resident, who is a citizen of India or a person of Indian origin.
//! * Without a PAN: the rate is the higher of the rate in force and 20% (1961 s.206AA(1); 2025
//!   Act s.397(2)(b)(i)); 20% is not below the floor, so the figure is the same.
//! * Codes: Form 27Q file format version 7.5 (sheet `File Format_R`, tinpan.proteantech.in):
//!   Annexure 2 row 264 (section code "195"), Annexure 8 row 440 (INVESTMENT INCOME 28). Form No.
//!   144 (27Q) file format version 1.1 (sheet `FIleformat_R`, same source): Annexure 2 row 261
//!   (s.393(2) Table Sl. 17 is "1057"), Annexure 9 under 1057 row 549 (Investment income 28).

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

fn input(date: Date, deductee: DeducteeType, pan_furnished: bool) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount: rupees(100_000),
        pan_furnished,
        year_so_far: Paise::new(0),
        answers: NonResidentAnswers {
            income: Some(NonResidentIncome::InvestmentIncome),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
        non_filer: Some(false),
    }
}

const YEARS: [Date; 3] = [
    date!(2024 - 08 - 01),
    date!(2025 - 08 - 01),
    date!(2026 - 08 - 01),
];

#[test]
fn a_non_resident_indians_investment_income_is_20_per_cent_plus_cess_with_or_without_a_pan() {
    // Derived: 1,00,000 x 20% = 20,000 tax; surcharge nil (within the first threshold); cess 4%
    // of 20,000 = 800; total 20,800. Without a PAN the higher of 20% and 20% is 20%.
    for day in YEARS {
        for pan in [true, false] {
            match deduct_non_resident(&input(day, DeducteeType::IndividualHuf, pan)) {
                Ok(Outcome::Value(w)) => {
                    assert_eq!(w.income, NonResidentIncome::InvestmentIncome, "{day} {pan}");
                    assert_eq!(w.rate, Rate(Decimal::from(20)), "{day} {pan}");
                    assert_eq!(w.income_tax, rupees(20_000), "{day} {pan}");
                    assert_eq!(w.surcharge, rupees(0), "{day} {pan}");
                    assert_eq!(w.cess, rupees(800), "{day} {pan}");
                    assert_eq!(w.total, rupees(20_800), "{day} {pan}");
                    assert_eq!(w.without_pan, !pan, "{day} {pan}");
                }
                other => panic!("{day} {pan}: expected a working, got {other:?}"),
            }
        }
    }
}

#[test]
fn investment_income_is_refused_for_a_payee_that_is_not_an_individual() {
    // Derived: item 1(b)(i)(A) is only for a non-resident Indian, an individual (s.212(d)); the
    // lines for any other non-resident and for a foreign company have no investment income line.
    for day in YEARS {
        for payee in [
            DeducteeType::Firm,
            DeducteeType::Other,
            DeducteeType::Company,
        ] {
            match deduct_non_resident(&input(day, payee, true)) {
                Ok(Outcome::Unsupported(u)) => {
                    assert!(
                        u.reason.contains("non-resident Indian"),
                        "{day} {payee:?}: {}",
                        u.reason
                    );
                }
                other => panic!("{day} {payee:?}: expected a refusal, got {other:?}"),
            }
        }
    }
}

#[test]
fn investment_income_codes_28_in_both_forms() {
    assert_eq!(
        non_resident_section_code(StatementForm::Form27Q, NonResidentIncome::InvestmentIncome),
        Outcome::Value("195")
    );
    assert_eq!(
        non_resident_section_code(StatementForm::Form144, NonResidentIncome::InvestmentIncome),
        Outcome::Value("1057")
    );
    for form in [StatementForm::Form27Q, StatementForm::Form144] {
        assert_eq!(
            remittance_code(form, NonResidentIncome::InvestmentIncome),
            Outcome::Value("28"),
            "{form:?}"
        );
    }
}
