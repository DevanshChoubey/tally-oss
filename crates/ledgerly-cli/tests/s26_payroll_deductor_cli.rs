//! S26 cp8: `ledgerly tds deductor` records and shows the deductor's other income tax details
//! (the help's TAN registration number, income tax circle/ward and the person responsible's
//! son/daughter of, <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read
//! 2026-11-30), and giving the main flags again keeps them.
//!
//! Test first: with the flags parsed but not applied, `cargo nextest run -p ledgerly-cli --test
//! s26_payroll_deductor_cli` failed both tests on their assertions, `$TMPDIR/cp8b2-fail-3.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command, Output};

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::DeductorIncomeTax;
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

/// The fixture company with its TDS details recorded (`tds deductor` with the main flags).
fn enabled() -> (tempfile::TempDir, String) {
    let (dir, api) = bare_file();
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    stdout(&ledgerly(&main_flags(&file)));
    (dir, file)
}

fn main_flags(file: &str) -> Vec<&str> {
    vec![
        "tds",
        "deductor",
        file,
        "--tax",
        "tds",
        "--tan",
        "PNEF12345C",
        "--status",
        "not_individual_huf",
        "--office",
        "other",
        "--name",
        "Asha Kulkarni",
        "--designation",
        "Director",
    ]
}

fn stored(dir: &tempfile::TempDir) -> DeductorIncomeTax {
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    api.deductor_details(TaxKind::Tds)
        .unwrap()
        .unwrap()
        .income_tax
}

/// provenance: derived, the flags' values as typed (fictional).
fn typed() -> DeductorIncomeTax {
    DeductorIncomeTax {
        tan_registration: "PNE/2026/0451".to_owned(),
        circle_ward: "Ward 3(1), Pune".to_owned(),
        responsible_parent: "Vasant Kulkarni".to_owned(),
    }
}

#[test]
fn the_income_tax_flags_are_recorded_and_shown() {
    let (dir, file) = enabled();
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan-registration",
        "PNE/2026/0451",
        "--circle-ward",
        "Ward 3(1), Pune",
        "--responsible-parent",
        "Vasant Kulkarni",
    ]));
    assert_eq!(stored(&dir), typed());
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    for line in [
        "TAN registration number\tPNE/2026/0451",
        "income tax circle/ward\tWard 3(1), Pune",
        "responsible son/daughter of\tVasant Kulkarni",
    ] {
        assert!(shown.contains(line), "no \"{line}\" in {shown}");
    }
}

#[test]
fn giving_the_main_flags_again_keeps_the_income_tax_details() {
    let (dir, file) = enabled();
    stdout(&ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan-registration",
        "PNE/2026/0451",
        "--circle-ward",
        "Ward 3(1), Pune",
        "--responsible-parent",
        "Vasant Kulkarni",
    ]));
    stdout(&ledgerly(&main_flags(&file)));
    assert_eq!(stored(&dir), typed());
}
