//! Round s61: TDS on a sum to a non-resident in financial year 2023-24.
//!
//! provenance: derived from the Finance Act 2023 (read 2026-12-08 in the browser pane):
//! - First Schedule Part II (wm.incometaxindia.gov.in/w/first-schedule-102, "Finance Acts, Year
//!   2023"): items 1(b)(i)(O) and 1(b)(ii)(N), the whole of the other income, 30 per cent; item
//!   2(b)(xiv), a foreign company's any other income, 40 per cent (35 per cent from 2024-25 under
//!   the Finance (No. 2) Act 2024); interest in foreign currency, royalty, fees for technical
//!   services and other dividends 20 per cent; the foreign company's pre-1976 agreements 50 per
//!   cent; "Surcharge on income-tax": 10% over Rs 50 lakh up to Rs 1 crore and 15% over Rs 1 crore
//!   up to Rs 2 crore for an individual, 12% over Rs 1 crore for a firm, 2% over Rs 1 crore up to
//!   Rs 10 crore and 5% past it for a foreign company;
//! - s.2(5) and s.2(12) (incometaxindia.gov.in/finance-acts, Finance Acts as amended by Finance
//!   Act 2023, Section 2): Part II rates with surcharge, and Health and Education Cess of 4% of
//!   tax and surcharge on a sum to a non-resident;
//! - the Income-tax Act 1961 s.206AB as it stood in 2023 (section-206ab-2): a specified person
//!   answer is read for the year.
//!
//! Every figure below is the sum times the rate, worked out by hand.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Outcome, Paise};
use ledgerly_tds::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, NonResidentWorking,
    Regime, SurchargeBand, deduct_non_resident,
};
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn input(
    date: time::Date,
    deductee: DeducteeType,
    income: NonResidentIncome,
    amount: Paise,
) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount,
        pan_furnished: true,
        year_so_far: Paise::ZERO,
        answers: NonResidentAnswers {
            income: Some(income),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
        non_filer: Some(false),
    }
}

fn worked(i: &NonResidentInput) -> NonResidentWorking {
    match deduct_non_resident(i) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

#[test]
fn a_foreign_companys_other_income_is_40_per_cent_in_2023_24_and_35_from_2024_25() {
    let company = DeducteeType::Company;
    let other = NonResidentIncome::OtherIncome;
    // 31-3-2024: 1,00,000 x 40% = 40,000; cess 4% = 1,600; total 41,600.
    let w = worked(&input(date!(2024 - 03 - 31), company, other, rs(100_000)));
    assert_eq!(w.regime, Regime::Act1961);
    assert_eq!(
        (w.income_tax, w.surcharge, w.cess, w.total),
        (rs(40_000), Paise::ZERO, rs(1_600), rs(41_600))
    );
    // 1-4-2024: 35% = 35,000; cess 1,400; total 36,400.
    let w = worked(&input(date!(2024 - 04 - 01), company, other, rs(100_000)));
    assert_eq!((w.income_tax, w.total), (rs(35_000), rs(36_400)));
}

#[test]
fn the_other_2023_24_lines_take_the_finance_act_2023_rates() {
    let day = date!(2023 - 07 - 10);
    // Other income of a non-resident individual: 30% of 1,00,000 = 30,000; cess 1,200.
    let w = worked(&input(
        day,
        DeducteeType::IndividualHuf,
        NonResidentIncome::OtherIncome,
        rs(100_000),
    ));
    assert_eq!(
        (w.income_tax, w.cess, w.total),
        (rs(30_000), rs(1_200), rs(31_200))
    );
    // Royalty to a foreign company: 20% = 20,000; cess 800.
    let w = worked(&input(
        day,
        DeducteeType::Company,
        NonResidentIncome::Royalty,
        rs(100_000),
    ));
    assert_eq!(w.total, rs(20_800));
    // Fees for technical services, agreement before 1-4-1976, foreign company: 50% = 50,000;
    // cess 2,000.
    let w = worked(&input(
        day,
        DeducteeType::Company,
        NonResidentIncome::TechnicalServicesAgreementBefore1976,
        rs(100_000),
    ));
    assert_eq!(w.total, rs(52_000));
}

#[test]
fn the_2023_24_surcharge_bands() {
    // Foreign company past Rs 10 crore: other income 40% of 1,00,000 = 40,000; surcharge 5% =
    // 2,000; cess 4% of 42,000 = 1,680; total 43,680.
    let mut i = input(
        date!(2023 - 11 - 01),
        DeducteeType::Company,
        NonResidentIncome::OtherIncome,
        rs(100_000),
    );
    i.answers.within_surcharge_threshold = Some(false);
    i.answers.past_threshold = Some(SurchargeBand::Over10Crore);
    let w = worked(&i);
    assert_eq!(
        (w.income_tax, w.surcharge, w.cess, w.total),
        (rs(40_000), rs(2_000), rs(1_680), rs(43_680))
    );
}

#[test]
fn a_2023_24_sum_needs_the_specified_person_answer() {
    let mut i = input(
        date!(2023 - 11 - 01),
        DeducteeType::Company,
        NonResidentIncome::Royalty,
        rs(100_000),
    );
    i.non_filer = None;
    assert!(matches!(
        deduct_non_resident(&i),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn before_2023_24_a_sum_to_a_non_resident_is_refused() {
    match deduct_non_resident(&input(
        date!(2023 - 03 - 31),
        DeducteeType::Company,
        NonResidentIncome::Royalty,
        rs(100_000),
    )) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("2023-24"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
}
