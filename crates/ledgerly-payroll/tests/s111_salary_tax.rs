//! Round s111: the tax calculation basis of an earning, and the limit on the deduction for the
//! employer's NPS contribution by who the employer is.
//!
//! Provenance: `derived` by hand from the slabs of Income-tax Act 2025 s.202(1), the regular
//! slabs, s.124(1) and s.392(1) and (5) (sources in `income_tax.rs` and `nps.rs`), and from the
//! help's "Deduct TDS Across Periods: By default, it is set to No because tax is deducted in the
//! same month as when the bonus is paid"
//! (<https://help.tallysolutions.com/payroll-computation-based-earning-pay-head-tally/>, read
//! 2026-12-25).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Outcome, Paise};
use ledgerly_payroll::income_tax::{NpsInput, TaxInput, monthly_tds};
use ledgerly_payroll::masters::{
    Calculation, IncomeType, PayHeadType, SalaryDetails, SalaryLine, SalaryOwner, StatutoryType,
    TaxBasis, TaxComponent, TaxRegime,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, Process, compute_pay};
use time::macros::date;

/// November's income tax on a basic pay of 4,00,000 a month and a bonus of 3,00,000 of the income
/// type and basis given, nothing posted before; December to March are left. `deducted` is the
/// tax already deducted this year.
fn november(income: IncomeType, counted: TaxBasis, deducted: i64) -> Paise {
    let basic = head(BASIC, PayHeadType::Earnings, Calculation::FlatRate);
    let mut bonus = head(BONUS, PayHeadType::Earnings, Calculation::FlatRate);
    bonus.income = income;
    bonus.tax_basis = counted;
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    let e = employee(1, "Asha", date!(2026 - 11 - 01));
    let line = |pay_head, rate| SalaryLine { pay_head, rate };
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: date!(2026 - 11 - 01),
        lines: vec![
            line(BASIC, Some(rs(4_00_000))),
            line(BONUS, Some(rs(3_00_000))),
            line(TDS, None),
        ],
    };
    let ctx = StatutoryContext {
        pf_rate: Some(pct(12, 0)),
        tax_to_date: TaxToDate {
            tax_deducted: rs(deducted),
            ..TaxToDate::default()
        },
        esi_covered_earlier: None,
    };
    let out = compute_pay(&PayInput {
        employee: &e,
        heads: &[basic, bonus, tds]
            .into_iter()
            .map(|h| (h.ledger, h))
            .collect(),
        attendance_types: &BTreeMap::new(),
        details: &details,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        attendance: &BTreeMap::new(),
        user_values: &BTreeMap::new(),
        statutory: &ctx,
        process: Process::Salary,
    })
    .unwrap();
    match out {
        Outcome::Value(w) => w.lines.iter().find(|l| l.pay_head == TDS).unwrap().amount,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

// Without the bonus: 4,00,000 x 5 = 20,00,000 less 75,000 = 19,25,000; tax 20,000 + 40,000 +
// 60,000 + 20% of 3,25,000 = 1,85,000; cess 7,400: 1,92,400.
// With it once: 22,25,000; tax 1,20,000 + 80,000 + 25% of 2,25,000 = 2,56,250; cess 10,250:
// 2,66,500, which is 74,100 more.
// With it in all five months: 35,00,000 less 75,000 = 34,25,000; tax 3,00,000 + 30% of
// 10,25,000 = 6,07,500; cess 24,300: 6,31,800.

#[test]
fn the_tax_on_a_bonus_is_deducted_in_the_month_it_is_paid() {
    // 1,92,400 / 5 = 38,480, and the bonus's 74,100.
    assert_eq!(
        november(IncomeType::Fixed, TaxBasis::ActualInMonth, 0),
        rs(1_12_580)
    );
}

#[test]
fn deducted_across_periods_the_tax_is_spread_over_the_months_left() {
    // 2,66,500 / 5.
    assert_eq!(
        november(IncomeType::Fixed, TaxBasis::ActualAcrossPeriods, 0),
        rs(53_300)
    );
}

#[test]
fn the_basis_is_the_income_types_until_chosen() {
    // Fixed is projected: 6,31,800 / 5 = 1,26,360. Variable is taken as paid: 53,300.
    let by_type = TaxBasis::ByIncomeType;
    assert_eq!(november(IncomeType::Fixed, by_type, 0), rs(1_26_360));
    assert_eq!(november(IncomeType::Variable, by_type, 0), rs(53_300));
    // On Projected Value projects a variable earning too.
    assert_eq!(
        november(IncomeType::Variable, TaxBasis::Projected, 0),
        rs(1_26_360)
    );
}

#[test]
fn an_earlier_excess_is_set_against_the_bonuss_tax() {
    // 2,00,000 deducted: the rest of the year needs 1,92,400 - 2,00,000 = -7,600, so 74,100 -
    // 7,600 = 66,500 is what the whole year still owes (2,66,500 - 2,00,000).
    assert_eq!(
        november(IncomeType::Fixed, TaxBasis::ActualInMonth, 2_00_000),
        rs(66_500)
    );
}

/// The year's tax in the regular regime on a salary of 20,00,000 with an employer's NPS
/// contribution of 1,68,000 on a basic pay of 12,00,000; `None` when refused.
fn regular_with_nps(government: Option<bool>) -> Option<Paise> {
    let out = monthly_tds(&TaxInput {
        regime: TaxRegime::Regular,
        resident: true,
        pan_furnished: true,
        date_of_birth: Some(date!(1990 - 06 - 15)),
        month: date!(2027 - 03 - 01),
        salary_to_date: rs(20_00_000),
        salary_this_month: Paise::ZERO,
        projected: Paise::ZERO,
        leaving: None,
        previous_salary: Paise::ZERO,
        professional_tax: Paise::ZERO,
        tax_to_date: Paise::ZERO,
        previous_tax: Paise::ZERO,
        nps: NpsInput {
            contribution_to_date: rs(1_68_000),
            salary_to_date: rs(12_00_000),
            government,
            ..NpsInput::default()
        },
    })
    .unwrap();
    match out {
        Outcome::Value(w) => Some(w.annual),
        Outcome::Unsupported(_) => None,
    }
}

#[test]
fn the_nps_limit_in_the_regular_regime_is_the_employers() {
    // A Government: 14% = 1,68,000. 21,68,000 less 50,000 less 1,68,000 = 19,50,000; tax 1,12,500
    // + 30% of 9,50,000 = 3,97,500; cess 15,900.
    assert_eq!(regular_with_nps(Some(true)), Some(rs(4_13_400)));
    // Any other: 10% = 1,20,000. 19,98,000; tax 1,12,500 + 2,99,400 = 4,11,900; cess 16,476;
    // 4,28,376, to the nearest ten 4,28,380.
    assert_eq!(regular_with_nps(Some(false)), Some(rs(4_28_380)));
    assert_eq!(regular_with_nps(None), None);
}

/// The tax of November on a basic pay of 4,00,000, a conveyance allowance of 10,000 and a travel
/// reimbursement of 5,000, the last two of the income tax component given.
fn with_travel(regime: TaxRegime, component: TaxComponent) -> Outcome<Paise> {
    let basic = head(BASIC, PayHeadType::Earnings, Calculation::FlatRate);
    let mut allowance = head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate);
    allowance.tax_component = component;
    let mut travel = head(BONUS, PayHeadType::Reimbursements, Calculation::FlatRate);
    travel.tax_component = component;
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    let mut e = employee(1, "Asha", date!(2026 - 11 - 01));
    e.tax_regime = regime;
    e.date_of_birth = Some(date!(1990 - 06 - 15));
    let line = |pay_head, rate| SalaryLine { pay_head, rate };
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: date!(2026 - 11 - 01),
        lines: vec![
            line(BASIC, Some(rs(4_00_000))),
            line(CONVEYANCE, Some(rs(10_000))),
            line(BONUS, Some(rs(5_000))),
            line(TDS, None),
        ],
    };
    compute_pay(&PayInput {
        employee: &e,
        heads: &[basic, allowance, travel, tds]
            .into_iter()
            .map(|h| (h.ledger, h))
            .collect(),
        attendance_types: &BTreeMap::new(),
        details: &details,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        attendance: &BTreeMap::new(),
        user_values: &BTreeMap::new(),
        statutory: &StatutoryContext {
            pf_rate: Some(pct(12, 0)),
            tax_to_date: TaxToDate::default(),
            esi_covered_earlier: None,
        },
        process: Process::Salary,
    })
    .unwrap()
    .map(|w| {
        let tax = w.lines.iter().find(|l| l.pay_head == TDS);
        tax.map(|l| l.amount).unwrap()
    })
}

#[test]
fn what_is_spent_on_duty_is_not_taxed_in_either_regime() {
    // The tax is that of the basic pay alone: 1,92,400 / 5 = 38,480 (above). In the regular
    // regime 20,00,000 less 50,000 = 19,50,000; 1,12,500 + 2,85,000 = 3,97,500; cess 15,900;
    // 4,13,400 / 5 = 82,680.
    assert_eq!(
        with_travel(TaxRegime::Section202, TaxComponent::OnDuty),
        Outcome::Value(rs(38_480))
    );
    assert_eq!(
        with_travel(TaxRegime::Regular, TaxComponent::OnDuty),
        Outcome::Value(rs(82_680))
    );
    // A reimbursement whose component was never chosen is still refused.
    assert!(matches!(
        with_travel(TaxRegime::Section202, TaxComponent::FullyTaxable),
        Outcome::Unsupported(_)
    ));
}
