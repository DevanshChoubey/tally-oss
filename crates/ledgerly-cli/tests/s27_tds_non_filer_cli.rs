//! S27: a deductee's s.206AB answer for a financial year through `tds ledger --non-filer-year
//! --non-filer`, listed by `tds ledgers` and used by the working.
//!
//! Provenance: `derived` from s.206AB of the Income-tax Act 1961 as amended by the Finance Act
//! 2024 (No. 2), incometaxindia.gov.in/income-tax-act, read 2026-12-01 (cited in
//! `ledgerly-tds/tests/s27_non_filer.rs`): the higher of twice the rate or five per cent.
//!
//! Seen failing: the test failed with a refusal of `--non-filer` on a deductee ("for a TCS
//! buyer") before the flags were taken for a deductee, and then on `tds working` printing the
//! basis as "s.206CCA non-filer" for a TDS working.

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
use ledgerly_core::{Decimal, Outcome};
use s25_tds_fixture::*;
use time::macros::date;

fn tds(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .arg("tds")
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
fn a_specified_deductee_is_deducted_at_five_per_cent() {
    // provenance: derived — s.194C 2% for a firm; s.206AB: the higher of 4% or 5%: 5%;
    // 1,00,000 x 5% = 5,000.00.
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    let (dir, api) = tds_file_with(&company, &deductor());
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    stdout(&tds(&[
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Shah Builders",
        "--role",
        "deductee",
        "--deductee-type",
        "firm",
        "--non-filer-year",
        "2024",
        "--non-filer",
        "yes",
    ]));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tds"]));
    assert!(
        listed.contains("Shah Builders\tnon-filer 2024-25\tyes"),
        "{listed}"
    );
    // Not on an expense ledger.
    let expense = tds(&[
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Contract Charges",
        "--role",
        "expense",
        "--nature",
        "contractor",
        "--non-filer-year",
        "2024",
        "--non-filer",
        "yes",
    ]);
    assert_ne!(expense.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&expense.stderr).contains("--non-filer"),
        "{}",
        String::from_utf8_lossy(&expense.stderr)
    );
    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let Outcome::Value(Some(w)) = api
        .tds_working(&journal(
            1,
            date!(2024 - 08 - 01),
            CONTRACT,
            BUILDER,
            100_000,
        ))
        .unwrap()
    else {
        panic!("expected a working");
    };
    assert_eq!((w.rate.0, w.total_tax), (Decimal::from(5), rs(5_000)));
    // The stored working names s.206AB, not the TCS section.
    let v = applied(
        &api,
        journal(1, date!(2024 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    drop(api);
    let text = stdout(&tds(&["working", &file, "--tax", "tds", "--voucher", "1"]));
    assert!(text.contains("rate basis\ts.206AB non-filer"), "{text}");
}
