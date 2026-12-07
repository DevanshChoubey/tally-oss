//! Round s54: surcharge past the first threshold on a sum to a non-resident (law list item 5).
//!
//! Provenance (derived; read 2026-12-08 in the browser pane, wm.incometaxindia.gov.in): Part II
//! of the First Schedule, "Surcharge on income-tax", of the Finance (No. 2) Act 2024
//! (/w/first-schedule-101, site "Year 2024 (No. 2)"), the Finance Act 2025 (/w/first-schedule-100,
//! "Year 2025"; its Part I is for the assessment year commencing 1 April 2025) and the Finance Act
//! 2026 (/w/first-schedule-104, "Year 2026"; Part II for s.393 of the Income-tax Act 2025). The
//! band turns on "the income or the aggregate of such incomes paid or likely to be paid and subject
//! to the deduction", which the payee's answer gives:
//! * an individual, HUF, AOP (not of companies only), BOI or artificial juridical person: 10% of
//!   the tax over Rs 50 lakh up to Rs 1 crore, 15% over Rs 1 crore up to Rs 2 crore (both with
//!   dividends and capital gains included, so the band is the same whatever the sum is); above
//!   Rs 2 crore 25%, 37% or 15% according to the dividend and capital gains part and s.115BAC(1A)
//!   (2026: s.202), which the books do not settle: refused;
//! * a firm: 12% over Rs 1 crore;
//! * a company other than a domestic company: 2% over Rs 1 crore up to Rs 10 crore, 5% over Rs 10
//!   crore;
//! * "Other" may be a co-operative society (7% / 12% over Rs 1 crore / Rs 10 crore) or an AOP of
//!   companies only (10% / 15%): refused.
//!   The same in all three years. Cess 4% of tax and surcharge (s.2(12) of the 2024 (No. 2) and 2025
//!   Acts, s.3(16) of the 2026 Act). No marginal relief in Part II.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::Outcome;
use ledgerly_core::{Date, Paise};
use ledgerly_tds::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, SurchargeBand,
    deduct_non_resident,
};
use time::macros::date;

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn past(band: Option<SurchargeBand>) -> NonResidentAnswers {
    NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(false),
        past_threshold: band,
    }
}

fn input(
    date: Date,
    deductee: DeducteeType,
    year_so_far: Paise,
    band: Option<SurchargeBand>,
) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount: rupees(10_00_000),
        pan_furnished: true,
        year_so_far,
        answers: past(band),
        non_filer: Some(false),
    }
}

/// (income-tax, surcharge, cess, total) in rupees.
fn figures(i: &NonResidentInput) -> (Paise, Paise, Paise, Paise) {
    match deduct_non_resident(i) {
        Ok(Outcome::Value(w)) => (w.income_tax, w.surcharge, w.cess, w.total),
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
    date!(2024 - 09 - 10),
    date!(2025 - 09 - 10),
    date!(2026 - 09 - 10),
];

#[test]
fn an_individual_over_50_lakh_up_to_1_crore_pays_10_per_cent_surcharge() {
    // 10,00,000 x 30% = 3,00,000; surcharge 10% = 30,000; cess 4% of 3,30,000 = 13,200;
    // total 3,43,200.
    for day in YEARS {
        let i = input(
            day,
            DeducteeType::IndividualHuf,
            rupees(45_00_000),
            Some(SurchargeBand::Over50LakhTo1Crore),
        );
        assert_eq!(
            figures(&i),
            (
                rupees(3_00_000),
                rupees(30_000),
                rupees(13_200),
                rupees(3_43_200)
            ),
            "{day}"
        );
    }
}

#[test]
fn an_individual_over_1_crore_up_to_2_crore_pays_15_per_cent_surcharge() {
    // 3,00,000 tax; surcharge 15% = 45,000; cess 4% of 3,45,000 = 13,800; total 3,58,800.
    for day in YEARS {
        let i = input(
            day,
            DeducteeType::IndividualHuf,
            Paise::new(0),
            Some(SurchargeBand::Over1CroreTo2Crore),
        );
        assert_eq!(
            figures(&i),
            (
                rupees(3_00_000),
                rupees(45_000),
                rupees(13_800),
                rupees(3_58_800)
            ),
            "{day}"
        );
    }
}

#[test]
fn a_firm_past_1_crore_pays_12_per_cent_surcharge_in_every_band() {
    // 3,00,000 tax; surcharge 12% = 36,000; cess 4% of 3,36,000 = 13,440; total 3,49,440.
    for day in YEARS {
        for band in [
            SurchargeBand::Over1CroreTo2Crore,
            SurchargeBand::Over2CroreTo10Crore,
            SurchargeBand::Over10Crore,
        ] {
            let i = input(day, DeducteeType::Firm, Paise::new(0), Some(band));
            assert_eq!(
                figures(&i),
                (
                    rupees(3_00_000),
                    rupees(36_000),
                    rupees(13_440),
                    rupees(3_49_440)
                ),
                "{day} {band:?}"
            );
        }
    }
}

#[test]
fn a_foreign_company_pays_2_per_cent_up_to_10_crore_and_5_per_cent_past_it() {
    // 10,00,000 x 35% = 3,50,000. Up to Rs 10 crore: 2% = 7,000; cess 4% of 3,57,000 = 14,280;
    // total 3,71,280. Past Rs 10 crore: 5% = 17,500; cess 4% of 3,67,500 = 14,700; total
    // 3,82,200.
    for day in YEARS {
        for band in [
            SurchargeBand::Over1CroreTo2Crore,
            SurchargeBand::Over2CroreTo10Crore,
        ] {
            let i = input(day, DeducteeType::Company, Paise::new(0), Some(band));
            assert_eq!(
                figures(&i),
                (
                    rupees(3_50_000),
                    rupees(7_000),
                    rupees(14_280),
                    rupees(3_71_280)
                ),
                "{day} {band:?}"
            );
        }
        let i = input(
            day,
            DeducteeType::Company,
            Paise::new(0),
            Some(SurchargeBand::Over10Crore),
        );
        assert_eq!(
            figures(&i),
            (
                rupees(3_50_000),
                rupees(17_500),
                rupees(14_700),
                rupees(3_82_200)
            ),
            "{day}"
        );
    }
}

#[test]
fn an_individual_past_2_crore_is_refused() {
    for band in [
        SurchargeBand::Over2CroreTo10Crore,
        SurchargeBand::Over10Crore,
    ] {
        let why = refused(&input(
            YEARS[1],
            DeducteeType::IndividualHuf,
            Paise::new(0),
            Some(band),
        ));
        assert!(why.contains("2 crore"), "{why}");
    }
}

#[test]
fn any_other_payee_past_the_threshold_is_refused() {
    let why = refused(&input(
        YEARS[1],
        DeducteeType::Other,
        Paise::new(0),
        Some(SurchargeBand::Over50LakhTo1Crore),
    ));
    assert!(why.contains("co-operative"), "{why}");
}

#[test]
fn a_band_below_the_payee_s_first_threshold_contradicts_the_answer_and_is_refused() {
    // A firm or a foreign company pays no surcharge up to Rs 1 crore.
    for deductee in [DeducteeType::Firm, DeducteeType::Company] {
        let why = refused(&input(
            YEARS[0],
            deductee,
            Paise::new(0),
            Some(SurchargeBand::Over50LakhTo1Crore),
        ));
        assert!(why.contains("first threshold"), "{why}");
    }
}

#[test]
fn past_the_threshold_with_no_band_answered_is_refused() {
    let why = refused(&input(YEARS[2], DeducteeType::Firm, Paise::new(0), None));
    assert!(why.contains("band"), "{why}");
}

#[test]
fn the_books_past_the_band_s_top_are_refused() {
    // 95,00,000 already paid this year plus 10,00,000 is 1,05,00,000: past Rs 1 crore.
    let why = refused(&input(
        YEARS[1],
        DeducteeType::IndividualHuf,
        rupees(95_00_000),
        Some(SurchargeBand::Over50LakhTo1Crore),
    ));
    assert!(why.contains("books"), "{why}");
}
