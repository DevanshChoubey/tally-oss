//! Round s111: `ledgerly interest` keeps a ledger's interest settings and `ledgerly export
//! analysis interest` and `ledger-interest` write the interest worked out from them.
//!
//! Provenance: `derived`. The sample company (godavari.toml) owes Kaveri Packaging 2,14,300.00 on
//! bill KP/2198 of 28 September 2026 and 47,200.00 on KP/2205 of 14 October, paid on 18 October.
//! At 36.5% for a 365-day year a day's interest is 1/1000 of the bill. From 1 to 18 October
//! KP/2198 bears 18 days at 214.30: 3,857.40. KP/2205 bears 15 to 18 October, 4 days at 47.20:
//! 188.80. Together 4,046.20.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::Output;

use ledgerly_core::Clock;
use time::OffsetDateTime;

const KAVERI: &str = "Kaveri Packaging Pvt Ltd";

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

fn output(args: &[&str]) -> String {
    let run = ledgerly(args);
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{errors}");
    String::from_utf8(run.stdout).unwrap()
}

/// The CSV of `report` for 1 to 18 October 2026, its amounts without grouping commas.
fn export(file: &Path, report: &[&str]) -> String {
    let out = file.with_extension("csv");
    let mut args = vec!["export", "analysis"];
    args.extend(report);
    args.extend([path(file), "--from", "2026-10-01", "--to", "2026-10-18"]);
    args.extend(["--out", path(&out)]);
    output(&args);
    std::fs::read_to_string(&out).unwrap().replace(',', "")
}

#[test]
fn the_settings_are_listed_worked_out_and_removed() {
    let (_dir, file) = company();
    let list = ["interest", "list", path(&file)];
    assert_eq!(output(&list), "");
    output(&[
        "interest",
        "set",
        path(&file),
        "--ledger",
        KAVERI,
        "--bill-by-bill",
        "--rate",
        "36.5:365-day-year",
        "--round",
        "normal",
        "--round-to",
        "0.01",
    ]);
    assert_eq!(
        output(&list),
        format!("{KAVERI}\tbill by bill\tall\tno\tno\t36.5:365-day-year\tnormal to 0.01\t-\n")
    );
    assert!(export(&file, &["interest"]).contains("4046.20"));
    let workings = export(&file, &["ledger-interest", "--ledger", KAVERI]);
    for (bill, interest) in [("KP/2198", "3857.40"), ("KP/2205", "188.80")] {
        assert!(
            workings
                .lines()
                .any(|l| l.contains(bill) && l.contains(interest)),
            "{workings}"
        );
    }
    output(&["interest", "remove", path(&file), "--ledger", KAVERI]);
    assert_eq!(output(&list), "");
}

#[test]
fn a_rate_that_cannot_be_read_is_refused() {
    let (_dir, file) = company();
    for rate in ["18", "18:year", "x:365-day-year", "18:365-day-year:soon"] {
        let run = ledgerly(&[
            "interest",
            "set",
            path(&file),
            "--ledger",
            KAVERI,
            "--rate",
            rate,
        ]);
        assert_ne!(run.status.code(), Some(0), "{rate}");
    }
}
