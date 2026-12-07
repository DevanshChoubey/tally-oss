//! Round s43: the Daily choice of Auto Column, a column per day.
//!
//! Source, read 2026-12-07: `help.tallysolutions.com/balance-sheet-tally/` says "You can choose
//! different time periods such as daily, weekly, monthly, quarterly, and so on" for Alt+N (Auto
//! Column). A day bounds itself, so a daily column needs no rule the page leaves out; what a column
//! holds is the same as for the other choices (each report's own rule). Every expected value is
//! derived by hand from the calendar.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use ledgerly_core::{FinancialYear, Period};
use ledgerly_model::Scenario;
use ledgerly_reports::params::{day_periods, expand_columns};
use ledgerly_reports::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use time::macros::date;

#[test]
fn day_periods_are_each_day_of_the_period_in_order() {
    // derived: 30 March to 2 April 2027 is four days, crossing a month end (March has 31 days).
    let period = Period::new(date!(2027 - 03 - 30), date!(2027 - 04 - 02)).unwrap();
    let got = day_periods(period).unwrap();
    let want = [
        date!(2027 - 03 - 30),
        date!(2027 - 03 - 31),
        date!(2027 - 04 - 01),
        date!(2027 - 04 - 02),
    ]
    .map(|d| Period::new(d, d).unwrap());
    assert_eq!(got, want);
    let one = Period::new(date!(2026 - 11 - 20), date!(2026 - 11 - 20)).unwrap();
    assert_eq!(day_periods(one).unwrap(), [one]);
}

#[test]
fn a_comparative_column_of_one_day_is_headed_by_that_date_alone() {
    // derived: a one-day column reads its date in the period columns' form (`01-Apr-2025`); a
    // longer one keeps "from to to".
    let fy = FinancialYear::april(2026).unwrap();
    let day = Period::new(date!(2026 - 04 - 10), date!(2026 - 04 - 10)).unwrap();
    let span = Period::new(date!(2026 - 04 - 11), date!(2026 - 04 - 12)).unwrap();
    let params = ReportParams {
        kind: ReportKind::TrialBalance,
        period: Period::new(day.from(), span.to()).unwrap(),
        as_of: span.to(),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Comparative(vec![day, span]),
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    let labels: Vec<String> = expand_columns(&params, fy)
        .unwrap()
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert_eq!(labels, ["10-Apr-2026", "11-Apr-2026 to 12-Apr-2026"]);
}
