//! What a payroll draft checks before it pays an employee's month (round s110): the salary
//! details hold for the whole month, the attendance is entered and possible, and no earlier
//! month of the tax year is left out.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, Outcome};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceTypeId, Calculation, Employee, EmployeeId, SalaryDetails,
};
use ledgerly_payroll::statutory::TaxToDate;
use ledgerly_payroll::{
    Process, compute::days_in_month, compute::month_bounds, salary_details_for,
};

use super::masters::PayrollMasters;
use super::vouchers::{PostedPayroll, employed_between, tax_year_start};
use crate::error::ApiError;
use crate::facade::Api;

const WHAT: &str = "Payroll voucher";

/// The salary details in force through the employee's part of `from` to `to`; `None` when there
/// are none.
///
/// A change of the pay heads or rates inside the month is refused. Attendance is a total for the
/// month, so the days worked at each rate are not known, and the help gives a flat rate or a
/// computed value no share of a month.
pub(super) fn details_for<'a>(
    m: &'a PayrollMasters,
    e: &Employee,
    (from, to): (Date, Date),
) -> Outcome<Option<&'a SalaryDetails>> {
    let first = from.max(e.joined);
    let last = e.resigned.map_or(to, |r| r.min(to));
    let on = |day: Date| salary_details_for(e, &m.groups, &m.salary, day);
    let Some(details) = on(last) else {
        return Outcome::Value(None);
    };
    let mut days: Vec<Date> = m
        .salary
        .iter()
        .map(|d| d.from)
        .filter(|d| *d > first && *d <= last)
        .collect();
    days.sort_unstable();
    let mut before = on(first);
    for day in days {
        let now = on(day);
        if now.map(|d| &d.lines) != before.map(|d| &d.lines) {
            return Outcome::unsupported(
                WHAT,
                format!(
                    "{}'s salary details change on {day}, inside the month: the attendance does not say how many days were worked at each rate. Make the change effective from the first of a month, and pay any difference in a pay head of its own",
                    e.name
                ),
            );
        }
        before = now;
    }
    Outcome::Value(Some(details))
}

/// Refuses a month whose attendance is missing or impossible.
///
/// Missing: no entry, not even 0, for an attendance type a pay head of the employee pays on;
/// the pay would be nil beside the flat allowances paid in full. Impossible: the days with pay
/// and the days without pay come to more than the month has. Types may overlap within each
/// kind, so only the largest of each is counted.
pub(super) fn attendance(
    m: &PayrollMasters,
    e: &Employee,
    details: &SalaryDetails,
    from: Date,
    entered: &BTreeMap<AttendanceTypeId, Decimal>,
) -> Outcome<()> {
    let mut paid = Decimal::ZERO;
    let mut unpaid = Decimal::ZERO;
    for (id, days) in entered {
        match m.attendance_types.get(id).map(|t| t.kind) {
            Some(AttendanceKind::AttendanceWithPay) => paid = paid.max(*days),
            Some(AttendanceKind::LeaveWithoutPay) => unpaid = unpaid.max(*days),
            Some(AttendanceKind::Production | AttendanceKind::UserDefinedCalendar) | None => {}
        }
    }
    let month = Decimal::from(days_in_month(from));
    if paid.checked_add(unpaid).is_none_or(|d| d > month) {
        return Outcome::unsupported(
            WHAT,
            format!(
                "{} has {paid} days with pay and {unpaid} without pay in a month of {month} days; correct the attendance",
                e.name
            ),
        );
    }
    for line in &details.lines {
        let Some(Calculation::OnAttendance { attendance: id, .. }) =
            m.pay_heads.get(&line.pay_head).map(|h| &h.calculation)
        else {
            continue;
        };
        let Some(ty) = m.attendance_types.get(id) else {
            continue;
        };
        if ty.kind == AttendanceKind::AttendanceWithPay && !entered.contains_key(id) {
            return Outcome::unsupported(
                WHAT,
                format!(
                    "no {} is entered for {} this month; enter the days, 0 if there were none",
                    ty.name, e.name
                ),
            );
        }
    }
    Outcome::Value(())
}

/// Records in `t` the earlier months of the tax year with no posted salary for the employee.
///
/// A month counts when the employee was employed in it with salary details. It does not when
/// nothing could be posted for it: attendance entered with no day paid, and no flat rate.
pub(super) fn earlier_months(
    api: &Api,
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    e: &Employee,
    from: Date,
    t: &mut TaxToDate,
) -> Result<(), ApiError> {
    let Some(mut month) = tax_year_start(from) else {
        return Ok(());
    };
    let mut any = false;
    let mut missing: Option<Date> = None;
    let mut first_missing: Option<Date> = None;
    while month < from {
        let (start, end) = month_bounds(month.year(), month.month())?;
        let is_posted = posted.iter().any(|p| {
            p.record.process == Process::Salary
                && p.record.from == start
                && p.record.workings.iter().any(|w| w.employee == e.id)
        });
        if is_posted {
            any = true;
        } else if employed_between(e, start, end)
            && let Some(d) = salary_details_for(e, &m.groups, &m.salary, end)
            && !nothing_paid(m, d, e.id, &api.attendance_between(start, end)?)
        {
            first_missing = first_missing.or(Some(start));
            if any {
                missing = missing.or(Some(start));
            }
        }
        let Some(next) = end.next_day() else {
            break;
        };
        month = next;
    }
    t.skipped = missing;
    t.uncounted_from = if missing.is_none() {
        first_missing
    } else {
        None
    };
    Ok(())
}

/// Whether the attendance entered for the month pays nothing on salary details without a flat
/// rate.
fn nothing_paid(
    m: &PayrollMasters,
    details: &SalaryDetails,
    employee: EmployeeId,
    attendance: &BTreeMap<EmployeeId, BTreeMap<AttendanceTypeId, Decimal>>,
) -> bool {
    let flat = details.lines.iter().any(|l| {
        m.pay_heads
            .get(&l.pay_head)
            .is_some_and(|h| h.calculation == Calculation::FlatRate)
    });
    let days: Vec<Decimal> = attendance
        .get(&employee)
        .into_iter()
        .flatten()
        .filter(|(id, _)| {
            m.attendance_types.get(id).is_some_and(|t| {
                matches!(
                    t.kind,
                    AttendanceKind::AttendanceWithPay | AttendanceKind::Production
                )
            })
        })
        .map(|(_, d)| *d)
        .collect();
    !flat && !days.is_empty() && days.iter().all(Decimal::is_zero)
}
