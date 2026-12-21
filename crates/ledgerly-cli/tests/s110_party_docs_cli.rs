//! S110: `ledgerly party-docs` writes one PDF a party and names every party it skipped.
//!
//! Provenance: derived from the sample company. Patil Hardware Stores has one bill, SI/0350 of 28
//! Aug 2026, with 30 credit days, so it is due on 27 Sep 2026 and overdue on 15 Oct 2026. "Cash
//! sale (unregistered)" keeps no bills.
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
    std::fs::create_dir(dir.path().join("out")).unwrap();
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

fn printed(out: &Output, code: i32) -> String {
    let errors = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(code), "{errors}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn a_reminder_is_written_and_a_skipped_party_is_named_with_the_reason() {
    let (dir, file) = company();
    let folder = dir.path().join("out");
    let out = ledgerly(&[
        "party-docs",
        "reminder",
        path(&file),
        "--as-of",
        "2026-10-15",
        "--party",
        "patil hardware stores",
        "--party",
        "Cash sale (unregistered)",
        "--out-dir",
        path(&folder),
    ]);
    let pdf = folder.join("Payment reminder - Patil Hardware Stores - 2026-10-15.pdf");
    let expected = format!(
        "written\tPatil Hardware Stores\t{}\n\
         skipped\tCash sale (unregistered)\tbill-by-bill details are off for it, so no bill has a \
         due date\n1 written, 1 skipped\n",
        pdf.display()
    );
    assert_eq!(printed(&out, 0), expected);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn an_unknown_party_or_folder_writes_nothing() {
    let (dir, file) = company();
    let folder = dir.path().join("out");
    let missing = dir.path().join("none");
    for (party, into) in [("Nobody", &folder), ("Patil Hardware Stores", &missing)] {
        let out = ledgerly(&[
            "party-docs",
            "confirmation",
            path(&file),
            "--as-of",
            "2026-10-15",
            "--party",
            party,
            "--out-dir",
            path(into),
        ]);
        assert_eq!(printed(&out, 2), "");
    }
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    assert!(!missing.exists());
}

#[test]
fn a_wording_is_set_shown_and_cleared() {
    let (dir, file) = company();
    let words = dir.path().join("words.json");
    std::fs::write(&words, r#"{"before":"Hello {party}","after":""}"#).unwrap();
    let show = || {
        let out = ledgerly(&["party-docs", "wording", "show", path(&file), "statement"]);
        printed(&out, 0)
    };
    let standard = show();
    let set = ledgerly(&[
        "party-docs",
        "wording",
        "set",
        path(&file),
        "statement",
        "--from-file",
        path(&words),
    ]);
    assert_eq!(printed(&set, 0), "");
    assert!(show().contains("Hello {party}"));
    let clear = ledgerly(&["party-docs", "wording", "clear", path(&file), "statement"]);
    assert_eq!(printed(&clear, 0), "");
    assert_eq!(show(), standard);
}
