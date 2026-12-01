//! S27: a deductee's answers for a sum to a party outside India through `tds ledger
//! --non-resident-income --treaty-claimed --within-surcharge-threshold`, listed by `tds ledgers`,
//! used by the s.195 working and printed by `tds working`.
//!
//! Provenance: `derived` from Part II of the First Schedule to the Finance Act 2025, read
//! 2026-12-01 on incometaxindia.gov.in (cited in `ledgerly-tds/tests/s27_non_resident.rs`): a
//! firm, "the whole of the other income" 30%, surcharge nil within one crore rupees, cess 4% of
//! tax and surcharge: 1,00,000 x 30% = 30,000.00; cess 1,200.00; deducted 31,200.00.
//!
//! Break-checked (written with the flags, so not seen failing first): with `--treaty-claimed` not
//! applied to the stored answers, the listing assertion failed; with the role check off,
//! the expense-ledger refusal failed; with the working's s.195 lines not printed, the `tds
//! working` assertion failed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command as Process, Output};

use ledgerly_api::{Api, Command};
use ledgerly_core::Outcome;
use s25_tds_fixture::*;
use time::macros::date;

fn tds(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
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
#[allow(
    clippy::too_many_lines,
    reason = "one CLI flow read top to bottom: answer, list, refuse, work"
)]
fn a_deductee_outside_india_is_answered_listed_and_worked_under_s195() {
    let (dir, mut api) = tds_file();
    // Setup: the builder's address is in the United States of America.
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    "United States of America".clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let deductee = [
        "ledger",
        file.as_str(),
        "--tax",
        "tds",
        "--ledger",
        "Shah Builders",
        "--role",
        "deductee",
        "--deductee-type",
        "firm",
    ];
    stdout(&tds(&[
        &deductee[..],
        &[
            "--non-resident-income",
            "other-income",
            "--treaty-claimed",
            "no",
            "--within-surcharge-threshold",
            "yes",
        ],
    ]
    .concat()));
    // A later change of the deductee type keeps the answers.
    stdout(&tds(&deductee));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tds"]));
    for line in [
        "Shah Builders\tnon-resident income\tother_income",
        "Shah Builders\ttreaty claimed\tno",
        "Shah Builders\twithin surcharge threshold\tyes",
    ] {
        assert!(listed.contains(line), "{line:?} in {listed}");
    }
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
        "--treaty-claimed",
        "no",
    ]);
    assert_ne!(expense.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&expense.stderr).contains("--treaty-claimed"),
        "{}",
        String::from_utf8_lossy(&expense.stderr)
    );
    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    drop(api);
    let text = stdout(&tds(&["working", &file, "--tax", "tds", "--voucher", "1"]));
    for line in [
        "section\t195\n",
        "rate\t30",
        "income-tax\t30000.00\n",
        "surcharge\t0.00\n",
        "cess\t1200.00\n",
        "tax\t31200.00\n",
    ] {
        assert!(text.contains(line), "{line:?} in {text}");
    }
}
