//! S26: `ledgerly budget` keeps the company's budgets and `ledgerly export budget-variance`
//! writes a budget's variance as CSV.
//!
//! The variance rules are derived in the engine's tests (`ledgerly-reports/tests/s26_budgets.rs`).
//! This test checks that the commands store what they are given, that the CSV is the report the
//! API computes for the same budget and period, and that what cannot be set is refused.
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

fn succeeds(run: &Output) {
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

fn with_plan(file: &Path) {
    succeeds(&ledgerly(&[
        "budget",
        "add",
        path(file),
        "--name",
        "Plan 2026-27",
        "--from",
        "2026-04-01",
        "--to",
        "2027-03-31",
    ]));
    succeeds(&ledgerly(&[
        "budget",
        "set",
        path(file),
        "--budget",
        "Plan 2026-27",
        "--ledger",
        "Rent",
        "--type",
        "nett-transactions",
        "--amount",
        "300000",
        "--side",
        "dr",
    ]));
    succeeds(&ledgerly(&[
        "budget",
        "set",
        path(file),
        "--budget",
        "plan 2026-27",
        "--group",
        "Indirect Expenses",
        "--type",
        "closing-balance",
        "--amount",
        "1250000.50",
        "--side",
        "dr",
    ]));
}

#[test]
fn the_budget_is_listed_as_it_was_set() {
    let (_dir, file) = company();
    with_plan(&file);
    let run = ledgerly(&["budget", "list", path(&file)]);
    succeeds(&run);
    let text = String::from_utf8(run.stdout).unwrap();
    assert_eq!(
        text,
        "Plan 2026-27\tPrimary\t2026-04-01\t2027-03-31\n\
         \tledger\tRent\tOn Nett Transactions\t300000.00\tDr\n\
         \tgroup\tIndirect Expenses\tOn Closing Balance\t1250000.50\tDr\n"
    );
}

#[test]
fn the_csv_is_the_variance_the_api_computes() {
    let (dir, file) = company();
    with_plan(&file);
    let out = dir.path().join("variance.csv");
    succeeds(&ledgerly(&[
        "export",
        "budget-variance",
        path(&file),
        "--budget",
        "Plan 2026-27",
        "--from",
        "2026-04-01",
        "--to",
        "2027-03-31",
        "--out",
        path(&out),
    ]));
    let csv = std::fs::read_to_string(&out).unwrap();
    let api = ledgerly_api::Api::open(&file).unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let kind = ReportKind::Analysis(AnalysisKind::BudgetVariance("Plan 2026-27".to_owned()));
    let mut params = default_report_params(kind, &books).unwrap();
    params.period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    params.as_of = date!(2027 - 03 - 31);
    let api_csv = dir.path().join("api.csv");
    match api
        .export_report(&params, ExportFormat::Csv, &api_csv)
        .unwrap()
    {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    assert_eq!(csv, std::fs::read_to_string(&api_csv).unwrap());
    assert!(csv.contains("Budget Variance"), "{csv}");
    assert!(csv.contains("Rent"), "{csv}");
}

#[test]
fn what_cannot_be_set_is_refused_and_nothing_is_written() {
    let (dir, file) = company();
    with_plan(&file);
    let three_places = ledgerly(&[
        "budget",
        "set",
        path(&file),
        "--budget",
        "Plan 2026-27",
        "--ledger",
        "Rent",
        "--type",
        "closing-balance",
        "--amount",
        "10.005",
        "--side",
        "dr",
    ]);
    assert_ne!(three_places.status.code(), Some(0));
    let no_type = ledgerly(&[
        "budget",
        "set",
        path(&file),
        "--budget",
        "Plan 2026-27",
        "--ledger",
        "Rent",
        "--amount",
        "10",
        "--side",
        "dr",
    ]);
    assert_ne!(no_type.status.code(), Some(0));
    let taken = ledgerly(&[
        "budget",
        "add",
        path(&file),
        "--name",
        "PLAN 2026-27",
        "--from",
        "2026-04-01",
        "--to",
        "2027-03-31",
    ]);
    assert_eq!(taken.status.code(), Some(2));
    let out = dir.path().join("none.csv");
    let unknown = ledgerly(&[
        "export",
        "budget-variance",
        path(&file),
        "--budget",
        "Nothing",
        "--from",
        "2026-04-01",
        "--to",
        "2027-03-31",
        "--out",
        path(&out),
    ]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&unknown.stderr).contains("no budget named Nothing"),
        "{}",
        String::from_utf8_lossy(&unknown.stderr)
    );
    assert!(!out.exists());
    let list = ledgerly(&["budget", "list", path(&file)]);
    assert_eq!(String::from_utf8(list.stdout).unwrap().lines().count(), 3);
}
