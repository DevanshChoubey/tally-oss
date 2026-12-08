//! Tax deducted on a sum paid to a non-resident (1961 s.195; 2025 s.393(2) Table Sl. 17).
//!
//! Provenance (derived; read 2026-12-01 on incometaxindia.gov.in, Finance Acts and the Acts):
//! * 2024-25: Finance (No. 2) Act 2024 s.2(5) (s.195 at the rates of Part II of the First
//!   Schedule plus surcharge), s.2(12) (Health and Education Cess, 4% of tax and surcharge; the
//!   proviso exempts only a domestic company or a person resident in India), s.1(2)(a) (s.2
//!   deemed in force from 1 April 2024). Part II item 1(b)(i)(O) and 1(b)(ii)(N): "on the whole
//!   of the other income" 30 per cent; item 2(b)(xiv): "on any other income" 35 per cent.
//!   Surcharge on item 1 for an individual, HUF, AOP, BOI or artificial juridical person starts
//!   where the sums "paid or likely to be paid" exceed fifty lakh rupees; for a firm, a
//!   co-operative society and item 2 (a foreign company) where they exceed one crore rupees.
//! * 2025-26: Finance Act 2025 s.2(5), s.2(12), s.1(2)(a) (in force 1 April 2025); Part II the
//!   same lines and rates (30, 30, 35) and the same thresholds.
//! * 2026-27: Income-tax Act 2025 s.393(2) Table Sl. 17 (any other sum chargeable, to a
//!   non-resident not a company or a foreign company, at the rates in force); Finance Act 2026
//!   s.3(7) Table row 1 (Part II rates and surcharge), s.3(16) (cess 4%), s.3(17)(i), s.1(2)(a)
//!   (in force 1 April 2026); Part II 1(b)(i)(O) and 1(b)(ii)(N) 30%, 2(b)(xiv) 35%, the same
//!   thresholds.
//!
//! Seen failing: the first eight failed against a stub that refused everything; the
//! specified-person test failed before the s.206AB answer was read. Break-checked: the
//! threshold test with `>=` for "exceeds" (failed), and the three figure tests with a 3% cess
//! (failed).

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use ledgerly_tds::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, Regime,
    deduct_non_resident,
};
use time::macros::date;

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn answered() -> NonResidentAnswers {
    NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    }
}

fn input(date: Date, deductee: DeducteeType, amount: Paise) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount,
        pan_furnished: true,
        year_so_far: Paise::new(0),
        answers: answered(),
        non_filer: Some(false),
    }
}

fn worked(i: &NonResidentInput) -> ledgerly_tds::NonResidentWorking {
    match deduct_non_resident(i) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

fn refused(i: &NonResidentInput) -> String {
    match deduct_non_resident(i) {
        Ok(Outcome::Unsupported(u)) => format!("{} | {}", u.what, u.reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn other_income_to_a_non_resident_person_is_30_per_cent_plus_4_per_cent_cess_in_each_year() {
    // Derived: 1,00,000 x 30% = 30,000 tax; surcharge nil (within fifty lakh rupees);
    // cess 4% of (30,000 + 0) = 1,200; total 31,200.
    for (day, regime, provision) in [
        (date!(2024 - 08 - 01), Regime::Act1961, "195"),
        (date!(2025 - 08 - 01), Regime::Act1961, "195"),
        (date!(2026 - 08 - 01), Regime::Act2025, "393(2) Sl. 17"),
    ] {
        for kind in [
            DeducteeType::IndividualHuf,
            DeducteeType::Firm,
            DeducteeType::Other,
        ] {
            let w = worked(&input(day, kind, rupees(100_000)));
            assert_eq!(w.regime, regime, "{day}");
            assert_eq!(w.provision, provision, "{day}");
            assert_eq!(w.income, NonResidentIncome::OtherIncome, "{day}");
            assert_eq!(w.rate, Rate(Decimal::from(30)), "{day} {kind:?}");
            assert_eq!(w.income_tax, rupees(30_000), "{day} {kind:?}");
            assert_eq!(w.surcharge, Paise::new(0), "{day} {kind:?}");
            assert_eq!(w.cess, rupees(1_200), "{day} {kind:?}");
            assert_eq!(w.total, rupees(31_200), "{day} {kind:?}");
        }
    }
}

#[test]
fn other_income_to_a_foreign_company_is_35_per_cent_plus_cess() {
    // Derived: 1,00,000 x 35% = 35,000; surcharge nil (within one crore rupees);
    // cess 4% of 35,000 = 1,400; total 36,400.
    for day in [
        date!(2024 - 08 - 01),
        date!(2025 - 08 - 01),
        date!(2026 - 08 - 01),
    ] {
        let w = worked(&input(day, DeducteeType::Company, rupees(100_000)));
        assert_eq!(w.rate, Rate(Decimal::from(35)), "{day}");
        assert_eq!(w.income_tax, rupees(35_000), "{day}");
        assert_eq!(w.cess, rupees(1_400), "{day}");
        assert_eq!(w.total, rupees(36_400), "{day}");
    }
}

#[test]
fn cess_rounds_half_up_to_the_paisa_on_tax_and_surcharge() {
    // Derived: 333.33 x 30% = 99.999 -> 100.00 (half up to the paisa); cess 4% of 100.00 = 4.00.
    let w = worked(&input(
        date!(2025 - 08 - 01),
        DeducteeType::IndividualHuf,
        Paise::new(33_333),
    ));
    assert_eq!(w.income_tax, Paise::new(10_000));
    assert_eq!(w.cess, Paise::new(400));
    assert_eq!(w.total, Paise::new(10_400));
}

#[test]
fn every_unanswered_fact_is_refused() {
    let day = date!(2025 - 08 - 01);
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.answers.income = None;
    assert!(refused(&i).contains("kind of income"), "{}", refused(&i));

    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.answers.treaty_claimed = None;
    assert!(refused(&i).contains("treaty"), "{}", refused(&i));

    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.answers.within_surcharge_threshold = None;
    assert!(refused(&i).contains("surcharge"), "{}", refused(&i));
}

#[test]
fn a_treaty_claim_and_a_sum_past_the_threshold_are_refused_and_a_missing_pan_is_marked() {
    let day = date!(2025 - 08 - 01);
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.answers.treaty_claimed = Some(true);
    assert!(refused(&i).contains("treaty"), "{}", refused(&i));

    // Round s55: without a PAN other income is deducted at the rates in force, which are above
    // s.206AA's 20% (`s55_non_resident_no_pan.rs`); it was refused before.
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.pan_furnished = false;
    assert!(worked(&i).without_pan);

    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.answers.within_surcharge_threshold = Some(false);
    assert!(refused(&i).contains("surcharge"), "{}", refused(&i));
}

#[test]
fn the_books_past_the_threshold_override_an_answer_that_they_stay_within_it() {
    let day = date!(2025 - 08 - 01);
    // Fifty lakh rupees for a person; this bill takes the year to 50,00,001.
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1));
    i.year_so_far = rupees(5_000_000);
    assert!(refused(&i).contains("surcharge"), "{}", refused(&i));
    // Exactly fifty lakh rupees does not exceed it.
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1));
    i.year_so_far = rupees(4_999_999);
    assert_eq!(worked(&i).surcharge, Paise::new(0));
    // A firm's threshold is one crore rupees.
    let mut i = input(day, DeducteeType::Firm, rupees(1));
    i.year_so_far = rupees(9_999_999);
    assert_eq!(worked(&i).surcharge, Paise::new(0));
    let mut i = input(day, DeducteeType::Firm, rupees(1));
    i.year_so_far = rupees(10_000_000);
    assert!(refused(&i).contains("surcharge"), "{}", refused(&i));
}

#[test]
fn dates_outside_the_read_finance_acts_are_refused() {
    // Round s61 read the Finance Act 2023, so the early date moved from 31-3-2024 to 31-3-2023,
    // before Ledgerly's first rule version.
    let early = input(
        date!(2023 - 03 - 31),
        DeducteeType::IndividualHuf,
        rupees(1_000),
    );
    assert!(
        refused(&early).contains("before 1 April 2023"),
        "{}",
        refused(&early)
    );
    let late = input(
        date!(2027 - 04 - 01),
        DeducteeType::IndividualHuf,
        rupees(1_000),
    );
    assert!(refused(&late).contains("2027-28"), "{}", refused(&late));
}

#[test]
fn a_negative_sum_is_an_error() {
    let i = input(
        date!(2025 - 08 - 01),
        DeducteeType::IndividualHuf,
        Paise::new(-1),
    );
    assert!(deduct_non_resident(&i).is_err());
}

#[test]
fn in_2024_25_the_specified_person_answer_is_needed_and_yes_is_refused() {
    // s.206AB (1961, as amended by the Finance (No. 2) Act 2024; omitted from 1 April 2025):
    // the higher rate applies to a specified person, which excludes a non-resident without a
    // permanent establishment in India; the books do not hold that, so the answer is asked.
    let day = date!(2024 - 08 - 01);
    let mut i = input(day, DeducteeType::IndividualHuf, rupees(1_000));
    i.non_filer = None;
    assert!(refused(&i).contains("206AB"), "{}", refused(&i));
    i.non_filer = Some(true);
    assert!(refused(&i).contains("206AB"), "{}", refused(&i));
    i.non_filer = Some(false);
    assert_eq!(worked(&i).total, Paise::new(31_200));
    // From 1 April 2025 the answer is not read.
    let mut later = input(
        date!(2025 - 04 - 01),
        DeducteeType::IndividualHuf,
        rupees(1_000),
    );
    later.non_filer = None;
    assert_eq!(worked(&later).total, Paise::new(31_200));
}
