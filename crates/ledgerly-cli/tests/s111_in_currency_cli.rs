//! Round s111: `ledgerly export analysis trial-balance-in-currency` writes the statement in the
//! currency and at the rate asked for.
//!
//! Provenance: `derived`. At 1 rupee for one the figures are the rupee figures, so every row is
//! the Trial Balance's own; a report that is not such a statement takes no currency.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::process::Output;

use ledgerly_core::Clock;
use time::OffsetDateTime;

fn export(file: &Path, out: &Path, report: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(["export", "analysis"])
        .args(report)
        .arg(file)
        .args(["--from", "2026-04-01", "--to", "2026-11-20", "--out"])
        .arg(out)
        .output()
        .unwrap()
}

#[test]
fn a_statement_needs_its_currency_and_rate_and_no_other_report_takes_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("forex.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::forex::create_with_forex(&file, clock).unwrap());
    let out = dir.path().join("tb.csv");
    let run = export(
        &file,
        &out,
        &[
            "trial-balance-in-currency",
            "--currency",
            "USD",
            "--rate",
            "1",
        ],
    );
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{errors}");
    let csv = std::fs::read_to_string(&out).unwrap();
    // The groups are in it, and so are the rate and the currency.
    assert!(csv.contains("Current Assets"), "{csv}");
    assert!(csv.contains("converted at 1 for one"), "{csv}");

    for wrong in [
        &["trial-balance-in-currency"][..],
        &["cash-flow", "--currency", "USD", "--rate", "1"][..],
        &[
            "trial-balance-in-currency",
            "--currency",
            "XYZ",
            "--rate",
            "1",
        ][..],
    ] {
        assert_ne!(
            export(&file, &out, wrong).status.code(),
            Some(0),
            "{wrong:?}"
        );
    }
}
