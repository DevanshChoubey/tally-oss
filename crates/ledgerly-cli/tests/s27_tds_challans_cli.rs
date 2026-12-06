//! S27: `ledgerly tds challans` lists the stat payments for challan reconciliation (pending ones,
//! or all with `--all`), and `ledgerly tds challan` takes the cheque or demand draft as well.
//!
//! The product's Challan Reconciliation report (help.tallysolutions.com/tds-outstanding-challan/,
//! read 2026-11-30): "Press F8 (Show All) to show all or pending challan"; the details are BSR
//! Code, Challan No., Challan Date, Cheque/DD No. and Cheque/DD Date.
//!
//! Provenance: `derived`, as in `s25_tds_cli`: s.194C firm 2% (35,000.00 -> 700.00), paid by
//! voucher 2 on 5 Sep 2025.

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

/// The fixture company with the August contract bill (700.00 deducted) paid by voucher 2 on
/// 5 Sep 2025, with no challan details.
fn paid_august() -> (tempfile::TempDir, String) {
    let (dir, mut api) = tds_file();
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
    (dir, file)
}

#[test]
fn pending_challans_are_listed_until_reconciled() {
    let (_dir, file) = paid_august();
    let listed = stdout(&ledgerly(&["tds", "challans", &file, "--tax", "tds"]));
    assert!(
        listed.contains(
            "payment\tdate\tamount\tBSR code\tchallan\tchallan date\tcheque/DD\tcheque/DD date"
        ),
        "{listed}"
    );
    assert!(
        listed.contains("2\t2025-09-05\t700.00\t-\t-\t-\t-\t-"),
        "{listed}"
    );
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
        "--cheque",
        "000012",
        "--cheque-date",
        "2025-09-04",
    ]));
    let pending = stdout(&ledgerly(&["tds", "challans", &file, "--tax", "tds"]));
    assert!(!pending.contains("2025-09-05\t700.00"), "{pending}");
    let all = stdout(&ledgerly(&[
        "tds", "challans", &file, "--tax", "tds", "--all",
    ]));
    assert!(
        all.contains("2\t2025-09-05\t700.00\t0510308\t00123\t2025-09-05\t000012\t2025-09-04"),
        "{all}"
    );
}

#[test]
fn a_cheque_number_without_its_date_is_refused() {
    let (_dir, file) = paid_august();
    let out = ledgerly(&[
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
        "--cheque",
        "000012",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported"));
}
