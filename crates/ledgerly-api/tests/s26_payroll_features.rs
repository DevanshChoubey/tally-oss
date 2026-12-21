//! S26 cp8: the company features "Maintain Payroll" and "Enable Payroll Statutory" (F11).
//!
//! provenance: derived from <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>
//! (read 2026-11-30): payroll is turned on with F11 (Company Features) "Maintain Payroll", and
//! the statutory features (PF, ESI, NPS, professional tax and income tax) with "Enable Payroll
//! Statutory". The help states no default; a company file stored before the switches existed
//! reads with both on, the round's rule, so a company that already keeps payroll keeps it.
//!
//! Test first: with `payroll_features` reading both off and `set_payroll_features` storing
//! nothing and checking nothing, and no gate in the payroll calls, every test below failed on its
//! assertions, `$TMPDIR/cp8-fail-4.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::masters::PayrollFeatures;
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, CalcPeriod, Calculation, EmployeeGroup, PayHeadType,
    PerDayBasis, SalaryOwner, StatutoryType,
};
use ledgerly_api::payroll::vouchers::{
    AttendanceEntry, AttendanceFill, AttendanceVoucher, FillOrder, PayrollFill,
};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Decimal, Outcome, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

/// provenance: derived, the round's wording of the two refusals.
const NOT_MAINTAINED: &str =
    "payroll is not maintained for this company; F11 turns on Maintain Payroll";
/// provenance: derived, as above.
const STATUTORY_OFF: &str =
    "payroll statutory is not enabled for this company; F11 turns on Enable Payroll Statutory";

const ON: PayrollFeatures = PayrollFeatures {
    maintain: true,
    statutory: true,
};
const PAYROLL_OFF: PayrollFeatures = PayrollFeatures {
    maintain: false,
    statutory: true,
};
const STATUTORY_ONLY_OFF: PayrollFeatures = PayrollFeatures {
    maintain: true,
    statutory: false,
};

fn refused_with<T: Debug>(out: Result<Outcome<T>, ApiError>, what: &str, reason: &str) {
    match out {
        Ok(Outcome::Unsupported(u)) => {
            assert_eq!(u.what, what);
            assert_eq!(u.reason, reason);
        }
        other => panic!("expected {what} refused ({reason}), got {other:?}"),
    }
}

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// `payroll_file` with the three employees and the Factory's salary details.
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

fn salary_fill(process: Process) -> PayrollFill {
    PayrollFill {
        process,
        from: date!(2026 - 11 - 01),
        to: date!(2026 - 11 - 30),
        group: Some(FACTORY),
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 11 - 30),
        id: VoucherId(9001),
        user_values: BTreeMap::new(),
    }
}

fn attendance() -> AttendanceVoucher {
    AttendanceVoucher {
        number: 1,
        date: date!(2026 - 11 - 30),
        narration: String::new(),
        entries: [RAVI, ARJUN]
            .into_iter()
            .map(|employee| AttendanceEntry {
                employee,
                attendance_type: PRESENT,
                value: Decimal::from(30_u8),
            })
            .collect(),
    }
}

fn pf_head() -> ledgerly_api::payroll::rules::masters::PayHead {
    statutory(
        PF_EE,
        PayHeadType::EmployeeStatutoryDeductions,
        StatutoryType::PfAccount,
        basic_only(),
    )
}

#[test]
fn a_company_without_the_switches_reads_payroll_and_statutory_on() {
    let (_dir, api) = payroll_file();
    assert_eq!(api.payroll_features().unwrap(), ON);
    let (_dir, bare) = bare_file();
    assert_eq!(bare.payroll_features().unwrap(), ON);
}

#[test]
fn payroll_off_and_on_again_is_stored_and_keeps_every_master() {
    let (_dir, mut api) = staffed();
    let before = api.payroll_masters().unwrap();
    ok(api.set_payroll_features(&PAYROLL_OFF).unwrap());
    assert_eq!(api.payroll_features().unwrap(), PAYROLL_OFF);
    assert_eq!(api.payroll_masters().unwrap(), before);
    ok(api.set_payroll_features(&ON).unwrap());
    assert_eq!(api.payroll_features().unwrap(), ON);
    assert_eq!(api.payroll_masters().unwrap(), before);
}

#[test]
fn payroll_off_refuses_payroll_and_attendance_vouchers() {
    let (_dir, mut api) = staffed();
    // Attendance first: round s110 refuses a salary paid on attendance that is not entered.
    ok(api.put_attendance_voucher(&attendance()).unwrap());
    let draft = value(api.payroll_draft(&salary_fill(Process::Salary)));
    ok(api.set_payroll_features(&PAYROLL_OFF).unwrap());

    refused_with(
        api.payroll_draft(&salary_fill(Process::Salary)),
        "Payroll voucher",
        NOT_MAINTAINED,
    );
    refused_with(
        api.execute(Command::PostVoucher(draft.voucher.clone())),
        "Payroll voucher",
        NOT_MAINTAINED,
    );
    refused_with(
        api.put_attendance_voucher(&AttendanceVoucher {
            number: 2,
            ..attendance()
        }),
        "Attendance voucher",
        NOT_MAINTAINED,
    );
    refused_with(
        api.delete_attendance_voucher(1),
        "Attendance voucher",
        NOT_MAINTAINED,
    );
    refused_with(
        api.attendance_autofill(&AttendanceFill {
            date: date!(2026 - 11 - 30),
            group: Some(FACTORY),
            attendance_type: PRESENT,
            value: Decimal::from(30_u8),
            order: FillOrder::EmployeeName,
        }),
        "Attendance auto-fill",
        NOT_MAINTAINED,
    );
    // The attendance voucher recorded while payroll was on is kept.
    assert_eq!(api.attendance_vouchers().unwrap(), vec![attendance()]);

    ok(api.set_payroll_features(&ON).unwrap());
    value(api.execute(Command::PostVoucher(draft.voucher)));
}

#[test]
fn statutory_off_refuses_statutory_pay_heads_processes_and_reports() {
    let (_dir, mut api) = staffed();
    ok(api.set_payroll_features(&STATUTORY_ONLY_OFF).unwrap());
    assert_eq!(api.payroll_features().unwrap(), STATUTORY_ONLY_OFF);

    refused_with(api.put_pay_head(&pf_head()), "Pay head", STATUTORY_OFF);
    assert!(
        !api.payroll_masters()
            .unwrap()
            .pay_heads
            .contains_key(&PF_EE)
    );
    for process in [
        Process::PfContribution,
        Process::EsiContribution,
        Process::NpsContribution,
    ] {
        refused_with(
            api.payroll_draft(&salary_fill(process)),
            "Payroll voucher",
            STATUTORY_OFF,
        );
    }
    let (from, to) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));
    refused_with(
        api.pf_statement(from, to, None),
        "PF statement",
        STATUTORY_OFF,
    );
    refused_with(
        api.esi_statement(from, to, None),
        "ESI statement",
        STATUTORY_OFF,
    );
    refused_with(
        api.pt_statement(from, to, None),
        "Professional tax statement",
        STATUTORY_OFF,
    );
    refused_with(api.form_24q(3), "Form 24Q", STATUTORY_OFF);
    refused_with(api.form_16(RAVI), "Form 16", STATUTORY_OFF);
    // A salary of earnings only is still processed.
    ok(api.put_attendance_voucher(&attendance()).unwrap());
    value(api.payroll_draft(&salary_fill(Process::Salary)));
}

#[test]
fn statutory_is_not_turned_off_while_a_pay_head_has_a_statutory_type() {
    let (_dir, mut api) = staffed();
    ok(api.put_pay_head(&pf_head()).unwrap());
    refused_with(
        api.set_payroll_features(&STATUTORY_ONLY_OFF),
        "Enable Payroll Statutory",
        "these pay heads have a statutory pay type: Employee PF @ 12%; alter or delete them first",
    );
    assert_eq!(api.payroll_features().unwrap(), ON);
    // With payroll off nothing is worked, so the statutory switch may be stored off with it...
    ok(api
        .set_payroll_features(&PayrollFeatures {
            maintain: false,
            statutory: false,
        })
        .unwrap());
    // ...but payroll is not turned back on with statutory off while the head is kept.
    refused_with(
        api.set_payroll_features(&STATUTORY_ONLY_OFF),
        "Enable Payroll Statutory",
        "these pay heads have a statutory pay type: Employee PF @ 12%; alter or delete them first",
    );
}

#[test]
fn statutory_off_processes_salary_without_payroll_settings() {
    // No payroll settings (no PF rate): with statutory on the draft is refused as before; with
    // statutory off nothing needs the PF rate, so the salary is worked.
    let (_dir, mut api) = bare_file();
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: FACTORY,
            name: "Factory".to_owned(),
            under: None,
        })
        .unwrap());
    ok(api
        .put_attendance_type(&AttendanceType {
            id: PRESENT,
            name: "Present".to_owned(),
            under: None,
            kind: AttendanceKind::AttendanceWithPay,
            unit: String::new(),
        })
        .unwrap());
    ok(api
        .put_pay_head(&head(
            BASIC,
            PayHeadType::Earnings,
            Calculation::OnAttendance {
                attendance: PRESENT,
                period: CalcPeriod::Months,
                per_day: PerDayBasis::CalendarPeriod,
            },
        ))
        .unwrap());
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(30_000))],
        ))
        .unwrap());
    let mut ravi_only = attendance();
    ravi_only.entries.retain(|e| e.employee == RAVI);
    ok(api.put_attendance_voucher(&ravi_only).unwrap());
    refused_with(
        api.payroll_draft(&salary_fill(Process::Salary)),
        "Payroll voucher",
        "set the company's payroll settings (PF rate) first",
    );
    ok(api.set_payroll_features(&STATUTORY_ONLY_OFF).unwrap());
    let draft = value(api.payroll_draft(&salary_fill(Process::Salary)));
    // provenance: derived, 30 of 30 days present on a monthly basic of 30,000.00.
    assert_eq!(draft.record.workings.len(), 1);
    assert_eq!(draft.record.workings[0].employee, RAVI);
    let basic = draft
        .voucher
        .ledger_lines
        .iter()
        .find(|l| l.ledger == BASIC)
        .unwrap();
    assert_eq!(basic.amount.amount, rs(30_000));
}
