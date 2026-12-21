//! Round s110: what a payroll draft refuses before it pays a month (payroll tester's items 7
//! and 9): a salary revision inside the month, attendance missing or impossible, and an earlier
//! month left out of the year's income tax.
//!
//! Provenance: `derived` by hand; each value test writes its working. Not run while written: the
//! owner runs the suite at the end of the round.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceTypeId, CalcPeriod, Calculation, EmployeeGroupId, EmployeeId, PayHeadType,
    PerDayBasis, SalaryOwner, StatutoryType,
};
use ledgerly_api::payroll::vouchers::{
    AttendanceEntry, AttendanceVoucher, PayrollDraft, PayrollFill,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

const NOV: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));

/// Ravi alone in Factory: Basic 30,000 on attendance and HRA 12,000 from 1 April 2026.
fn factory() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    details(
        &mut api,
        SalaryOwner::Group(FACTORY),
        date!(2026 - 04 - 01),
        30_000,
    );
    (dir, api)
}

fn details(api: &mut Api, owner: SalaryOwner, from: Date, basic: i64) {
    ok(api
        .put_salary_details(&salary(
            owner,
            from,
            &[(BASIC, Some(basic)), (HRA, Some(12_000))],
        ))
        .unwrap());
}

fn enter(api: &mut Api, entries: &[(AttendanceTypeId, i64)]) {
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number: 1,
            date: NOV.1,
            narration: String::new(),
            entries: entries
                .iter()
                .map(|(attendance_type, days)| AttendanceEntry {
                    employee: RAVI,
                    attendance_type: *attendance_type,
                    value: Decimal::from(*days),
                })
                .collect(),
        })
        .unwrap());
}

fn draft(api: &Api, group: EmployeeGroupId, (from, to): (Date, Date)) -> Outcome<PayrollDraft> {
    api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from,
        to,
        group: Some(group),
        ledger: SALARY_PAYABLE,
        date: to,
        id: VoucherId(9000 + u64::from(to.ordinal())),
        user_values: BTreeMap::new(),
    })
    .unwrap()
}

fn worked(out: Outcome<PayrollDraft>) -> PayrollDraft {
    match out {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn reason(out: Outcome<PayrollDraft>) -> String {
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(d) => panic!("worked: {:?}", d.record),
    }
}

fn amount(d: &PayrollDraft, head: LedgerId) -> Option<Paise> {
    d.record.workings.first().unwrap().amount_of(head)
}

#[test]
fn a_revision_inside_the_month_is_refused() {
    // 30,000 to 15 November and 60,000 from the 16th: the whole month at 60,000 is wrong, and 20
    // days present do not say how many fell on each side of the 16th.
    let (_dir, mut api) = factory();
    enter(&mut api, &[(PRESENT, 20)]);
    details(
        &mut api,
        SalaryOwner::Employee(RAVI),
        date!(2026 - 11 - 16),
        60_000,
    );
    let why = reason(draft(&api, FACTORY, NOV));
    assert!(why.contains("change on 2026-11-16"), "{why}");
}

#[test]
fn a_revision_on_the_first_or_one_that_changes_nothing_is_paid() {
    // From 1 November 60,000 × 20 ÷ 30 = 40,000; the same rates entered again on the 16th
    // change nothing.
    let (_dir, mut api) = factory();
    enter(&mut api, &[(PRESENT, 20)]);
    for from in [NOV.0, date!(2026 - 11 - 16)] {
        details(&mut api, SalaryOwner::Employee(RAVI), from, 60_000);
    }
    let d = worked(draft(&api, FACTORY, NOV));
    assert_eq!(amount(&d, BASIC), Some(rs(40_000)));
}

#[test]
fn attendance_not_entered_is_refused_and_nil_days_are_paid_as_nil() {
    // Without an entry Basic would be nil beside an HRA of 12,000. With 0 entered it is nil:
    // 30,000 × 0 ÷ 30 = 0, and the flat HRA 12,000.
    let (_dir, mut api) = factory();
    let why = reason(draft(&api, FACTORY, NOV));
    assert!(
        why.contains("no Present is entered for Ravi Patil"),
        "{why}"
    );
    enter(&mut api, &[(PRESENT, 0)]);
    let d = worked(draft(&api, FACTORY, NOV));
    assert_eq!(amount(&d, BASIC), Some(Paise::ZERO));
    assert_eq!(amount(&d, HRA), Some(rs(12_000)));
}

#[test]
fn days_present_and_absent_beyond_the_month_are_refused() {
    // 30 + 5 = 35 days in a November of 30. 25 + 5 = 30 is a month: 30,000 × 25 ÷ 30 = 25,000.
    let (_dir, mut api) = factory();
    enter(&mut api, &[(PRESENT, 30), (ABSENT, 5)]);
    let why = reason(draft(&api, FACTORY, NOV));
    assert!(why.contains("30 days with pay and 5 without pay"), "{why}");
    enter(&mut api, &[(PRESENT, 25), (ABSENT, 5)]);
    let d = worked(draft(&api, FACTORY, NOV));
    assert_eq!(amount(&d, BASIC), Some(rs(25_000)));
}

/// Meera alone in Office: HRA 1,56,250 and income tax from 1 April 2026.
fn office() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(MEERA, "Meera Shah", OFFICE))
        .unwrap());
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    ok(api.put_pay_head(&tds).unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(1_56_250)), (TDS, None)],
        ))
        .unwrap());
    (dir, api)
}

#[test]
fn a_month_skipped_after_a_posted_one_refuses_the_tax() {
    // April posted, May not: June would take the year as 1,56,250 × 11 and leave May's salary
    // out of the year for good.
    let (_dir, mut api) = office();
    let april = worked(draft(
        &api,
        OFFICE,
        (date!(2026 - 04 - 01), date!(2026 - 04 - 30)),
    ));
    match api.execute(Command::PostVoucher(april.voucher)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let june = (date!(2026 - 06 - 01), date!(2026 - 06 - 30));
    let why = reason(draft(&api, OFFICE, june));
    assert!(why.contains("Meera Shah for May 2026"), "{why}");
}

#[test]
fn months_before_the_first_posted_salary_are_named_in_the_working() {
    // Books that start their payroll in November: worked on November to March, and the working
    // says that April onwards is not counted.
    let (_dir, api) = office();
    let d = worked(draft(&api, OFFICE, NOV));
    let lines = &d.record.workings.first().unwrap().lines;
    let working = &lines.iter().find(|l| l.pay_head == TDS).unwrap().working;
    assert!(
        working.contains("no salary is posted for the months from April 2026"),
        "{working}"
    );
}

/// Ravi, employed from 16 November 2026, alone in Factory on the fixture's salary.
fn joined_on_the_16th() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = factory();
    let mut ravi = employee(RAVI, "Ravi Patil", FACTORY);
    ravi.joined = date!(2026 - 11 - 16);
    ok(api.put_employee(&ravi).unwrap());
    (dir, api)
}

#[test]
fn a_joiner_is_not_paid_for_more_days_than_employed() {
    // 16 to 30 November is 15 days: 30 days present is refused; 15 pay 30,000 × 15 ÷ 30 = 15,000.
    let (_dir, mut api) = joined_on_the_16th();
    enter(&mut api, &[(PRESENT, 30)]);
    let why = reason(draft(&api, FACTORY, NOV));
    assert!(why.contains("employed for 15 days"), "{why}");
    enter(&mut api, &[(PRESENT, 15)]);
    let d = worked(draft(&api, FACTORY, NOV));
    assert_eq!(amount(&d, BASIC), Some(rs(15_000)));
}

#[test]
fn pay_reduced_for_absence_needs_the_days_before_joining() {
    // HRA 12,000 less days without pay. With none entered the joiner of the 16th would get the
    // whole 12,000. The 15 days before joining and 1 absent: 12,000 − 12,000 × 16 ÷ 30 = 5,600.
    let (_dir, mut api) = joined_on_the_16th();
    ok(api
        .put_pay_head(&head(
            HRA,
            PayHeadType::Earnings,
            Calculation::OnAttendance {
                attendance: ABSENT,
                period: CalcPeriod::Months,
                per_day: PerDayBasis::CalendarPeriod,
            },
        ))
        .unwrap());
    enter(&mut api, &[(PRESENT, 14)]);
    let why = reason(draft(&api, FACTORY, NOV));
    assert!(why.contains("not employed for 15 days"), "{why}");
    enter(&mut api, &[(PRESENT, 14), (ABSENT, 16)]);
    let d = worked(draft(&api, FACTORY, NOV));
    assert_eq!(amount(&d, HRA), Some(rs(5_600)));
}

/// The November fill of Factory's salary, with `values` typed.
fn fill(date: Date, values: &[(EmployeeId, LedgerId, i64)]) -> PayrollFill {
    let mut user_values: BTreeMap<EmployeeId, BTreeMap<LedgerId, Paise>> = BTreeMap::new();
    for (employee, head, amount) in values {
        user_values
            .entry(*employee)
            .or_default()
            .insert(*head, rs(*amount));
    }
    PayrollFill {
        process: Process::Salary,
        from: NOV.0,
        to: NOV.1,
        group: Some(FACTORY),
        ledger: SALARY_PAYABLE,
        date,
        id: VoucherId(9001),
        user_values,
    }
}

#[test]
fn a_salary_voucher_dated_before_its_month_is_refused() {
    let (_dir, mut api) = factory();
    enter(&mut api, &[(PRESENT, 30)]);
    for (on, accepted) in [
        (date!(2026 - 04 - 05), false),
        (date!(2026 - 10 - 31), false),
        (NOV.0, true),
        // Paid the month after.
        (date!(2026 - 12 - 05), true),
    ] {
        let out = api.payroll_draft(&fill(on, &[])).unwrap();
        assert_eq!(out.is_unsupported(), !accepted, "{on}");
    }
}

#[test]
fn a_typed_value_that_would_not_be_used_is_refused() {
    let (_dir, mut api) = factory();
    enter(&mut api, &[(PRESENT, 30)]);
    for (values, says) in [
        // No employee 99; Basic is on attendance; Canteen is not in Ravi's salary details.
        ((EmployeeId(99), CANTEEN, 100), "employee 99"),
        ((RAVI, BASIC, 100), "Basic Pay"),
        ((RAVI, CANTEEN, 100), "Canteen Recovery"),
    ] {
        let why = reason(api.payroll_draft(&fill(NOV.1, &[values])).unwrap());
        assert!(why.contains(says), "{why}");
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(BASIC, Some(30_000)), (HRA, Some(12_000)), (CANTEEN, None)],
        ))
        .unwrap());
    let why = reason(
        api.payroll_draft(&fill(NOV.1, &[(RAVI, CANTEEN, -100)]))
            .unwrap(),
    );
    assert!(why.contains("negative"), "{why}");
    let d = worked(
        api.payroll_draft(&fill(NOV.1, &[(RAVI, CANTEEN, 100)]))
            .unwrap(),
    );
    assert_eq!(amount(&d, CANTEEN), Some(rs(100)));
}
