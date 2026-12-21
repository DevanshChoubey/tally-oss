//! Round s110: `ledgerly export analysis credit-limits` lists the parties past their limit.
//!
//! Provenance: `derived`. The sample's customer Shree Ganesh Traders gets a limit of 0 and is
//! listed because it owes money; with no limit set the report has no party. The figures are worked
//! in `ledgerly-api/tests/s110_credit_limits.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, Paise};
use ledgerly_model::CreditTerms;
use time::OffsetDateTime;

/// The report of `file` as CSV.
fn report(dir: &Path, file: &Path) -> String {
    let out = dir.join("credit.csv");
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(["export", "analysis", "credit-limits"])
        .arg(file)
        .args(["--from", "2026-04-01", "--to", "2026-11-21"])
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    std::fs::read_to_string(&out).unwrap()
}

#[test]
fn a_party_past_its_limit_is_in_the_file() {
    const PARTY: &str = "Shree Ganesh Traders";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&file, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    assert!(!report(dir.path(), &file).contains(PARTY));
    let Outcome::Value(rows) = api.credit_terms().unwrap() else {
        panic!("the terms are read")
    };
    let ledger = rows.iter().find(|r| r.party == PARTY).unwrap().terms.ledger;
    let terms = CreditTerms {
        ledger,
        limit: Some(Paise::ZERO),
        check_overdue: false,
    };
    let saved = api.execute(Command::SetCreditTerms(vec![terms])).unwrap();
    assert!(matches!(saved, Outcome::Value(_)));
    drop::<Api>(api);
    assert!(report(dir.path(), &file).contains(PARTY));
}
