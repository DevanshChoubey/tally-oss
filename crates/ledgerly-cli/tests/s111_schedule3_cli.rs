//! Round s111: `ledgerly schedule3` keeps the Schedule III heads, and the two exports write what
//! has none until everything has one.
//!
//! Provenance: `derived`. The heads are the ones chosen here; the groups are the sample company's
//! (godavari.toml).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::Output;

use ledgerly_core::Clock;
use time::OffsetDateTime;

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

fn set(file: &Path, args: &[&str]) -> Option<i32> {
    let mut all = vec!["schedule3", "set", path(file)];
    all.extend(args);
    ledgerly(&all).status.code()
}

fn listed(file: &Path) -> String {
    let run = ledgerly(&["schedule3", "list", path(file)]);
    assert_eq!(run.status.code(), Some(0));
    String::from_utf8(run.stdout).unwrap()
}

#[test]
fn a_head_is_set_listed_and_taken_back() {
    let (_dir, file) = company();
    assert_eq!(listed(&file), "");
    let group = ["--group", "Capital Account"];
    assert_eq!(
        set(&file, &[&group[..], &["--head", "share-capital"]].concat()),
        Some(0)
    );
    assert_eq!(
        listed(&file),
        "group\tCapital Account\t-\tshare-capital\t-\n"
    );
    // A line of the other statement is refused and changes nothing.
    assert_eq!(
        set(&file, &[&group[..], &["--head", "other-income"]].concat()),
        Some(2)
    );
    assert_eq!(
        listed(&file),
        "group\tCapital Account\t-\tshare-capital\t-\n"
    );
    assert_eq!(set(&file, &group), Some(0));
    assert_eq!(listed(&file), "");
}

#[test]
fn an_export_with_balances_unmapped_lists_them_and_does_not_succeed() {
    let (_dir, file) = company();
    for report in ["schedule3-balance-sheet", "schedule3-profit-and-loss"] {
        let out = file.with_extension("csv");
        let run = ledgerly(&[
            "export",
            report,
            path(&file),
            "--from",
            "2026-04-01",
            "--to",
            "2026-11-20",
            "--out",
            path(&out),
        ]);
        let said = String::from_utf8_lossy(&run.stderr).into_owned();
        assert_eq!(run.status.code(), Some(3), "{said}");
        assert!(said.contains("Schedule III statement"), "{said}");
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("Unmapped: no Schedule III head chosen"));
        assert!(!text.contains("TOTAL") && !text.contains("XV."), "{text}");
    }
}
