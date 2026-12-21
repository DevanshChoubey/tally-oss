//! Round s110: the pay the months left in the tax year are estimated at, for the month's income
//! tax (payroll tester's item 2).
//!
//! Provenance: `derived` by hand from the slabs of Income-tax Act 2025 s.202(1) and the First
//! Schedule to the Finance Act 2026 (sources in `income_tax.rs`).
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
    AttendanceKind, AttendanceType, AttendanceTypeId, Calculation, Employee, PayHead, PayHeadType,
    Rounding, RoundingMethod, SalaryDetails, SalaryLine, SalaryOwner, StatutoryType,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use rust_decimal::Decimal;
use time::macros::date;

const PRESENT: AttendanceTypeId = AttendanceTypeId(1);
const PIECES: AttendanceTypeId = AttendanceTypeId(3);
const NOV: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));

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
    e.resigned = Some(date!(2026 - 12 - 31));
    assert_eq!(pay(&e, &list, NOV, &[]).amount_of(TDS), Some(Paise::ZERO));
    // With no leaving date, five months: 15,00,000 less 75,000 = 14,25,000; tax 60,000 + 15% of
    // 2,25,000 = 93,750; cess 3,750; 97,500 ÷ 5 = 19,500.
    e.resigned = None;
    assert_eq!(pay(&e, &list, NOV, &[]).amount_of(TDS), Some(rs(19_500)));
}
