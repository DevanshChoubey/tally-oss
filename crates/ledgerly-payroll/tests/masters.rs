//! Payroll masters: the pay head, employee and attendance type checks, the salary details in
//! force on a date, and pay head rounding.
//!
//! Provenance: `derived` from the product's payroll help pages (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30): statutory pay types belong to "Employees'
//! Statutory Deductions", "Employer's Statutory Contributions" or "Employer's Other Charges";
//! employer contributions do not affect net salary; slabs run from "Amount Greater Than" to
//! "Amount Up To"; employee salary details override the group's; production types carry a unit.
//! Rounding: "Normal Rounding" to the nearest multiple of the limit, "Upward" to the next,
//! "Downward" to the one below.
//!
//! Seen failing (round s26): all 15 failed on their assertions against stubs that accepted every
//! master, returned the first salary details and truncated to the paisa.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Outcome, Paise};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, Calculation, ComputeOn, EmployeeGroup,
    EmployeeGroupId, EmployeeId, PanEntry, PayHeadType, Rounding, RoundingMethod, SalaryDetails,
    SalaryLine, SalaryOwner, Slab, SlabRevision, SlabValue, StatutoryType,
};
use ledgerly_payroll::{
    check_attendance_type, check_employee, check_pay_head, round, salary_details_for,
};
use rust_decimal::Decimal;
use time::macros::date;

fn refused<T: std::fmt::Debug>(o: &Outcome<T>) -> bool {
    o.is_unsupported()
}

#[test]
fn a_statutory_pay_type_under_ordinary_deductions_is_refused() {
    // provenance: derived — "PF Account (A/c No. 1)" is offered only under Employees' Statutory
    // Deductions and Employer's Statutory Contributions.
    let h = statutory(
        PF_EE,
        PayHeadType::Deductions,
        StatutoryType::PfAccount,
        basic_only(),
    );
    assert!(refused(&check_pay_head(&h)));
    let ok = statutory(
        PF_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::PfAccount,
        basic_only(),
    );
    assert_eq!(check_pay_head(&ok), Outcome::Value(()));
}

#[test]
fn a_pf_head_with_typed_slabs_is_refused() {
    // provenance: derived — PF rates and the wage ceiling come from the Code on Social Security
    // 2020 and the EPF scheme (rule pack); a typed slab could disagree with the law.
    let mut h = statutory(
        PF_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::PfAccount,
        basic_only(),
    );
    h.calculation = Calculation::Computed {
        compute: basic_only(),
        revisions: percent_slab(date!(2026 - 04 - 01), pct(12, 0)),
    };
    assert!(refused(&check_pay_head(&h)));
}

#[test]
fn nps_needs_its_own_slabs() {
    // provenance: derived — no Act fixes an NPS contribution rate, so NPS heads are computed on
    // the pay head's own slabs; a rule-pack calculation is refused.
    let h = statutory(
        NPS_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::NpsTier1,
        basic_only(),
    );
    assert!(refused(&check_pay_head(&h)));
    let mut ok = h.clone();
    ok.calculation = Calculation::Computed {
        compute: basic_only(),
        revisions: percent_slab(date!(2026 - 04 - 01), pct(10, 0)),
    };
    assert_eq!(check_pay_head(&ok), Outcome::Value(()));
}

#[test]
fn income_tax_uses_the_income_tax_slab() {
    // provenance: derived — the help's Income Tax pay head is "As Per Income Tax Slab".
    let mut h = statutory(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::IncomeTax,
        basic_only(),
    );
    assert!(refused(&check_pay_head(&h)));
    h.calculation = Calculation::IncomeTaxSlab;
    assert_eq!(check_pay_head(&h), Outcome::Value(()));
    let mut other = head(CANTEEN, PayHeadType::Deductions, Calculation::IncomeTaxSlab);
    other.statutory = None;
    assert!(refused(&check_pay_head(&other)));
}

#[test]
fn an_employer_contribution_cannot_affect_net_salary() {
    // provenance: derived — the help sets "Affect net salary" to No for employer contributions.
    let mut h = statutory(
        EPS_ER,
        PayHeadType::EmployerStatutoryContributions,
        StatutoryType::EpsAccount,
        ComputeOn::PfGross,
    );
    assert_eq!(check_pay_head(&h), Outcome::Value(()));
    h.affects_net = true;
    assert!(refused(&check_pay_head(&h)));
}

#[test]
fn a_slab_must_end_above_where_it_starts() {
    // provenance: derived — "Amount Up To" is above "Amount Greater Than".
    let h = head(
        CANTEEN,
        PayHeadType::Deductions,
        Calculation::Computed {
            compute: ComputeOn::CurrentEarningsTotal,
            revisions: vec![SlabRevision {
                from: date!(2026 - 04 - 01),
                slabs: vec![Slab {
                    greater_than: rs(10_000),
                    up_to: Some(rs(10_000)),
                    value: SlabValue::Amount(rs(100)),
                }],
            }],
        },
    );
    assert!(refused(&check_pay_head(&h)));
}

#[test]
fn slabs_that_overlap_are_refused() {
    // provenance: derived — two slabs covering the same base would give two values.
    let h = head(
        CANTEEN,
        PayHeadType::Deductions,
        Calculation::Computed {
            compute: ComputeOn::CurrentEarningsTotal,
            revisions: vec![SlabRevision {
                from: date!(2026 - 04 - 01),
                slabs: vec![
                    Slab {
                        greater_than: Paise::ZERO,
                        up_to: Some(rs(20_000)),
                        value: SlabValue::Amount(rs(100)),
                    },
                    Slab {
                        greater_than: rs(15_000),
                        up_to: None,
                        value: SlabValue::Amount(rs(200)),
                    },
                ],
            }],
        },
    );
    assert!(refused(&check_pay_head(&h)));
}

#[test]
fn an_on_attendance_head_must_be_an_earning_or_deduction_with_a_rounding_limit() {
    // provenance: derived — a rounding limit of zero has no multiple to round to.
    let mut h = head(
        BASIC,
        PayHeadType::Earnings,
        Calculation::OnAttendance {
            attendance: AttendanceTypeId(1),
            period: ledgerly_payroll::masters::CalcPeriod::Months,
            per_day: ledgerly_payroll::masters::PerDayBasis::CalendarPeriod,
        },
    );
    assert_eq!(check_pay_head(&h), Outcome::Value(()));
    h.rounding = Rounding {
        method: RoundingMethod::Normal,
        limit: Paise::ZERO,
    };
    assert!(refused(&check_pay_head(&h)));
}

#[test]
fn an_employee_who_leaves_before_joining_is_refused() {
    // provenance: derived — the date of resignation cannot precede the date of joining.
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    assert_eq!(check_employee(&e), Outcome::Value(()));
    e.resigned = Some(date!(2026 - 03 - 31));
    assert!(refused(&check_employee(&e)));
}

#[test]
fn an_employee_pan_must_look_like_a_pan() {
    // provenance: derived — a PAN is five letters, four digits and a letter; the markers
    // PANAPPLIED, PANINVALID and PANNOTAVBL are accepted in its place.
    let mut e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    e.pan = PanEntry::Pan("ABC1234".to_owned());
    assert!(refused(&check_employee(&e)));
    e.pan = PanEntry::Applied;
    assert_eq!(check_employee(&e), Outcome::Value(()));
    assert_eq!(e.pan.shown(), "PANAPPLIED");
}

#[test]
fn an_employee_needs_a_name() {
    // provenance: derived — the name is the master's identity.
    let e = employee(1, "  ", date!(2026 - 04 - 01));
    assert!(refused(&check_employee(&e)));
}

#[test]
fn a_production_type_needs_a_unit_and_attendance_has_none() {
    // provenance: derived — the help asks for a unit only for "Production".
    let mut t = AttendanceType {
        id: AttendanceTypeId(3),
        name: "Pieces".to_owned(),
        under: None,
        kind: AttendanceKind::Production,
        unit: String::new(),
    };
    assert!(refused(&check_attendance_type(&t)));
    t.unit = "Pcs".to_owned();
    assert_eq!(check_attendance_type(&t), Outcome::Value(()));
    t.kind = AttendanceKind::AttendanceWithPay;
    assert!(refused(&check_attendance_type(&t)));
}

fn details(owner: SalaryOwner, from: time::Date, basic: i64) -> SalaryDetails {
    SalaryDetails {
        owner,
        from,
        lines: vec![SalaryLine {
            pay_head: BASIC,
            rate: Some(rs(basic)),
        }],
    }
}

#[test]
fn the_salary_details_in_force_are_the_latest_on_or_before_the_date() {
    // provenance: derived — "Effective From": the revision of 1-10-2026 replaces the one of
    // 1-4-2026 from that date; before 1-4-2026 none applies.
    let e = employee(1, "Ravi Patil", date!(2026 - 04 - 01));
    let all = vec![
        details(
            SalaryOwner::Employee(EmployeeId(1)),
            date!(2026 - 10 - 01),
            22_000,
        ),
        details(
            SalaryOwner::Employee(EmployeeId(1)),
            date!(2026 - 04 - 01),
            20_000,
        ),
        details(
            SalaryOwner::Employee(EmployeeId(2)),
            date!(2026 - 04 - 01),
            99_000,
        ),
    ];
    let groups = BTreeMap::new();
    let on = |d| salary_details_for(&e, &groups, &all, d).map(|s| s.lines[0].rate);
    assert_eq!(on(date!(2026 - 09 - 30)), Some(Some(rs(20_000))));
    assert_eq!(on(date!(2026 - 10 - 01)), Some(Some(rs(22_000))));
    assert_eq!(on(date!(2026 - 03 - 31)), None);
}

#[test]
fn an_employee_without_salary_details_takes_the_group_then_the_parent_group() {
    // provenance: derived — salary details defined for a group apply to its employees that have
    // none of their own; the group's parent applies when the group has none.
    let mut groups = BTreeMap::new();
    groups.insert(
        EmployeeGroupId(1),
        EmployeeGroup {
            id: EmployeeGroupId(1),
            name: "Factory".to_owned(),
            under: None,
        },
    );
    groups.insert(
        EmployeeGroupId(2),
        EmployeeGroup {
            id: EmployeeGroupId(2),
            name: "Assembly".to_owned(),
            under: Some(EmployeeGroupId(1)),
        },
    );
    let e = in_group(employee(1, "Ravi Patil", date!(2026 - 04 - 01)), 2);
    let parent_only = vec![details(
        SalaryOwner::Group(EmployeeGroupId(1)),
        date!(2026 - 04 - 01),
        18_000,
    )];
    let got = salary_details_for(&e, &groups, &parent_only, date!(2026 - 10 - 31));
    assert_eq!(
        got.map(|s| s.owner),
        Some(SalaryOwner::Group(EmployeeGroupId(1)))
    );
    let mut both = parent_only.clone();
    both.push(details(
        SalaryOwner::Group(EmployeeGroupId(2)),
        date!(2026 - 04 - 01),
        19_000,
    ));
    let got = salary_details_for(&e, &groups, &both, date!(2026 - 10 - 31));
    assert_eq!(
        got.map(|s| s.owner),
        Some(SalaryOwner::Group(EmployeeGroupId(2)))
    );
    both.push(details(
        SalaryOwner::Employee(EmployeeId(1)),
        date!(2026 - 04 - 01),
        21_000,
    ));
    let got = salary_details_for(&e, &groups, &both, date!(2026 - 10 - 31));
    assert_eq!(
        got.map(|s| s.owner),
        Some(SalaryOwner::Employee(EmployeeId(1)))
    );
}

#[test]
fn rounding_follows_the_method_and_limit() {
    // provenance: derived — Normal, limit 1: 1,443.50 -> 1,444 and 1,443.49 -> 1,443. Upward,
    // limit 10: 61,501 -> 61,510. Downward, limit 5: 1,449.99 -> 1,445. Not applicable: to the
    // paisa, 12.345 -> 12.35 (half up).
    let r = |m, l| Rounding {
        method: m,
        limit: rs(l),
    };
    let d = |s: &str| s.parse::<Decimal>().unwrap();
    assert_eq!(
        round(d("1443.50"), r(RoundingMethod::Normal, 1)),
        Ok(rs(1444))
    );
    assert_eq!(
        round(d("1443.49"), r(RoundingMethod::Normal, 1)),
        Ok(rs(1443))
    );
    assert_eq!(
        round(d("61501"), r(RoundingMethod::Upward, 10)),
        Ok(rs(61_510))
    );
    assert_eq!(
        round(d("61500"), r(RoundingMethod::Upward, 10)),
        Ok(rs(61_500))
    );
    assert_eq!(
        round(d("1449.99"), r(RoundingMethod::Downward, 5)),
        Ok(rs(1445))
    );
    assert_eq!(
        round(d("12.345"), r(RoundingMethod::NotApplicable, 1)),
        Ok(Paise::new(1235))
    );
}
