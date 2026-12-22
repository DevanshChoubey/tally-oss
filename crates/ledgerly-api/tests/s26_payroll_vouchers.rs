//! S26: attendance vouchers and payroll vouchers with auto-fill, posted to the books.
//!
//! Provenance: `derived` from the product's payroll voucher help (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30): attendance auto-fill lists every employee of the
//! group with the default value; payroll auto-fill for Salary fills every employee's pay heads
//! and credits net salary to the payroll ledger. Amounts are worked by hand in each test from
//! the salary details (November 2026 has 30 days).
//!
//! Seen failing (round s26): written after the API code, so checked by breaking it: with the
//! auto-fill's group filter, employment filter and sort removed, attendance overwritten instead
//! of added, the attendance checks removed, the net salary not credited, employees without
//! salary details not named and the employee's name dropped from the refusal, the first seven
//! tests failed on their assertions. The last test was not seen failing: the engine refuses a
//! part month and an empty file on its own, so removing the API's own checks leaves it green.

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
use ledgerly_core::{Decimal, DrCr, LedgerId, Outcome, Paise, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refused<T: Debug>(out: Result<Outcome<T>, ApiError>) {
    match out {
        Ok(Outcome::Unsupported(_)) => {}
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

/// The payroll file with Ravi and Arjun in Factory, Meera in Office, and Factory's salary
/// details: Basic on attendance 30,000, HRA 12,000, Conveyance 1,600 and Canteen typed.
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
            &[
                (BASIC, Some(30_000)),
                (HRA, Some(12_000)),
                (CONVEYANCE, Some(1_600)),
                (CANTEEN, None),
            ],
        ))
        .unwrap());
    (dir, api)
}

fn present(api: &mut Api, number: u64, entries: &[(EmployeeId, i64)]) {
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number,
            date: date!(2026 - 11 - 30),
            narration: String::new(),
            entries: entries
                .iter()
                .map(|(employee, days)| AttendanceEntry {
                    employee: *employee,
                    attendance_type: PRESENT,
                    value: Decimal::from(*days),
                })
                .collect(),
        })
        .unwrap());
}

fn salary_fill(
    group: Option<ledgerly_api::payroll::rules::masters::EmployeeGroupId>,
) -> PayrollFill {
    PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        group,
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 11 - 30),
        id: VoucherId(9001),
        user_values: BTreeMap::new(),
    }
}

fn line(v: &ledgerly_model::Voucher, ledger: LedgerId) -> (DrCr, Paise) {
    let l = v
        .ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .unwrap_or_else(|| panic!("no line for ledger {}", ledger.0));
    (l.amount.side, l.amount.amount)
}

#[test]
fn attendance_auto_fill_lists_the_group_by_name_with_the_default_value() {
    // provenance: derived — Factory holds Ravi Patil and Arjun Rao; by name Arjun comes first.
    let (_dir, api) = staffed();
    let entries = value(api.attendance_autofill(&AttendanceFill {
        date: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        attendance_type: PRESENT,
        value: Decimal::from(30),
        order: FillOrder::EmployeeName,
    }));
    let who: Vec<EmployeeId> = entries.iter().map(|e| e.employee).collect();
    assert_eq!(who, vec![ARJUN, RAVI]);
    assert!(entries.iter().all(|e| e.value == Decimal::from(30)));
}

#[test]
fn attendance_auto_fill_leaves_out_an_employee_who_has_left() {
    // provenance: derived — Arjun resigned on 15-11-2026, before the voucher date.
    let (_dir, mut api) = staffed();
    let mut arjun = employee(ARJUN, "Arjun Rao", FACTORY);
    arjun.resigned = Some(date!(2026 - 11 - 15));
    ok(api.put_employee(&arjun).unwrap());
    let entries = value(api.attendance_autofill(&AttendanceFill {
        date: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        attendance_type: PRESENT,
        value: Decimal::from(30),
        order: FillOrder::EmployeeName,
    }));
    let who: Vec<EmployeeId> = entries.iter().map(|e| e.employee).collect();
    assert_eq!(who, vec![RAVI]);
}

#[test]
fn attendance_vouchers_in_the_month_are_added_up() {
    // provenance: derived — 20 days on one voucher and 8 on another make 28.
    let (_dir, mut api) = staffed();
    present(&mut api, 1, &[(RAVI, 20)]);
    present(&mut api, 2, &[(RAVI, 8), (ARJUN, 30)]);
    let a = api
        .attendance_between(date!(2026 - 11 - 01), date!(2026 - 11 - 30))
        .unwrap();
    assert_eq!(a[&RAVI][&PRESENT], Decimal::from(28));
    assert_eq!(a[&ARJUN][&PRESENT], Decimal::from(30));
    assert_eq!(api.attendance_vouchers().unwrap().len(), 2);
    assert_eq!(api.next_attendance_number().unwrap(), 3);
}

#[test]
fn a_bad_attendance_voucher_is_refused() {
    let (_dir, mut api) = staffed();
    let entry = |employee, value| AttendanceEntry {
        employee,
        attendance_type: PRESENT,
        value,
    };
    let voucher = |entries| AttendanceVoucher {
        number: 1,
        date: date!(2026 - 11 - 30),
        narration: String::new(),
        entries,
    };
    refused(api.put_attendance_voucher(&voucher(vec![entry(RAVI, Decimal::from(-1))])));
    refused(api.put_attendance_voucher(&voucher(vec![
        entry(RAVI, Decimal::from(10)),
        entry(RAVI, Decimal::from(5)),
    ])));
    refused(api.put_attendance_voucher(&voucher(vec![entry(EmployeeId(99), Decimal::ONE)])));
    refused(api.put_attendance_voucher(&voucher(Vec::new())));
    assert_eq!(api.attendance_vouchers().unwrap().len(), 0);
}

#[test]
fn the_salary_voucher_debits_earnings_credits_deductions_and_the_net_and_posts() {
    // provenance: derived —
    // Ravi: Basic 30,000 × 28 ÷ 30 = 28,000; HRA 12,000; Conveyance 1,600; Canteen 350;
    //   net 41,600 − 350 = 41,250.
    // Arjun: Basic 30,000 × 30 ÷ 30 = 30,000; HRA 12,000; Conveyance 1,600; Canteen nothing
    //   typed, 0; net 43,600.
    // Journal: Dr Basic 58,000, Dr HRA 24,000, Dr Conveyance 3,200; Cr Canteen 350,
    //   Cr Salary Payable 41,250 + 43,600 = 84,850 (Dr 85,200 = Cr 350 + 84,850).
    let (_dir, mut api) = staffed();
    present(&mut api, 1, &[(RAVI, 28), (ARJUN, 30)]);
    let mut fill = salary_fill(Some(FACTORY));
    fill.user_values
        .insert(RAVI, BTreeMap::from([(CANTEEN, rs(350))]));
    let draft = value(api.payroll_draft(&fill));
    let v = &draft.voucher;
    assert_eq!(line(v, BASIC), (DrCr::Dr, rs(58_000)));
    assert_eq!(line(v, HRA), (DrCr::Dr, rs(24_000)));
    assert_eq!(line(v, CONVEYANCE), (DrCr::Dr, rs(3_200)));
    assert_eq!(line(v, CANTEEN), (DrCr::Cr, rs(350)));
    assert_eq!(line(v, SALARY_PAYABLE), (DrCr::Cr, rs(84_850)));
    assert_eq!(v.ledger_lines.len(), 5);
    assert_eq!(v.rare.forex.len(), 0);
    let ravi = draft
        .record
        .workings
        .iter()
        .find(|w| w.employee == RAVI)
        .unwrap();
    assert_eq!(ravi.net, rs(41_250));
    value(api.execute(Command::PostVoucher(draft.voucher.clone())));
    let posted = value(api.payroll_vouchers());
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].record.workings.len(), 2);
    // A second salary voucher for the same employees and month is refused.
    let mut again = salary_fill(Some(FACTORY));
    again.id = VoucherId(9002);
    refused(api.payroll_draft(&again));
}

#[test]
fn employees_without_salary_details_are_left_out_and_named() {
    // provenance: derived — Meera (Office) has no salary details; Ravi and Arjun are worked.
    let (_dir, mut api) = staffed();
    present(&mut api, 1, &[(RAVI, 30), (ARJUN, 30)]);
    let draft = value(api.payroll_draft(&salary_fill(None)));
    assert_eq!(draft.without_salary_details, vec![MEERA]);
    assert_eq!(draft.record.workings.len(), 2);
    // Arjun Rao before Ravi Patil, by name.
    assert_eq!(draft.record.workings[0].employee, ARJUN);
}

#[test]
fn an_employee_the_engine_cannot_work_refuses_the_whole_voucher() {
    // provenance: derived. Ravi was present all 30 days of November: Basic 30,000, HRA 12,000 and
    // Conveyance 1,600 are 43,600. A canteen deduction of 43,601 is more than that, and nobody
    // is paid a negative salary.
    let (_dir, mut api) = staffed();
    present(&mut api, 1, &[(RAVI, 30), (ARJUN, 30)]);
    let mut fill = salary_fill(Some(FACTORY));
    let canteen = |rupees: i64| BTreeMap::from([(CANTEEN, Paise::new(rupees * 100))]);
    fill.user_values = BTreeMap::from([(RAVI, canteen(43_601))]);
    match api.payroll_draft(&fill) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.what.contains("Ravi Patil"), "{u:?}");
            assert!(u.reason.contains("more than the pay"), "{u:?}");
        }
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn attendance_of_more_days_than_the_month_has_refuses_the_whole_voucher() {
    // November has 30 days. Until round s110 the engine refused this as a share of the month; the
    // draft now checks the attendance first, and still names the employee.
    let (_dir, mut api) = staffed();
    present(&mut api, 1, &[(RAVI, 31), (ARJUN, 30)]);
    match api.payroll_draft(&salary_fill(Some(FACTORY))) {
        Ok(Outcome::Unsupported(u)) => assert!(
            u.reason.contains("Ravi Patil has 31 days with pay")
                && u.reason.contains("a month of 30 days"),
            "{u:?}"
        ),
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn a_period_that_is_not_a_month_or_a_file_without_payroll_settings_is_refused() {
    let (_dir, api) = staffed();
    let mut fill = salary_fill(Some(FACTORY));
    fill.to = date!(2026 - 11 - 15);
    refused(api.payroll_draft(&fill));
    let (_dir2, bare) = bare_file();
    refused(bare.payroll_draft(&salary_fill(None)));
}
