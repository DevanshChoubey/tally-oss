//! S27: the natures of payment added in S27 are set and worked through the `tds` commands, and
//! the company's buyer answer for a financial year (s.194Q) is given with `tds deductor`.
//!
//! Provenance: `derived` from the Acts as cited in `ledgerly-tds/src/pack.rs` (read 2026-11-30 on
//! incometaxindia.gov.in): 1961 s.194Q, 0.1 per cent of the sum exceeding fifty lakh rupees, by
//! a buyer.
//!
//! Seen failing: `a_buyer_year_is_given_and_purchase_of_goods_is_worked` failed with exit 2
//! (unknown argument `--buyer-year`) before the flag existed.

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

#[test]
fn a_buyer_year_is_given_and_purchase_of_goods_is_worked() {
    // provenance: derived — 1961 s.194Q(1): one bill of 60,00,000; the sum exceeding fifty
    // lakh is 10,00,000, x 0.1% = 1,000.00.
    let (dir, api) = tds_file();
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    stdout(&ledgerly(&[
        "tds",
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Professional Fees",
        "--role",
        "expense",
        "--nature",
        "purchase_of_goods",
    ]));
    let set = |answer: &str| {
        stdout(&ledgerly(&[
            "tds",
            "deductor",
            &file,
            "--tax",
            "tds",
            "--buyer-year",
            "2025",
            "--buyer",
            answer,
        ]))
    };
    set("yes");
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("buyer 2025-26\tyes"), "{shown}");

    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 6_000_000),
    );
    post(&mut api, v);
    drop(api);
    let text = stdout(&ledgerly(&[
        "tds",
        "working",
        &file,
        "--tax",
        "tds",
        "--voucher",
        "1",
    ]));
    assert!(text.contains("nature\tpurchase_of_goods"), "{text}");
    assert!(text.contains("section\t194Q"), "{text}");
    assert!(text.contains("tax\t1000.00"), "{text}");

    set("no");
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("buyer 2025-26\tno"), "{shown}");
    // An answer that is neither yes nor no is refused.
    let bad = ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--buyer-year",
        "2025",
        "--buyer",
        "maybe",
    ]);
    assert_eq!(bad.status.code(), Some(2));
}

/// Written after `--bank` and `--age` were built; checked by breaking them (the stored bank
/// answer not updated, the age not read): it failed, and passes with the code restored.
#[test]
#[allow(clippy::too_many_lines, reason = "one walk through the commands")]
fn a_bank_answer_and_a_date_of_birth_set_the_senior_citizen_limit() {
    // provenance: derived — 1961 s.194A(3)(i)(a) from 1-4-2025: a bank paying a senior citizen
    // deducts above Rs 1,00,000; 80,000 to a payee born 1950 is below it (the API tests cover
    // the refusal without a recorded age).
    let (dir, api) = tds_file();
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let tds = |args: &[&str]| {
        let mut all = vec!["tds"];
        all.extend_from_slice(args);
        ledgerly(&all)
    };
    stdout(&tds(&[
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Professional Fees",
        "--role",
        "expense",
        "--nature",
        "interest",
    ]));
    stdout(&tds(&["deductor", &file, "--tax", "tds", "--bank", "yes"]));
    let shown = stdout(&tds(&["deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("bank\tyes"), "{shown}");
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
        "individual_huf",
    ]));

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
        "individual_huf",
        "--age",
        "1950-06-15",
    ]));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tds"]));
    assert!(
        listed.contains("Shah Builders\tborn\t1950-06-15"),
        "{listed}"
    );
    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    // The working is stored when the bill is entered.
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 80_000),
    );
    post(&mut api, v);
    drop(api);
    let working = || tds(&["working", &file, "--tax", "tds", "--voucher", "1"]);
    let text = stdout(&working());
    assert!(text.contains("section\t194A"), "{text}");
    assert!(text.contains("below"), "{text}");

    // A bad age, and an age on a role other than deductee, are refused.
    for args in [
        &[
            "--role",
            "deductee",
            "--deductee-type",
            "individual_huf",
            "--age",
            "sixty",
        ][..],
        &[
            "--role",
            "expense",
            "--nature",
            "interest",
            "--age",
            "1950-06-15",
        ][..],
    ] {
        let mut all = vec!["ledger", &file, "--tax", "tds", "--ledger", "Shah Builders"];
        all.extend_from_slice(args);
        assert_ne!(tds(&all).status.code(), Some(0), "{args:?}");
    }
}
