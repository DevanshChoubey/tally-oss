//! S26 (in the CLI crate, which has the sample company): the API runs the Cash Flow and the Funds Flow over the sample company, and a month's
//! summary agrees with the month it was opened from.
//!
//! Provenance: `derived`, from the identities the help pages state rather than from figures:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/funds-flow-report-tally/`:
//!   a month's Funds Flow is the movement of working capital, and its summary shows the sources
//!   and applications behind it, so the summary's Funds Flow line equals the month's figure.
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/`:
//!   a month of the Cash Flow drills to its Cash Flow Summary, so the summary's totals are the
//!   month's inflow, outflow and nett flow.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{
    AnalysisKind, Cell, DrillKey, Report, ReportKind, ReportParams, ReportRow,
    analysis_drill_params, default_report_params,
};
use ledgerly_core::{Clock, Outcome, Period};
use time::OffsetDateTime;
use time::macros::date;

fn sample() -> (tempfile::TempDir, ledgerly_api::Api) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&file, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let api = ledgerly_api::Api::open(&file).unwrap();
    (dir, api)
}

fn ok(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// The parameters of the summary a month row opens.
fn opened(monthly: &Report, month: &ReportRow) -> ReportParams {
    match &month.key {
        Some(DrillKey::Analysis(drill)) => analysis_drill_params(*drill, &monthly.params),
        other => panic!("{} opens {other:?}", month.label),
    }
}

fn params(api: &ledgerly_api::Api, kind: AnalysisKind) -> ReportParams {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut p = default_report_params(ReportKind::Analysis(kind), &books).unwrap();
    p.period = Period::new(date!(2026 - 04 - 01), date!(2026 - 09 - 30)).unwrap();
    p.as_of = date!(2026 - 09 - 30);
    p
}

#[test]
fn each_month_of_the_cash_flow_opens_a_summary_with_the_same_totals() {
    let (_dir, api) = sample();
    let monthly = ok(api.report(&params(&api, AnalysisKind::CashFlow)).unwrap());
    assert_eq!(monthly.rows.len(), 6);
    let mut moved = false;
    for month in &monthly.rows {
        let summary = ok(api.report(&opened(&monthly, month)).unwrap());
        assert_eq!(summary.totals, month.cells, "{}", month.label);
        moved |= month.cells[0] != Cell::Signed(ledgerly_core::Paise::ZERO);
    }
    assert!(moved, "the sample company has cash coming in");
}

#[test]
fn each_month_of_the_funds_flow_opens_a_summary_that_explains_its_movement() {
    let (_dir, api) = sample();
    let monthly = ok(api.report(&params(&api, AnalysisKind::FundsFlow)).unwrap());
    assert_eq!(monthly.rows.len(), 6);
    let mut explained = 0;
    for month in &monthly.rows {
        // The month's Nett Profit comes from the Profit & Loss A/c of that month, which refuses a
        // month after the first while the sample's stock sits in a Stock-in-Hand ledger (its
        // balance states the stock on the books' first day only). The summary then refuses too,
        // naming the statement, rather than show sources and applications without the profit.
        let summary = match api.report(&opened(&monthly, month)).unwrap() {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => {
                assert!(
                    u.what.starts_with("profit and loss"),
                    "{}: {u:?}",
                    month.label
                );
                continue;
            }
        };
        explained += 1;
        let flow_line = summary
            .rows
            .iter()
            .find(|r| r.label == "Funds Flow")
            .unwrap();
        // The month's Funds Flow is blank for no movement, a signed figure otherwise.
        let expected = match &month.cells[2] {
            Cell::Empty => Cell::Signed(ledgerly_core::Paise::ZERO),
            other @ (Cell::Amount(_)
            | Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Provisional { .. }
            | Cell::Unsupported(_)) => other.clone(),
        };
        assert_eq!(flow_line.cells[0], expected, "{}", month.label);
    }
    // April starts on the books' first day, so its profit, and its summary, can be had.
    assert!(explained >= 1, "no month's summary could be drawn");
}
