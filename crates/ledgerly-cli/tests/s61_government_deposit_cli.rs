//! Round s61: `ledgerly tds deductor --government-challan` records how a Government office
//! deposits the tax (Income-tax Rules 1962 r.30(1) and r.37CA(1); Rules 2026 r.218(1);
//! wm.incometaxindia.gov.in/w/rule-30-7, read 2026-12-08), and the details show it.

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
fn a_government_office_records_how_it_deposits() {
    let (dir, api) = tds_file();
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let show = || stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(!show().contains("government office deposits"));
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
        show().contains("government office deposits\tnot answered"),
        "{}",
        show()
    );
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--government-challan",
        "no",
    ]));
    assert!(
        show().contains("government office deposits\twithout an income-tax challan"),
        "{}",
        show()
    );
}
