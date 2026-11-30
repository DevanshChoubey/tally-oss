//! S26: `ledgerly export analysis ratio-analysis` writes Ratio Analysis as CSV.
//!
//! The ratios themselves are derived in the engine's tests
//! (`ledgerly-reports/tests/s26_ratio_analysis.rs`). This test checks that the command writes the
//! report the API computes for the same period, row for row, and refuses a bad period.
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

#[test]
fn the_csv_is_the_report_the_api_computes() {
    let (dir, file) = company();
    let out = dir.path().join("ratios.csv");
    let run = ledgerly(&[
        "export",
        "analysis",
        "ratio-analysis",
        path(&file),
        "--from",
        "2026-04-01",
        "--to",
        "2026-11-21",
        "--out",
        path(&out),
    ]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let csv = std::fs::read_to_string(&out).unwrap();
    let api = ledgerly_api::Api::open(&file).unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut params =
        default_report_params(ReportKind::Analysis(AnalysisKind::RatioAnalysis), &books).unwrap();
    params.period = Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 21)).unwrap();
    params.as_of = date!(2026 - 11 - 21);
    let api_csv = dir.path().join("api.csv");
    match api
        .export_report(&params, ExportFormat::Csv, &api_csv)
        .unwrap()
    {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    assert_eq!(csv, std::fs::read_to_string(&api_csv).unwrap());
    assert!(csv.contains("Current Ratio"), "{csv}");
    assert!(csv.contains("Explanation"), "{csv}");
}

#[test]
fn a_period_that_ends_before_it_starts_is_refused() {
    let (dir, file) = company();
    let out = dir.path().join("ratios.csv");
    let run = ledgerly(&[
        "export",
        "analysis",
        "ratio-analysis",
        path(&file),
        "--from",
        "2026-11-21",
        "--to",
        "2026-04-01",
        "--out",
        path(&out),
    ]);
    assert_ne!(run.status.code(), Some(0));
    assert!(!out.exists());
}
