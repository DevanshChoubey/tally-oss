//! Round s110: surcharge with marginal relief, no PAN, the employer's NPS contribution, the tax
//! year 2025-26 and the age rule, in the year's tax on salary.
//!
//! Provenance: `derived` by hand from the sources named in `income_tax.rs` and its modules
//! (First Schedules to the Finance Acts 2025 and 2026; Income-tax Act 2025 s.202, s.397(2)(b)(i)
//! and s.124; CBDT Circular 28/2016), one figure from ICAI's worked example. Each test writes its
//! working. Not run while written: the owner runs the suite at the end of the round.
//!
//! Slab tax used throughout. s.202(1): 3,00,000 on 24,00,000, then 30%. Regular, under 60:
//! 1,12,500 on 10,00,000, then 30%.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use common::rs;
use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_payroll::income_tax::{NpsInput, TaxInput, TaxWorking, monthly_tds, tax_year};
use ledgerly_payroll::masters::TaxRegime;
use time::macros::date;

const NEW: TaxRegime = TaxRegime::Section202;
const REGULAR: TaxRegime = TaxRegime::Regular;

/// March, with the whole year's `salary` paid.
fn year(regime: TaxRegime, salary: i64) -> TaxInput {
    TaxInput {
        regime,
        resident: true,
        pan_furnished: true,
        date_of_birth: Some(date!(1990 - 06 - 15)),
        month: date!(2027 - 03 - 01),
        salary_to_date: rs(salary),
        salary_this_month: Paise::ZERO,
        projected: Paise::ZERO,
        leaving: None,
        previous_salary: Paise::ZERO,
        professional_tax: Paise::ZERO,
        tax_to_date: Paise::ZERO,
        previous_tax: Paise::ZERO,
        nps: NpsInput::default(),
    }
}

/// The year whose total income is `income`: the standard deduction added back.
fn on_income(regime: TaxRegime, income: i64) -> TaxInput {
    let deduction = match regime {
        TaxRegime::Section202 => 75_000,
        TaxRegime::Regular => 50_000,
    };
    year(regime, income + deduction)
}

fn work(i: &TaxInput) -> TaxWorking {
    match monthly_tds(i).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refused(i: &TaxInput) -> bool {
    monthly_tds(i).unwrap().is_unsupported()
}

/// Tax, surcharge after relief, relief, cess and the year's tax, in rupees.
fn check(i: &TaxInput, [tax, surcharge, relief, cess, annual]: [i64; 5]) {
    let w = work(i);
    let ti = w.total_income;
    assert_eq!(w.tax, rs(tax), "tax on {ti:?}");
    assert_eq!(w.surcharge, rs(surcharge), "surcharge on {ti:?}");
    assert_eq!(w.marginal_relief, rs(relief), "relief on {ti:?}");
    assert_eq!(w.cess, rs(cess), "cess on {ti:?}");
    assert_eq!(w.annual, rs(annual), "year's tax on {ti:?}");
}

#[test]
fn surcharge_and_marginal_relief_under_section_202() {
    // 50,00,000: 3,00,000 + 30% of 26,00,000 = 10,80,000, no surcharge; cess 43,200.
    check(
        &on_income(NEW, 50_00_000),
        [10_80_000, 0, 0, 43_200, 11_23_200],
    );
    // 51,00,000: 11,10,000 + 10% = 12,21,000; at most 10,80,000 + 1,00,000 = 11,80,000: relief
    // 41,000, surcharge 70,000; cess 4% of 11,80,000 = 47,200.
    check(
        &on_income(NEW, 51_00_000),
        [11_10_000, 70_000, 41_000, 47_200, 12_27_200],
    );
    // 60,00,000: 13,80,000 + 1,38,000 = 15,18,000, below 10,80,000 + 10,00,000; cess 60,720.
    check(
        &on_income(NEW, 60_00_000),
        [13_80_000, 1_38_000, 0, 60_720, 15_78_720],
    );
    // 1,01,00,000: 26,10,000 + 15% = 30,01,500; at most 25,80,000 × 110% + 1,00,000 =
    // 29,38,000: relief 63,500, surcharge 3,28,000; cess 1,17,520.
    check(
        &on_income(NEW, 1_01_00_000),
        [26_10_000, 3_28_000, 63_500, 1_17_520, 30_55_520],
    );
    // provenance: ICAI chapter 9 (93405bos-aps5909-ch9.pdf, 9.42): 1,01,50,000, tax 26,25,000,
    // relief 30,750, tax and surcharge 29,88,000, so surcharge 3,63,000; cess 1,19,520; 31,07,520.
    check(
        &on_income(NEW, 1_01_50_000),
        [26_25_000, 3_63_000, 30_750, 1_19_520, 31_07_520],
    );
    // 2,01,00,000: 56,10,000 + 25% = 70,12,500; at most 55,80,000 × 115% + 1,00,000 =
    // 65,17,000: relief 4,95,500, surcharge 9,07,000; cess 2,60,680.
    check(
        &on_income(NEW, 2_01_00_000),
        [56_10_000, 9_07_000, 4_95_500, 2_60_680, 67_77_680],
    );
    // 6,00,00,000: 1,75,80,000 + 25% (not 37%) 43,95,000 = 2,19,75,000; cess 8,79,000.
    check(
        &on_income(NEW, 6_00_00_000),
        [1_75_80_000, 43_95_000, 0, 8_79_000, 2_28_54_000],
    );
}

#[test]
fn surcharge_above_five_crore_in_the_regular_regime() {
    // 6,00,00,000: 1,12,500 + 30% of 5,90,00,000 = 1,78,12,500; 37% = 65,90,625; together
    // 2,44,03,125; cess 9,76,125.
    check(
        &on_income(REGULAR, 6_00_00_000),
        [1_78_12_500, 65_90_625, 0, 9_76_125, 2_53_79_250],
    );
    // 5,01,00,000: 1,48,42,500 × 137% = 2,03,34,225; at most 1,48,12,500 × 125% + 1,00,000 =
    // 1,86,15,625: relief 17,18,600, surcharge 37,73,125; cess 7,44,625.
    check(
        &on_income(REGULAR, 5_01_00_000),
        [1_48_42_500, 37_73_125, 17_18_600, 7_44_625, 1_93_60_250],
    );
}

#[test]
fn without_a_pan_only_what_s_397_settles_is_worked() {
    let no_pan = |income: i64| TaxInput {
        pan_furnished: false,
        ..on_income(NEW, income)
    };
    // 4,00,000: within the slab without tax, nothing to deduct.
    assert_eq!(work(&no_pan(4_00_000)).annual, Paise::ZERO);
    // 60,00,000: tax and surcharge 15,18,000, above 20% = 12,00,000: the average rate, with cess.
    assert_eq!(work(&no_pan(60_00_000)).annual, rs(15_78_720));
    // 42,00,000: tax 3,00,000 + 30% of 18,00,000 = 8,40,000, just 20%; cess 33,600.
    assert_eq!(work(&no_pan(42_00_000)).annual, rs(8_73_600));
    // 41,00,000: tax 8,10,000, below 20% = 8,20,000: whether cess is added to 20% is not settled.
    assert!(refused(&no_pan(41_00_000)));
    // 10,00,000: the rebate takes the tax to nil; not settled.
    assert!(refused(&no_pan(10_00_000)));
}

fn with_nps(regime: TaxRegime, contribution: i64) -> TaxInput {
    TaxInput {
        nps: NpsInput {
            contribution_to_date: rs(contribution),
            salary_to_date: rs(12_00_000),
            ..NpsInput::default()
        },
        ..year(regime, 20_00_000)
    }
}

#[test]
fn the_employers_nps_is_added_to_salary_and_deducted_up_to_the_limit() {
    // s.202: basic 12,00,000, limit 14% = 1,68,000. Contribution 1,68,000: 21,68,000 less 75,000
    // less 1,68,000 = 19,25,000; tax 1,20,000 + 20% of 3,25,000 = 1,85,000; cess 7,400.
    let w = work(&with_nps(NEW, 1_68_000));
    assert_eq!(w.gross, rs(21_68_000));
    assert_eq!(w.nps_deduction, rs(1_68_000));
    assert_eq!(w.total_income, rs(19_25_000));
    assert_eq!(w.annual, rs(1_92_400));
    // Contribution 2,00,000: 22,00,000 less 75,000 less 1,68,000 = 19,57,000; tax 1,20,000 +
    // 71,400 = 1,91,400; cess 7,656; 1,99,056, to the nearest ten 1,99,060.
    let w = work(&with_nps(NEW, 2_00_000));
    assert_eq!(w.total_income, rs(19_57_000));
    assert_eq!(w.annual, rs(1_99_060));
    // Regular, 10% = 1,20,000: 21,20,000 less 50,000 less 1,20,000 = 19,50,000; tax 1,12,500 +
    // 2,85,000 = 3,97,500; cess 15,900.
    assert_eq!(work(&with_nps(REGULAR, 1_20_000)).annual, rs(4_13_400));
    // Above 10% it turns on whether the employer is a Government.
    assert!(refused(&with_nps(REGULAR, 1_20_001)));
}

#[test]
fn the_nps_contribution_is_projected_for_the_months_left() {
    // April: pay 1,50,000 × 12 = 18,00,000 and NPS 10,000 × 12 = 1,20,000, within 14% of
    // 12,00,000: 19,20,000 less 75,000 less 1,20,000 = 17,25,000.
    let w = work(&TaxInput {
        month: date!(2026 - 04 - 01),
        salary_this_month: rs(1_50_000),
        projected: rs(1_50_000 * 11),
        nps: NpsInput {
            contribution_this_month: rs(10_000),
            contribution_projected: rs(10_000 * 11),
            salary_this_month: rs(1_00_000),
            salary_projected: rs(1_00_000 * 11),
            ..NpsInput::default()
        },
        ..year(NEW, 0)
    });
    assert_eq!(w.employer_nps, rs(1_20_000));
    assert_eq!(w.nps_deduction, rs(1_20_000));
    assert_eq!(w.total_income, rs(17_25_000));
}

#[test]
fn nps_cases_the_books_do_not_settle_are_refused() {
    // No earning marked as basic pay or dearness allowance.
    let mut none = with_nps(NEW, 1_00_000);
    none.nps.salary_to_date = Paise::ZERO;
    assert!(refused(&none));
    // Pay 40,00,000: provident fund at most 12% = 4,80,000, and NPS 2,80,000 = 7,60,000, above
    // 7,50,000. Without a provident fund, 2,80,000 is within it.
    let mut both = with_nps(NEW, 2_80_000);
    both.salary_to_date = rs(40_00_000);
    both.nps.salary_to_date = rs(20_00_000);
    assert!(!refused(&both));
    both.nps.employer_pf = true;
    assert!(refused(&both));
}

#[test]
fn the_tax_year_2025_26_has_the_same_figures() {
    // 18,00,000: tax 1,60,000, cess 6,400 (s.115BAC(1A) of the 1961 Act).
    let march = |on: Date| TaxInput {
        month: on,
        ..on_income(NEW, 18_00_000)
    };
    assert_eq!(work(&march(date!(2026 - 03 - 01))).annual, rs(1_66_400));
    assert_eq!(tax_year(date!(2026 - 03 - 01)), 2025);
    assert_eq!(tax_year(date!(2026 - 04 - 01)), 2026);
    assert!(refused(&march(date!(2025 - 03 - 01))));
    assert!(refused(&march(date!(2027 - 04 - 01))));
}

#[test]
fn a_birthday_on_the_first_of_april_counts_in_the_year_before_it() {
    // Regular, 4,50,000. Born 1-4-1967: 60 on 31-3-2027, 5% above 3,00,000 = 7,500. Born
    // 2-4-1967: under 60, 5% above 2,50,000 = 10,000.
    let born = |on: Date| TaxInput {
        date_of_birth: Some(on),
        ..on_income(REGULAR, 4_50_000)
    };
    assert_eq!(work(&born(date!(1967 - 04 - 01))).tax, rs(7_500));
    assert_eq!(work(&born(date!(1967 - 04 - 02))).tax, rs(10_000));
}

#[test]
fn without_a_date_of_birth_only_an_income_no_age_is_taxed_on_is_worked() {
    let unknown = |income: i64| TaxInput {
        date_of_birth: None,
        ..on_income(REGULAR, income)
    };
    assert_eq!(work(&unknown(2_50_000)).annual, Paise::ZERO);
    assert!(refused(&unknown(2_50_010)));
}
