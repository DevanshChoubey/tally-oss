//! Income tax on salary for 2026-27: the year's tax on the estimated salary and the month's
//! deduction.
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 as amended to 25-08-2026 (s.202(1)
//! slabs, s.19 standard deduction, s.156 rebate, s.516 rounding to ten rupees, s.392 average
//! rate) and the Finance Bill 2026 Part III Para A slabs and cl.3(16) cess of 4%, all read
//! 2026-11-30; the first test is `observed` in the product's income tax help (income 12,10,000:
//! tax 61,500, marginal relief leaves 10,000). Each test writes its working.
//!
//! Seen failing (round s26): with cess at 3%, both s.156(2) rebates removed, no rounding to ten
//! rupees, the months-left count off by one, earlier deductions and professional tax ignored,
//! the 80-and-over slabs never chosen and the four refusals removed, all eight failed on their
//! assertions.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use common::rs;
use ledgerly_core::{Date, Decimal, Outcome, Paise};
use ledgerly_payroll::income_tax::{TaxInput, TaxWorking, monthly_tds, months_left};
use ledgerly_payroll::masters::TaxRegime;
use time::macros::date;

fn input(month: Date, regime: TaxRegime) -> TaxInput {
    TaxInput {
        regime,
        resident: true,
        date_of_birth: Some(date!(1990 - 06 - 15)),
        month,
        salary_to_date: Paise::ZERO,
        salary_this_month: Paise::ZERO,
        fixed_this_month: Paise::ZERO,
        previous_salary: Paise::ZERO,
        professional_tax: Paise::ZERO,
        tax_to_date: Paise::ZERO,
        previous_tax: Paise::ZERO,
    }
}

/// April with a fixed monthly salary, projected for the eleven months left.
fn monthly(month: Date, regime: TaxRegime, salary: i64) -> TaxInput {
    TaxInput {
        salary_this_month: rs(salary),
        fixed_this_month: rs(salary),
        ..input(month, regime)
    }
}

fn work(i: &TaxInput) -> TaxWorking {
    match monthly_tds(i).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

const APRIL: Date = date!(2026 - 04 - 01);

#[test]
fn months_left_in_the_tax_year() {
    // provenance: derived — April has eleven months after it, March none.
    assert_eq!(months_left(APRIL), 11);
    assert_eq!(months_left(date!(2026 - 10 - 01)), 5);
    assert_eq!(months_left(date!(2027 - 03 - 01)), 0);
}

#[test]
fn marginal_relief_just_above_twelve_lakh() {
    // provenance: observed — help example: income 12,10,000, tax 61,500, relief to 10,000.
    // derived — salary 12,85,000 less standard deduction 75,000 = 12,10,000; slabs 20,000 +
    // 40,000 + 15% of 10,000 = 61,500; rebate 61,500 − 10,000 = 51,500; cess 4% of 10,000 = 400;
    // the year's tax 10,400, all due in March.
    let w = work(&TaxInput {
        salary_to_date: rs(11_85_000),
        salary_this_month: rs(1_00_000),
        ..input(date!(2027 - 03 - 01), TaxRegime::Section202)
    });
    assert_eq!(w.total_income, rs(12_10_000));
    assert_eq!(w.tax, rs(61_500));
    assert_eq!(w.rebate, rs(51_500));
    assert_eq!(w.cess, rs(400));
    assert_eq!(w.annual, rs(10_400));
    assert_eq!(w.monthly, Decimal::from(10_400));
}

#[test]
fn up_to_twelve_lakh_under_section_202_is_nil() {
    // provenance: derived — 1,00,000 × 12 = 12,00,000 less 75,000 = 11,25,000; tax 20,000 +
    // 10% of 3,25,000 = 52,500; rebate the whole 52,500 (s.156(2)(a)).
    let w = work(&monthly(APRIL, TaxRegime::Section202, 1_00_000));
    assert_eq!(w.gross, rs(12_00_000));
    assert_eq!(w.total_income, rs(11_25_000));
    assert_eq!(w.tax, rs(52_500));
    assert_eq!(w.annual, Paise::ZERO);
    assert_eq!(w.monthly, Decimal::ZERO);
}

#[test]
fn eighteen_lakh_under_section_202_spread_over_twelve_months() {
    // provenance: derived — 1,56,250 × 12 = 18,75,000 less 75,000 = 18,00,000; tax 20,000 +
    // 40,000 + 60,000 + 20% of 2,00,000 = 1,60,000; cess 6,400; the year 1,66,400; April's
    // share 1,66,400 ÷ 12 = 13,866.67 (exactly 1,66,400 over twelve).
    let w = work(&monthly(APRIL, TaxRegime::Section202, 1_56_250));
    assert_eq!(w.total_income, rs(18_00_000));
    assert_eq!(w.tax, rs(1_60_000));
    assert_eq!(w.rebate, Paise::ZERO);
    assert_eq!(w.annual, rs(1_66_400));
    assert_eq!(w.monthly * Decimal::from(12), Decimal::from(1_66_400));
}

#[test]
fn later_months_take_off_what_was_deducted_here_and_by_another_employer() {
    // provenance: derived — October, five months left: 9,37,500 to date + 1,56,250 + 1,56,250 ×
    // 5 = 18,75,000, the same year's tax 1,66,400. Deducted 83,202 here and 10,000 by the other
    // employer: 73,198 ÷ 6 = 12,199.666…
    let w = work(&TaxInput {
        salary_to_date: rs(9_37_500),
        tax_to_date: rs(83_202),
        previous_tax: rs(10_000),
        ..monthly(date!(2026 - 10 - 01), TaxRegime::Section202, 1_56_250)
    });
    assert_eq!(w.annual, rs(1_66_400));
    assert_eq!(w.months_left, 5);
    assert_eq!(w.monthly, Decimal::from(73_198) / Decimal::from(6));
    // Deducted more than the year's tax: nothing more this month.
    let over = work(&TaxInput {
        salary_to_date: rs(9_37_500),
        tax_to_date: rs(2_00_000),
        ..monthly(date!(2026 - 10 - 01), TaxRegime::Section202, 1_56_250)
    });
    assert_eq!(over.monthly, Decimal::ZERO);
}

#[test]
fn the_regular_regime_deducts_professional_tax_and_uses_the_age_slabs() {
    // provenance: derived — under 60: 6,00,000 less 50,000 less PT 2,500 = 5,47,500; tax
    // 12,500 + 20% of 47,500 = 22,000; cess 880; the year 22,880.
    let w = work(&TaxInput {
        professional_tax: rs(2_500),
        ..monthly(APRIL, TaxRegime::Regular, 50_000)
    });
    assert_eq!(w.total_income, rs(5_47_500));
    assert_eq!(w.tax, rs(22_000));
    assert_eq!(w.annual, rs(22_880));
    // 60 to under 80 (born 1-1-1960): 5,00,000 less 50,000 = 4,50,000; 5% of 1,50,000 = 7,500;
    // rebate s.156(1) 7,500 → nil.
    let senior = work(&TaxInput {
        date_of_birth: Some(date!(1960 - 01 - 01)),
        salary_to_date: rs(5_00_000),
        ..input(date!(2027 - 03 - 01), TaxRegime::Regular)
    });
    assert_eq!(senior.tax, rs(7_500));
    assert_eq!(senior.annual, Paise::ZERO);
    // 80 and over (born 1-5-1940): 9,50,000 less 50,000 = 9,00,000; 20% of 4,00,000 = 80,000;
    // cess 3,200; 83,200.
    let very = work(&TaxInput {
        date_of_birth: Some(date!(1940 - 05 - 01)),
        salary_to_date: rs(9_50_000),
        ..input(date!(2027 - 03 - 01), TaxRegime::Regular)
    });
    assert_eq!(very.tax, rs(80_000));
    assert_eq!(very.annual, rs(83_200));
}

#[test]
fn total_income_is_rounded_to_the_nearest_ten_rupees() {
    // provenance: derived — s.516: 6,00,005 → 6,00,010; 6,00,004 → 6,00,000.
    for (salary, total) in [(6_50_005, 6_00_010), (6_50_004, 6_00_000)] {
        let w = work(&TaxInput {
            salary_to_date: rs(salary),
            ..input(date!(2027 - 03 - 01), TaxRegime::Regular)
        });
        assert_eq!(w.total_income, rs(total), "{salary}");
    }
}

#[test]
fn cases_without_a_source_are_refused() {
    let refused = |i: TaxInput| monthly_tds(&i).unwrap().is_unsupported();
    assert!(refused(monthly(
        date!(2026 - 03 - 01),
        TaxRegime::Section202,
        50_000
    )));
    assert!(refused(TaxInput {
        resident: false,
        ..monthly(APRIL, TaxRegime::Section202, 50_000)
    }));
    // 5,00,000 × 12 = 60,00,000: surcharge.
    assert!(refused(monthly(APRIL, TaxRegime::Section202, 5_00_000)));
    assert!(refused(TaxInput {
        date_of_birth: None,
        ..monthly(APRIL, TaxRegime::Regular, 50_000)
    }));
}

#[test]
fn a_birthday_on_the_first_of_april_after_the_year_is_refused_in_the_regular_regime() {
    // provenance: derived. 5,00,000 less 50,000 = 4,50,000. Born 31-3-1967: sixty on 31-3-2027,
    // in the year; 5% above 3,00,000 = 7,500. Born 2-4-1967: under sixty; 5% above 2,50,000 =
    // 10,000. Born 1-4-1967: the slabs differ by whether sixty is reached on 31-3-2027 or on
    // 1-4-2027, which is not settled in what was read. The new regime has no age in it.
    let born = |d: Date, regime| TaxInput {
        date_of_birth: Some(d),
        salary_to_date: rs(5_00_000),
        ..input(date!(2027 - 03 - 01), regime)
    };
    assert_eq!(
        work(&born(date!(1967 - 03 - 31), TaxRegime::Regular)).tax,
        rs(7_500)
    );
    assert_eq!(
        work(&born(date!(1967 - 04 - 02), TaxRegime::Regular)).tax,
        rs(10_000)
    );
    for d in [date!(1967 - 04 - 01), date!(1947 - 04 - 01)] {
        match monthly_tds(&born(d, TaxRegime::Regular)).unwrap() {
            Outcome::Unsupported(u) => assert!(u.reason.contains("sixty or eighty"), "{u:?}"),
            Outcome::Value(w) => panic!("expected a refusal, got {w:?}"),
        }
        work(&born(d, TaxRegime::Section202));
    }
}
