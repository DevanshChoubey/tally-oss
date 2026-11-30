//! S26 cp6: attendance vouchers altered and deleted, and the auto-fill's "Sort by".
//!
//! Provenance: `derived` from the attendance voucher help
//! (<https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/>, read
//! 2026-11-30: the auto-fill's "Sort by" is Employee Name or Employee Number) and from Ledgerly's
//! rule that a posted payroll voucher's pay must keep agreeing with the attendance it was worked
//! from: an attendance voucher dated in the month of a posted payroll voucher that paid one of its
//! employees is neither altered nor deleted, and no new one is entered for such an employee. The
//! fixture's journal type is numbered automatically from 1 each financial year
//! (`ledgerly_model::seed_voucher_types`), so the first payroll voucher posted is number 1.
//!
//! Test first: see the commit message and `$TMPDIR/cp6-fail-1.log`.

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
use ledgerly_api::payroll::rules::masters::{EmployeeId, SalaryOwner};
use ledgerly_api::payroll::vouchers::{
    AttendanceEntry, AttendanceFill, AttendanceVoucher, FillOrder, PayrollFill,
};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Date, Decimal, Outcome, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// The refusal as "what: reason"; anything else as its debug text, for the assertion to show.
fn reason<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => format!("{}: {}", u.what, u.reason),
        other => format!("not refused: {other:?}"),
    }
}

/// Ravi and Arjun in Factory, Meera in Office, and Factory's salary details.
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

fn voucher(number: u64, date: Date, entries: &[(EmployeeId, i64)]) -> AttendanceVoucher {
    AttendanceVoucher {
        number,
        date,
        narration: String::new(),
        entries: entries
            .iter()
            .map(|(employee, days)| AttendanceEntry {
                employee: *employee,
                attendance_type: PRESENT,
                value: Decimal::from(*days),
            })
            .collect(),
    }
}

/// Voucher 1 (30-11-2026, Ravi 28 days, Arjun 30), then the Factory's November salary posted.
fn posted() -> (tempfile::TempDir, Api, AttendanceVoucher) {
    let (dir, mut api) = staffed();
    let v = voucher(1, date!(2026 - 11 - 30), &[(RAVI, 28), (ARJUN, 30)]);
    ok(api.put_attendance_voucher(&v).unwrap());
    let fill = PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 11 - 30),
        id: VoucherId(9001),
        user_values: BTreeMap::new(),
    };
    let draft = value(api.payroll_draft(&fill));
    value(api.execute(Command::PostVoucher(draft.voucher)));
    (dir, api, v)
}

/// provenance: derived: voucher 1 is dated 30-11-2026 and the posted salary voucher 1 pays Ravi
/// and Arjun for November 2026.
const COVERED: &str = "Attendance voucher: voucher 1 of 2026-11-30 is used by the posted payroll vouchers 1 (Salary); cancel them first, or the pay they hold would no longer agree with the attendance";

#[test]
fn deleting_a_voucher_a_posted_salary_covers_is_refused_and_names_it() {
    let (_dir, mut api, v) = posted();
    assert_eq!(reason(api.delete_attendance_voucher(1)), COVERED);
    assert_eq!(api.attendance_vouchers().unwrap(), vec![v]);
}

#[test]
fn altering_a_covered_voucher_is_refused_and_an_untouched_save_is_kept() {
    let (_dir, mut api, v) = posted();
    // Another value for Ravi.
    let changed = voucher(1, date!(2026 - 11 - 30), &[(RAVI, 30), (ARJUN, 30)]);
    assert_eq!(reason(api.put_attendance_voucher(&changed)), COVERED);
    // Moved out of November: the voucher it was is covered.
    let moved = voucher(1, date!(2026 - 12 - 01), &[(RAVI, 28), (ARJUN, 30)]);
    assert_eq!(reason(api.put_attendance_voucher(&moved)), COVERED);
    assert_eq!(api.attendance_vouchers().unwrap(), vec![v.clone()]);
    // Saved untouched, or with only its narration changed: nothing a figure reads changes.
    ok(api.put_attendance_voucher(&v).unwrap());
    let mut noted = v.clone();
    "Checked against the register".clone_into(&mut noted.narration);
    ok(api.put_attendance_voucher(&noted).unwrap());
    assert_eq!(api.attendance_vouchers().unwrap(), vec![noted]);
    // A new voucher in November for Ravi, whom the salary paid, is refused; one for Meera, whom
    // no posted voucher paid, is saved.
    let more = voucher(2, date!(2026 - 11 - 15), &[(RAVI, 1)]);
    assert_eq!(
        reason(api.put_attendance_voucher(&more)),
        "Attendance voucher: voucher 2 of 2026-11-15 is used by the posted payroll vouchers 1 (Salary); cancel them first, or the pay they hold would no longer agree with the attendance"
    );
    ok(api
        .put_attendance_voucher(&voucher(2, date!(2026 - 11 - 15), &[(MEERA, 1)]))
        .unwrap());
    assert_eq!(api.attendance_vouchers().unwrap().len(), 2);
}

#[test]
fn deleting_an_uncovered_voucher_removes_it() {
    let (_dir, mut api) = staffed();
    ok(api
        .put_attendance_voucher(&voucher(1, date!(2026 - 11 - 30), &[(RAVI, 28)]))
        .unwrap());
    ok(api
        .put_attendance_voucher(&voucher(2, date!(2026 - 12 - 31), &[(ARJUN, 31)]))
        .unwrap());
    ok(api.delete_attendance_voucher(2).unwrap());
    let left: Vec<u64> = api
        .attendance_vouchers()
        .unwrap()
        .iter()
        .map(|v| v.number)
        .collect();
    assert_eq!(left, vec![1]);
    assert_eq!(
        reason(api.delete_attendance_voucher(7)),
        "Attendance voucher: there is no attendance voucher 7"
    );
}

#[test]
fn attendance_auto_fill_sorts_by_employee_number_when_asked() {
    // provenance: derived: the fixture numbers its employees E001 Ravi, E002 Meera, E003 Arjun;
    // by name they are Arjun, Meera, Ravi.
    let (_dir, api) = staffed();
    let fill = |order| AttendanceFill {
        date: date!(2026 - 11 - 30),
        group: None,
        attendance_type: PRESENT,
        value: Decimal::from(30),
        order,
    };
    let who = |entries: Vec<AttendanceEntry>| -> Vec<EmployeeId> {
        entries.iter().map(|e| e.employee).collect()
    };
    assert_eq!(
        who(value(
            api.attendance_autofill(&fill(FillOrder::EmployeeNumber))
        )),
        vec![RAVI, MEERA, ARJUN]
    );
    assert_eq!(
        who(value(
            api.attendance_autofill(&fill(FillOrder::EmployeeName))
        )),
        vec![ARJUN, MEERA, RAVI]
    );
}
