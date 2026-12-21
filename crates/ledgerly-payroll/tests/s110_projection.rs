//! Round s110: the pay the months left in the tax year are estimated at, for the month's income
//! tax (payroll tester's items 2, 3 and 9).
//!
//! Provenance: `derived` by hand from the slabs of Income-tax Act 2025 s.202(1) and the First
//! Schedule to the Finance Act 2026 (sources in `income_tax.rs`), professional tax from `pt.rs`.
//! Not run while written: the owner runs the suite at the end of the round.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_payroll::income_tax::months_left_until;
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    PayHead, PayHeadType, PerDayBasis, Rounding, RoundingMethod, SalaryDetails, SalaryLine,
    SalaryOwner, StatutoryType, TaxRegime,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use rust_decimal::Decimal;
use time::macros::date;

const PRESENT: AttendanceTypeId = AttendanceTypeId(1);
const PIECES: AttendanceTypeId = AttendanceTypeId(3);
const NOV: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));
const DEC: (Date, Date) = (date!(2026 - 12 - 01), date!(2026 - 12 - 31));

fn tds() -> PayHead {
    let mut h = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    h.statutory = Some(StatutoryType::IncomeTax);
    h.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    h
}

fn earning(calculation: Calculation) -> PayHead {
    head(BASIC, PayHeadType::Earnings, calculation)
}

fn on_attendance() -> PayHead {
    earning(Calculation::OnAttendance {
        attendance: PRESENT,
        period: CalcPeriod::Months,
        per_day: PerDayBasis::CalendarPeriod,
    })
}

/// The month's pay of `e` on `list`, with `entered` days or pieces.
fn pay(
    e: &Employee,
    list: &[(PayHead, Option<Paise>)],
    (from, to): (Date, Date),
    entered: &[(AttendanceTypeId, i64)],
) -> PayWorking {
    let types: BTreeMap<_, _> = [
        (PRESENT, "Present", AttendanceKind::AttendanceWithPay, ""),
        (PIECES, "Pieces", AttendanceKind::Production, "Pcs"),
    ]
    .into_iter()
    .map(|(id, name, kind, unit)| {
        (
            id,
            AttendanceType {
                id,
                name: name.to_owned(),
                under: None,
                kind,
                unit: unit.to_owned(),
            },
        )
    })
    .collect();
    let heads = list.iter().map(|(h, _)| (h.ledger, h.clone())).collect();
    let details = SalaryDetails {
        owner: SalaryOwner::Employee(e.id),
        from: date!(2026 - 04 - 01),
        lines: list
            .iter()
            .map(|(h, rate)| SalaryLine {
                pay_head: h.ledger,
                rate: *rate,
            })
            .collect(),
    };
    let ctx = StatutoryContext {
        pf_rate: Some(pct(12, 0)),
        tax_to_date: TaxToDate::default(),
        esi_covered_earlier: None,
    };
    let out = compute_pay(&PayInput {
        employee: e,
        heads: &heads,
        attendance_types: &types,
        details: &details,
        from,
        to,
        attendance: &entered
            .iter()
            .map(|(id, n)| (*id, Decimal::from(*n)))
            .collect(),
        user_values: &BTreeMap::new(),
        statutory: &ctx,
        process: Process::Salary,
    })
    .unwrap();
    match out {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn working(w: &PayWorking) -> &str {
    &w.lines.iter().find(|l| l.pay_head == TDS).unwrap().working
}

#[test]
fn the_months_left_stop_at_the_month_of_leaving() {
    let nov = NOV.0;
    // December to March; December; none; past the year's end; already left.
    assert_eq!(months_left_until(nov, None), 4);
    assert_eq!(months_left_until(nov, Some(date!(2026 - 12 - 31))), 1);
    assert_eq!(months_left_until(nov, Some(date!(2026 - 11 - 20))), 0);
    assert_eq!(months_left_until(nov, Some(date!(2027 - 06 - 30))), 4);
    assert_eq!(months_left_until(nov, Some(date!(2026 - 10 - 31))), 0);
}

#[test]
fn no_pay_is_estimated_after_the_employee_leaves() {
    let list = [
        (earning(Calculation::FlatRate), Some(rs(3_00_000))),
        (tds(), None),
    ];
    // Joined 1 November, leaving 31 December: 3,00,000 × 2 = 6,00,000, less 75,000 = 5,25,000;
    // tax 5% of 1,25,000 = 6,250, rebated in full (total income up to 12,00,000): nil.
    let mut e = employee(1, "Ravi Patil", NOV.0);
    e.resigned = Some(DEC.1);
    assert_eq!(pay(&e, &list, NOV, &[]).amount_of(TDS), Some(Paise::ZERO));
    // With no leaving date, five months: 15,00,000 less 75,000 = 14,25,000; tax 60,000 + 15% of
    // 2,25,000 = 93,750; cess 3,750; 97,500 ÷ 5 = 19,500.
    e.resigned = None;
    assert_eq!(pay(&e, &list, NOV, &[]).amount_of(TDS), Some(rs(19_500)));
}

#[test]
fn the_month_of_leaving_is_estimated_for_the_days_up_to_it() {
    // 12,40,000 a month on attendance, joined 1 November, leaving 15 December: December 15 ÷ 31
    // = 6,00,000. 18,40,000 less 75,000 = 17,65,000; tax 1,20,000 + 20% of 1,65,000 = 1,53,000;
    // cess 6,120; 1,59,120 ÷ 2 = 79,560.
    let mut e = employee(1, "Ravi Patil", NOV.0);
    e.resigned = Some(date!(2026 - 12 - 15));
    let list = [(on_attendance(), Some(rs(12_40_000))), (tds(), None)];
    let w = pay(&e, &list, NOV, &[(PRESENT, 30)]);
    assert_eq!(w.amount_of(TDS), Some(rs(79_560)));
}

#[test]
fn a_part_month_is_followed_by_full_months() {
    // Joined 16 December at 4,00,000 a month on attendance, present 16 days: 4,00,000 × 16 ÷ 31
    // = 2,06,451.61, to the rupee 2,06,452. January to March 12,00,000. 14,06,452 less 75,000 =
    // 13,31,452, to the ten 13,31,450; tax 60,000 + 15% of 1,31,450 = 79,717.50; cess 3,188.70;
    // 82,906.20, to the ten 82,910; ÷ 4 = 20,727.50, upward 20,728. (Three more months of
    // 2,06,452 would come to 8,25,808 and no tax.)
    let e = employee(1, "Ravi Patil", date!(2026 - 12 - 16));
    let list = [(on_attendance(), Some(rs(4_00_000))), (tds(), None)];
    let w = pay(&e, &list, DEC, &[(PRESENT, 16)]);
    assert_eq!(w.amount_of(BASIC), Some(rs(2_06_452)));
    assert_eq!(w.amount_of(TDS), Some(rs(20_728)));
    assert!(!working(&w).contains("this month's amount"));
}

#[test]
fn a_value_worked_on_a_part_month_is_worked_again_on_the_full_month() {
    // As above at 2,00,000 with HRA at 100% of Basic. December 16 ÷ 31 of 2,00,000 =
    // 1,03,225.81, to the rupee 1,03,226, twice 2,06,452; each month left 4,00,000: the same
    // 14,06,452 and 20,728.
    let e = employee(1, "Ravi Patil", date!(2026 - 12 - 16));
    let hra = head(
        HRA,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: basic_only(),
            revisions: percent_slab(date!(2026 - 04 - 01), pct(100, 0)),
        },
    );
    let list = [
        (on_attendance(), Some(rs(2_00_000))),
        (hra, None),
        (tds(), None),
    ];
    let w = pay(&e, &list, DEC, &[(PRESENT, 16)]);
    assert_eq!(w.amount_of(TDS), Some(rs(20_728)));
}

#[test]
fn pay_by_production_is_taken_at_this_months_amount_and_the_working_says_so() {
    // 250 a piece × 1,200 = 3,00,000 in November; five months as above: 19,500.
    let e = employee(1, "Ravi Patil", NOV.0);
    let piece = earning(Calculation::OnProduction { production: PIECES });
    let list = [(piece, Some(rs(250))), (tds(), None)];
    let w = pay(&e, &list, NOV, &[(PIECES, 1_200)]);
    assert_eq!(w.amount_of(TDS), Some(rs(19_500)));
    assert!(
        working(&w).contains("taken at this month's amount"),
        "{}",
        working(&w)
    );
}

#[test]
fn the_regular_regime_deducts_the_whole_years_professional_tax() {
    // Maharashtra, a man, 1,50,000 a month from April: 200 × 11 + 300 for February = 2,500.
    // 18,00,000 less 50,000 less 2,500 = 17,47,500; tax 1,12,500 + 30% of 7,47,500 = 3,36,750;
    // cess 13,470; 3,50,220 ÷ 12 = 29,185. (With April's 200 alone: 17,49,800, tax and cess
    // 3,50,937.60, to the ten 3,50,940, 29,245 a month.)
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    e.date_of_birth = Some(date!(1990 - 06 - 15));
    e.tax_regime = TaxRegime::Regular;
    let pt = statutory(
        PT,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::ProfessionalTax,
        ComputeOn::CurrentEarningsTotal,
    );
    let list = [
        (earning(Calculation::FlatRate), Some(rs(1_50_000))),
        (pt, None),
        (tds(), None),
    ];
    let april = (date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let w = pay(&e, &list, april, &[]);
    assert_eq!(w.amount_of(PT), Some(rs(200)));
    assert_eq!(w.amount_of(TDS), Some(rs(29_185)));
}
