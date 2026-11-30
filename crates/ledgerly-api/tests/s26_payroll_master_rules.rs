//! S26 cp1: units of work, the next master ids, and deleting a payroll master the books use.
//!
//! provenance: derived from the product's payroll help pages, read 2026-11-30:
//! * <https://help.tallysolutions.com/create-payroll-units-tally/>: a simple unit has a symbol,
//!   a formal name and decimal places; a compound unit is a first unit, a conversion (the
//!   example: 60) and a second unit, both picked from the units list; units are created before
//!   the attendance/production types that use them.
//! * <https://help.tallysolutions.com/create-attendance-or-production-types-payroll/>: a
//!   production type's unit is picked from the units.
//! * <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>: employees
//!   and salary details sit under a group.
//!
//! The pages do not describe deleting; the rule that a master the books still use is not
//! deleted is the masters screen's (spec: "no deleting a master the books still use"), and the
//! refusal names what uses it so the user can act.
//!
//! Test first: run against the stubbed API (`put_payroll_unit` storing without checks, every
//! `next_*` id answering 0, `remove_payroll_master` refusing every key with "stub"): 12 of 13
//! failed on assertions (`$TMPDIR/cp1-fail-1.log`): the refusals were not made (`reason`'s
//! "expected a refusal"), the next ids were 0, the in-use reasons read "stub", and the unused
//! masters were refused. `a_simple_and_a_compound_unit_are_saved_and_read_back` passed on the
//! stub: it checks storage only, which the stub already did.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CompoundUnit, EmployeeGroup, EmployeeGroupId,
    EmployeeId, PayrollUnitId, SalaryOwner,
};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Decimal, Outcome, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// The reason of a refusal; the test fails on an assertion when the call was accepted.
fn reason<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    let out = out.unwrap();
    assert!(out.is_unsupported(), "expected a refusal, got {out:?}");
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(_) => String::new(),
    }
}

const HRS: PayrollUnitId = PayrollUnitId(2);
const MINS: PayrollUnitId = PayrollUnitId(3);

fn compound(
    id: PayrollUnitId,
    first: PayrollUnitId,
    conversion: i64,
    second: PayrollUnitId,
) -> ledgerly_api::payroll::rules::masters::PayrollUnit {
    ledgerly_api::payroll::rules::masters::PayrollUnit {
        id,
        symbol: String::new(),
        formal_name: String::new(),
        decimal_places: 0,
        compound: Some(CompoundUnit {
            first,
            conversion: Decimal::from(conversion),
            second,
        }),
    }
}

fn hours_and_minutes(api: &mut Api) {
    ok(api
        .put_payroll_unit(&simple_unit(HRS, "Hrs", "Hours"))
        .unwrap());
    ok(api
        .put_payroll_unit(&simple_unit(MINS, "Mins", "Minutes"))
        .unwrap());
}

#[test]
fn a_simple_and_a_compound_unit_are_saved_and_read_back() {
    // provenance: derived — the help's example compound unit: Hrs, conversion 60, Mins.
    let (_dir, mut api) = payroll_file();
    hours_and_minutes(&mut api);
    ok(api
        .put_payroll_unit(&compound(PayrollUnitId(4), HRS, 60, MINS))
        .unwrap());
    let m = api.payroll_masters().unwrap();
    assert_eq!(m.units.len(), 4);
    assert_eq!(m.units[&PCS].symbol, "Pcs");
    assert_eq!(m.units[&PCS].formal_name, "Pieces");
    let c = m.units[&PayrollUnitId(4)].compound.as_ref().unwrap();
    assert_eq!(
        (c.first, c.conversion, c.second),
        (HRS, Decimal::from(60), MINS)
    );
}

#[test]
fn unit_symbols_are_needed_and_unique() {
    // provenance: derived — a simple unit is named by its symbol; two units with one symbol
    // could not be told apart in a production type.
    let (_dir, mut api) = payroll_file();
    let r = reason(api.put_payroll_unit(&simple_unit(HRS, "  ", "Hours")));
    assert_eq!(r, "enter a symbol");
    let r = reason(api.put_payroll_unit(&simple_unit(HRS, "pcs", "Pieces again")));
    assert_eq!(r, "a unit with the symbol pcs exists");
}

#[test]
fn a_compound_unit_names_two_different_recorded_simple_units_and_a_positive_conversion() {
    // provenance: derived — the help picks First Unit and Second Unit from the units list; a
    // conversion of zero or less would make one first unit no second units.
    let (_dir, mut api) = payroll_file();
    hours_and_minutes(&mut api);
    let id = PayrollUnitId(4);
    assert_eq!(
        reason(api.put_payroll_unit(&compound(id, HRS, 60, HRS))),
        "the first and second units must be different units"
    );
    assert_eq!(
        reason(api.put_payroll_unit(&compound(id, HRS, 60, PayrollUnitId(9)))),
        "there is no unit with id 9"
    );
    assert_eq!(
        reason(api.put_payroll_unit(&compound(id, HRS, 0, MINS))),
        "the conversion must be more than zero"
    );
    assert_eq!(
        reason(api.put_payroll_unit(&compound(id, HRS, -60, MINS))),
        "the conversion must be more than zero"
    );
    ok(api.put_payroll_unit(&compound(id, HRS, 60, MINS)).unwrap());
    // A compound unit made of a compound unit is refused: both parts are simple units.
    assert_eq!(
        reason(api.put_payroll_unit(&compound(PayrollUnitId(5), id, 2, MINS))),
        "unit 4 is a compound unit; pick simple units"
    );
    // A compound unit has no symbol, formal name or decimal places of its own.
    let mut named = compound(PayrollUnitId(5), HRS, 60, MINS);
    named.symbol = "H".to_owned();
    assert_eq!(
        reason(api.put_payroll_unit(&named)),
        "a compound unit is named by its two units; leave the symbol, formal name and decimal places empty"
    );
}

#[test]
fn a_used_units_symbol_cannot_change() {
    // provenance: derived — the Pieces production type names its unit by the symbol Pcs.
    let (_dir, mut api) = payroll_file();
    assert_eq!(
        reason(api.put_payroll_unit(&simple_unit(PCS, "Nos", "Numbers"))),
        "the symbol Pcs is used by the attendance/production types Pieces"
    );
    // The formal name may change.
    ok(api
        .put_payroll_unit(&simple_unit(PCS, "Pcs", "Pieces made"))
        .unwrap());
}

#[test]
fn a_production_types_unit_must_be_a_recorded_unit() {
    // provenance: derived — the help picks the production type's unit from the units.
    let (_dir, mut api) = payroll_file();
    let ty = AttendanceType {
        id: AttendanceTypeId(9),
        name: "Assembled pumps".to_owned(),
        under: None,
        kind: AttendanceKind::Production,
        unit: "Nos".to_owned(),
    };
    assert_eq!(
        reason(api.put_attendance_type(&ty)),
        "there is no unit (work) with the symbol Nos; create it under Units (Work) first"
    );
    ok(api
        .put_attendance_type(&AttendanceType {
            unit: "Pcs".to_owned(),
            ..ty
        })
        .unwrap());
}

#[test]
fn the_next_ids_follow_the_largest_recorded() {
    // provenance: derived — the fixture records groups 1 and 2, types 1 to 3, unit 1 and no
    // employee; the next of each is one more, and 1 when there is none.
    let (_dir, mut api) = payroll_file();
    assert_eq!(value(api.next_employee_group_id()), EmployeeGroupId(3));
    assert_eq!(value(api.next_attendance_type_id()), AttendanceTypeId(4));
    assert_eq!(value(api.next_payroll_unit_id()), PayrollUnitId(2));
    assert_eq!(value(api.next_employee_id()), EmployeeId(1));
    ok(api
        .put_employee(&employee(MEERA, "Meera Shah", OFFICE))
        .unwrap());
    assert_eq!(value(api.next_employee_id()), EmployeeId(3));
}

#[test]
fn the_next_id_after_the_largest_possible_is_refused() {
    // provenance: derived — no id follows u64::MAX; the call says so instead of wrapping.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: EmployeeGroupId(u64::MAX),
            name: "Last".to_owned(),
            under: None,
        })
        .unwrap());
    assert_eq!(
        reason(api.next_employee_group_id()),
        "the company file has no free employee group id left"
    );
}

/// The fixture with Ravi Patil and Arjun Rao in Factory, Meera Shah in Office, and Factory's
/// salary details.
fn staffed() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    for (id, name, group) in [
        (RAVI, "Ravi Patil", FACTORY),
        (ARJUN, "Arjun Rao", FACTORY),
        (MEERA, "Meera Shah", OFFICE),
    ] {
        ok(api.put_employee(&employee(id, name, group)).unwrap());
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(30_000)), (HRA, Some(12_000))],
        ))
        .unwrap());
    (dir, api)
}

#[test]
fn a_group_with_employees_and_salary_details_is_not_deleted() {
    // provenance: derived — Factory holds Ravi Patil (1) and Arjun Rao (3), and Factory's own
    // salary details; the refusal lists them in id order.
    let (_dir, mut api) = staffed();
    assert_eq!(
        reason(api.remove_payroll_master("payroll.group.1")),
        "Factory is in use: employees Ravi Patil, Arjun Rao; salary details"
    );
    assert!(api.payroll_masters().unwrap().groups.contains_key(&FACTORY));
}

#[test]
fn a_group_with_a_sub_group_is_not_deleted() {
    // provenance: derived — Assembly is under Office, which has no employee and no salary.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: EmployeeGroupId(3),
            name: "Assembly".to_owned(),
            under: Some(OFFICE),
        })
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.group.2")),
        "Office is in use: sub-groups Assembly"
    );
}

#[test]
fn an_attendance_type_used_by_a_pay_head_a_sub_type_or_a_voucher_is_not_deleted() {
    // provenance: derived — Basic Pay is on attendance of Present; Half day is under Present;
    // attendance voucher 1 records Present for Ravi Patil.
    let (_dir, mut api) = staffed();
    assert_eq!(
        reason(api.remove_payroll_master("payroll.attendance_type.1")),
        "Present is in use: pay heads Basic Pay"
    );
    ok(api
        .put_attendance_type(&AttendanceType {
            id: AttendanceTypeId(4),
            name: "Half day".to_owned(),
            under: Some(ABSENT),
            kind: AttendanceKind::LeaveWithoutPay,
            unit: String::new(),
        })
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.attendance_type.2")),
        "Absent is in use: sub-types Half day"
    );
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number: 1,
            date: date!(2026 - 11 - 30),
            narration: String::new(),
            entries: vec![AttendanceEntry {
                employee: RAVI,
                attendance_type: AttendanceTypeId(4),
                value: Decimal::from(1),
            }],
        })
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.attendance_type.4")),
        "Half day is in use: attendance vouchers 1"
    );
    // Pieces is used by the Piece Rate pay head (on production).
    assert!(
        reason(api.remove_payroll_master("payroll.attendance_type.3"))
            .starts_with("Pieces is in use: pay heads ")
    );
}

#[test]
fn a_unit_used_by_a_type_or_a_compound_unit_is_not_deleted() {
    // provenance: derived — Pieces counts in Pcs; Hrs of 60 Mins is made of Hrs and Mins.
    let (_dir, mut api) = payroll_file();
    assert_eq!(
        reason(api.remove_payroll_master("payroll.unit.1")),
        "Pcs is in use: attendance/production types Pieces"
    );
    hours_and_minutes(&mut api);
    ok(api
        .put_payroll_unit(&compound(PayrollUnitId(4), HRS, 60, MINS))
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.unit.3")),
        "Mins is in use: compound units 4"
    );
}

#[test]
fn an_employee_with_salary_details_or_vouchers_is_not_deleted() {
    // provenance: derived — Meera Shah has her own salary details; Ravi Patil has attendance
    // voucher 1 and the posted salary voucher 9001.
    let (_dir, mut api) = staffed();
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Employee(MEERA),
            date!(2026 - 04 - 01),
            &[(HRA, Some(10_000))],
        ))
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.employee.2")),
        "Meera Shah is in use: salary details"
    );
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number: 1,
            date: date!(2026 - 11 - 30),
            narration: String::new(),
            entries: vec![
                AttendanceEntry {
                    employee: RAVI,
                    attendance_type: PRESENT,
                    value: Decimal::from(30),
                },
                AttendanceEntry {
                    employee: ARJUN,
                    attendance_type: PRESENT,
                    value: Decimal::from(30),
                },
            ],
        })
        .unwrap());
    assert_eq!(
        reason(api.remove_payroll_master("payroll.employee.1")),
        "Ravi Patil is in use: attendance vouchers 1"
    );
    let draft = value(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 11 - 30),
        id: VoucherId(9001),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
    let r = reason(api.remove_payroll_master("payroll.employee.3"));
    assert!(
        r.starts_with("Arjun Rao is in use: attendance vouchers 1; payroll vouchers "),
        "{r}"
    );
}

#[test]
fn an_unused_master_of_each_kind_is_deleted() {
    // provenance: derived — nothing uses Office's new sub-group, a new type, a new unit or an
    // employee with no salary details and no voucher.
    let (_dir, mut api) = payroll_file();
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: EmployeeGroupId(3),
            name: "Assembly".to_owned(),
            under: Some(OFFICE),
        })
        .unwrap());
    ok(api
        .put_attendance_type(&AttendanceType {
            id: AttendanceTypeId(4),
            name: "Half day".to_owned(),
            under: None,
            kind: AttendanceKind::LeaveWithoutPay,
            unit: String::new(),
        })
        .unwrap());
    ok(api
        .put_payroll_unit(&simple_unit(HRS, "Hrs", "Hours"))
        .unwrap());
    ok(api
        .put_employee(&employee(MEERA, "Meera Shah", OFFICE))
        .unwrap());
    for key in [
        "payroll.group.3",
        "payroll.attendance_type.4",
        "payroll.unit.2",
        "payroll.employee.2",
    ] {
        ok(api.remove_payroll_master(key).unwrap());
    }
    let m = api.payroll_masters().unwrap();
    assert!(!m.groups.contains_key(&EmployeeGroupId(3)));
    assert!(!m.attendance_types.contains_key(&AttendanceTypeId(4)));
    assert!(!m.units.contains_key(&HRS));
    assert!(!m.employees.contains_key(&MEERA));
    // The group it was under is free again.
    ok(api.remove_payroll_master("payroll.group.2").unwrap());
}
