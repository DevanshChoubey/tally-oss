//! S110: `ledgerly msme` keeps a supplier's MSME details and a bill's day of acceptance, and
//! `ledgerly export analysis msme-dues` writes the bills judged by them.
//!
//! Provenance: `derived`. The bill is the sample company's KP/2205 (godavari.toml, PB/0124): goods
//! of Rs 40,000.00 and GST of 18% on it, 7,200.00, together 47,200.00, dated 14 October 2026 and
//! paid in full on 18 October 2026. With 3 days agreed in writing the last day to pay is 14 + 3 =
//! 17 October (MSMED Act, 2006, s.15). Accepted on 13 October instead, it is 16 October.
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

fn succeeds(run: &Output) {
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

fn set_kaveri(file: &Path) {
    succeeds(&ledgerly(&[
        "msme",
        "set",
        path(file),
        "--supplier",
        KAVERI,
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
    ]));
}

fn listed(file: &Path) -> String {
    let run = ledgerly(&["msme", "list", path(file)]);
    succeeds(&run);
    String::from_utf8(run.stdout).unwrap()
}

/// The dues of the bills up to the last day of `period`.
fn dues(file: &Path, (from, to): (&str, &str)) -> String {
    let out = file.with_extension("csv");
    succeeds(&ledgerly(&[
        "export",
        "analysis",
        "msme-dues",
        path(file),
        "--from",
        from,
        "--to",
        to,
        "--out",
        path(&out),
    ]));
    std::fs::read_to_string(&out).unwrap()
}

#[test]
fn an_entry_is_listed_as_it_was_set_and_removed_by_its_date() {
    let (_dir, file) = company();
    assert_eq!(listed(&file), "");
    set_kaveri(&file);
    succeeds(&ledgerly(&[
        "msme",
        "set",
        path(&file),
        "--supplier",
        KAVERI,
        "--from",
        "2027-04-01",
        "--class",
        "none",
    ]));
    let first = format!("{KAVERI}\t2026-04-01\tmicro\tUDYAM-KR-00-0000001\tno\t3\n");
    assert_eq!(
        listed(&file),
        format!("{first}{KAVERI}\t2027-04-01\tnone\t-\t-\t-\n")
    );
    let remove = [
        "msme",
        "remove",
        path(&file),
        "--supplier",
        KAVERI,
        "--from",
        "2027-04-01",
    ];
    succeeds(&ledgerly(&remove));
    assert_eq!(listed(&file), first);
    // There is no such entry any more.
    assert_eq!(ledgerly(&remove).status.code(), Some(2));
}

#[test]
fn the_dues_are_judged_by_the_entry_and_the_day_of_acceptance() {
    let (_dir, file) = company();
    set_kaveri(&file);
    // derived: MSMED Act s.15: paid on or before the date agreed in writing, here 3 days from the
    // day of acceptance, which is the day of delivery (s.2(b)) and here the invoice date. 14 October
    // + 3 = 17 October; the bill of 40,000.00 + 18% = 47,200.00 was paid on 18 October.
    let csv = dues(&file, ("2026-10-01", "2026-10-31"));
    assert!(
        csv.contains("2026-10-14,2026-10-14,2026-10-17,47200.00,2026-10-18"),
        "{csv}"
    );
    // The books are locked to 31 October, so the day of acceptance is changed on a later bill:
    // 8 November, 64,000.00 + 18% (11,520.00) = 75,520.00, not paid by 20 November. 8 + 3 = 11.
    let november = ("2026-11-01", "2026-11-20");
    let csv = dues(&file, november);
    assert!(
        csv.contains("2026-11-08,2026-11-08,2026-11-11,75520.00"),
        "{csv}"
    );
    let bill = ["--type", "Purchase", "--number", "PB/0141"];
    let mut accepted = vec!["msme", "accepted", path(&file)];
    accepted.extend(bill);
    accepted.extend(["--on", "2026-11-06"]);
    succeeds(&ledgerly(&accepted));
    // Accepted on 6 November: 6 + 3 = 9.
    let csv = dues(&file, november);
    assert!(
        csv.contains("2026-11-08,2026-11-06,2026-11-09,75520.00"),
        "{csv}"
    );
    // Without --on, the bill was accepted on the invoice date again.
    let mut cleared = vec!["msme", "accepted", path(&file)];
    cleared.extend(bill);
    succeeds(&ledgerly(&cleared));
    let csv = dues(&file, november);
    assert!(csv.contains("2026-11-08,2026-11-08,2026-11-11"), "{csv}");
}

#[test]
fn a_ledger_that_is_not_a_party_is_refused() {
    let (_dir, file) = company();
    let run = ledgerly(&[
        "msme",
        "set",
        path(&file),
        "--supplier",
        "Rent",
        "--from",
        "2026-04-01",
        "--class",
        "small",
    ]);
    assert_eq!(run.status.code(), Some(2));
    assert_eq!(listed(&file), "");
}
