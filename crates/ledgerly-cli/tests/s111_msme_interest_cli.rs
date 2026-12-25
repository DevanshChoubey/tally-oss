//! S111: `ledgerly msme bank-rate` keeps the bank rate the user enters, and
//! `ledgerly export analysis msme-interest` works the interest of MSMED Act s.16 out from it.
//!
//! Provenance: `derived`. The bill is the sample company's KP/2205 (godavari.toml, PB/0124) of
//! Rs 47,200.00, dated 14 October 2026 and paid on 18 October, as `s110_msme_cli.rs` has it. With 3
//! days agreed the last day to pay is 17 October, so it was paid on the first day of interest: no
//! whole month and one day. The bill of 8 November of 75,520.00 was to be paid by 11 November; on
//! 20 November it is still unpaid, 12 to 20 November being 9 days. The bank rate is ours.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::process::Output;

use ledgerly_core::Clock;
use time::OffsetDateTime;

fn ledgerly(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn succeeds(args: &[&str]) -> String {
    let run = ledgerly(args);
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(0), "{said}");
    String::from_utf8(run.stdout).unwrap()
}

fn rate(file: &str, from: &str, percent: Option<&str>) -> Output {
    let mut args = vec!["msme", "bank-rate", file, "--from", from];
    args.extend(percent.iter().flat_map(|p| ["--percent", p]));
    ledgerly(&args)
}

fn interest(file: &str, out: &Path) -> String {
    let csv = out.to_str().unwrap();
    succeeds(&[
        "export",
        "analysis",
        "msme-interest",
        file,
        "--from",
        "2026-10-01",
        "--to",
        "2026-11-20",
        "--out",
        csv,
    ]);
    std::fs::read_to_string(out).unwrap()
}

#[test]
fn a_bank_rate_is_kept_replaced_and_taken_away() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let file = path.to_str().unwrap();
    let list = || succeeds(&["msme", "bank-rates", file]);
    assert_eq!(list(), "");
    assert_eq!(
        rate(file, "2026-04-01", Some("5.75")).status.code(),
        Some(0)
    );
    assert_eq!(rate(file, "2026-04-01", Some("5.5")).status.code(), Some(0));
    assert_eq!(list(), "2026-04-01\t5.5\n");
    assert_eq!(rate(file, "2026-04-01", Some("0")).status.code(), Some(2));
    assert_eq!(rate(file, "2026-04-01", None).status.code(), Some(0));
    assert_eq!(rate(file, "2026-04-01", None).status.code(), Some(2));
    assert_eq!(list(), "");
}

#[test]
fn the_interest_report_lists_what_was_late() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let file = path.to_str().unwrap();
    succeeds(&[
        "msme",
        "set",
        file,
        "--supplier",
        "Kaveri Packaging Pvt Ltd",
        "--from",
        "2026-04-01",
        "--class",
        "micro",
        "--udyam",
        "udyam-kr-00-0000001",
        "--trader",
        "no",
        "--agreed-days",
        "3",
    ]);
    let csv = interest(file, &dir.path().join("interest.csv"));
    assert!(
        csv.contains("2026-10-18,2026-10-18,47200.00,0,0.00,1"),
        "{csv}"
    );
    assert!(csv.contains("2026-11-12,,75520.00,0,0.00,9"), "{csv}");
}
