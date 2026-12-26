//! S27: `ledgerly tds deductor` takes the statement contact details, and `ledgerly tds statement`
//! writes the quarterly statement file.
//!
//! Provenance: `derived`, as in `s25_tds_cli`: s.194C firm 2% (35,000.00 -> 700.00), paid by
//! voucher 2 on 5 Sep 2025 with challan 00123 at BSR 0510308. Record layout from Protean's
//! `File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls` (version 7.8,
//! <https://tinpan.proteantech.in/downloads/e-tds/>, read 2026-11-30): CD field 27 the deposit,
//! DD field 33 the section code 94C, field 8 deductee code 2 for a firm (one character:
//! File Validation Utility 9.5, T-FV-4056, 2026-12-25).
//!
//! Seen failing: before `tds statement` and the contact flags existed (clap refused them).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command, Output};

use ledgerly_core::{Pan, StateCode};
use ledgerly_model::Address;
use s25_tds_fixture::*;
use time::macros::date;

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

fn paid() -> (tempfile::TempDir, String) {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    let (dir, mut api) = tds_file_with(&c, &deductor());
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    stdout(&ledgerly(&[
        "tds",
        "pay",
        &file,
        "--tax",
        "tds",
        "--from",
        "2025-08-01",
        "--to",
        "2025-08-31",
        "--bank",
        "State Bank",
        "--mode",
        "neft",
        "--date",
        "2025-09-05",
    ]));
    stdout(&ledgerly(&[
        "tds",
        "challan",
        &file,
        "--payment",
        "2",
        "--bsr",
        "0510308",
        "--challan",
        "00123",
        "--challan-date",
        "2025-09-05",
    ]));
    (dir, file)
}

#[test]
fn contact_details_are_kept_and_the_statement_file_is_written() {
    let (dir, file) = paid();
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--branch",
        "Pune works",
        "--email",
        "accounts@fictional.example",
        "--responsible-pan",
        "ABCPK1234D",
        "--responsible-address",
        "7 Lake View",
        "--responsible-state",
        "27",
        "--responsible-pin",
        "411001",
        "--responsible-email",
        "asha@fictional.example",
        "--responsible-mobile",
        "9800000001",
    ]));
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("TAN\tPNEF12345C"), "{shown}");
    assert!(shown.contains("branch\tPune works"), "{shown}");
    assert!(shown.contains("responsible state\tMaharashtra"), "{shown}");

    let out = dir.path().join("q2.txt");
    let printed = stdout(&ledgerly(&[
        "tds",
        "statement",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "2",
        "--address-changed",
        "no",
        "--responsible-address-changed",
        "no",
        "--earlier-regular",
        "no",
        "--date",
        "2025-10-15",
        "--out",
        out.to_str().unwrap(),
    ]));
    assert!(printed.contains("form\tForm 26Q"), "{printed}");
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.split("\r\n").collect();
    assert_eq!(lines.len(), 5, "four records and the final CR LF");
    assert!(lines[0].starts_with("1^FH^NS1^R^15102025^1^D^PNEF12345C^1^Ledgerly"));
    let cd: Vec<&str> = lines[2].split('^').collect();
    let dd: Vec<&str> = lines[3].split('^').collect();
    // Deductee code "2" (was "02" until round s111; the utility FVU 9.5 refuses it, T-FV-4056).
    assert_eq!((cd[26], dd[7], dd[32]), ("700.00", "2", "94C"));
}

#[test]
fn a_statement_without_the_contact_details_is_refused() {
    let (dir, file) = paid();
    let out = dir.path().join("q2.txt");
    let o = ledgerly(&[
        "tds",
        "statement",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "2",
        "--address-changed",
        "no",
        "--responsible-address-changed",
        "no",
        "--earlier-regular",
        "no",
        "--date",
        "2025-10-15",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("responsible person's state"), "{err}");
    assert!(!out.exists());
}
