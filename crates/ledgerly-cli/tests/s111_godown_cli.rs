//! Round s111: `ledgerly godown`: which GSTIN the stock in a godown is under.
//!
//! Provenance: `derived`: the lines are what was recorded one command before. CGST Act s.25(4),
//! read 2026-12-25. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use s23_fixture::{COMPANY, company_file, gstin_of};

fn godown(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .arg("godown")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn a_godown_is_recorded_under_a_gstin_and_listed() {
    let (dir, api) = company_file();
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let file = file.to_str().unwrap();
    let ka = gstin_of(COMPANY).to_string();
    let set = |answer: &[&str]| {
        let mut args = vec!["set", file, "--name", "main location"];
        args.extend(answer);
        godown(&args)
    };
    assert_eq!(
        stdout(&godown(&["list", file])),
        "Main Location\tnot said\n"
    );
    let under = format!("Main Location\t{ka}\n");
    assert_eq!(stdout(&set(&["--gstin", &ka])), under);
    assert_eq!(stdout(&godown(&["list", file])), under);
    // The company's one GSTIN is Karnataka's (29), so a godown there says which GSTIN.
    let refused = set(&["--state-without-gstin", "29"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains(&ka));
    assert_eq!(
        stdout(&set(&["--state-without-gstin", "27"])),
        "Main Location\tMaharashtra without a GSTIN\n"
    );
    assert_eq!(
        stdout(&set(&["--third-party"])),
        "Main Location\tthird party\n"
    );
    assert_eq!(stdout(&set(&["--clear"])), "Main Location\tnot said\n");
}
