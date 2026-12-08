//! Round s62: `ledgerly tds deductor` records what the statement file of a Government office
//! adds (its category, State, ministry, PAO and DDO codes and registration numbers, and AIN;
//! Forms 26Q, 27Q and 27EQ batch header fields 54 to 61 and 68, tinpan.proteantech.in file
//! formats read 2026-12-08), and the details show them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command, Output};

use s25_tds_fixture::*;

fn ledgerly(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn a_government_office_records_its_statement_fields() {
    let (dir, api) = tds_file();
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let show = || stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan",
        "PNEF12345C",
        "--status",
        "not_individual_huf",
        "--office",
        "government",
        "--name",
        "Asha Kulkarni",
    ]));
    assert!(
        show().contains("government category\tnot answered"),
        "{}",
        show()
    );
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--government-category",
        "state",
        "--government-state",
        "27",
        "--pao-code",
        "PAO0012",
        "--ain",
        "1000234",
    ]));
    let shown = show();
    for line in [
        "government category\tState Government",
        "government state\tMaharashtra",
        "PAO code\tPAO0012",
        "AIN\t1000234",
        "ministry code\tnot given",
    ] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
    let out = ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--government-state",
        "40",
    ]);
    assert_ne!(out.status.code(), Some(0));
}
