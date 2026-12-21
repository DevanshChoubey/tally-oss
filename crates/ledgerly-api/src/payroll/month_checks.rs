//! What a payroll draft checks before it pays an employee's month (round s110): the salary
//! details hold for the whole month.

use ledgerly_core::{Date, Outcome};
use ledgerly_payroll::masters::{Employee, SalaryDetails};
use ledgerly_payroll::salary_details_for;

use super::masters::PayrollMasters;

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
