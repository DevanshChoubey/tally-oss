//! S26: `ledgerly export analysis cash-flow | funds-flow` write the Cash Flow and the Funds Flow.
//!
//! The figures are derived in the engine's tests (`ledgerly-reports/tests/s26_cash_flow.rs` and
//! `s26_funds_flow.rs`). This test checks that the command writes the report the API computes for
//! the same period, row for row, with the month rows and the columns the help names.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::Output;

use ledgerly_api::{AnalysisKind, ExportFormat, ReportKind, default_report_params};
use ledgerly_core::{Clock, Outcome, Period};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&file, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (dir, file)
}

fn ledgerly(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// Runs the command for `report` and returns its CSV and the API's CSV of the same report.
fn both(report: &str, kind: AnalysisKind) -> (String, String) {
    let (dir, file) = company();
    let out = dir.path().join("cli.csv");
    let run = ledgerly(&[
        "export",
        "analysis",
        report,
        path(&file),
        "--from",
        "2026-04-01",
        "--to",
        "2026-06-30",
        "--out",
        path(&out),
    ]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let api = ledgerly_api::Api::open(&file).unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut params = default_report_params(ReportKind::Analysis(kind), &books).unwrap();
    params.period = Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap();
    params.as_of = date!(2026 - 06 - 30);
    let api_csv = dir.path().join("api.csv");
    match api
        .export_report(&params, ExportFormat::Csv, &api_csv)
        .unwrap()
    {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    (
        std::fs::read_to_string(&out).unwrap(),
        std::fs::read_to_string(&api_csv).unwrap(),
    )
}

#[test]
fn cash_flow_is_written_month_by_month_as_the_api_computes_it() {
    let (cli, api) = both("cash-flow", AnalysisKind::CashFlow);
    assert_eq!(cli, api);
    for word in [
        "Inflow",
        "Outflow",
        "Nett Flow",
        "Apr 2026",
        "May 2026",
        "Jun 2026",
    ] {
        assert!(cli.contains(word), "{word} missing from {cli}");
    }
}

#[test]
fn funds_flow_is_written_month_by_month_as_the_api_computes_it() {
    let (cli, api) = both("funds-flow", AnalysisKind::FundsFlow);
    assert_eq!(cli, api);
    for word in [
        "Opening Balance",
        "Closing Balance",
        "Funds Flow",
        "Jun 2026",
    ] {
        assert!(cli.contains(word), "{word} missing from {cli}");
    }
}
