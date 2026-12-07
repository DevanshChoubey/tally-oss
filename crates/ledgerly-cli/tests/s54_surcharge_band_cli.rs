//! Round s54: `tds ledger --surcharge-band` records the band of a non-resident's year's sums past
//! the first surcharge threshold, and `tds ledgers` lists it (the engine's rates are tested in
//! `ledgerly-tds/tests/s54_surcharge_band.rs`, from Part II of the Finance Acts, read 2026-12-08).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::Outcome;
use s25_tds_fixture::*;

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
fn the_surcharge_band_is_recorded_and_listed() {
    let (dir, mut api) = tds_file();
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
    stdout(&tds(&[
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
        "--within-surcharge-threshold",
        "no",
        "--surcharge-band",
        "1cr-2cr",
    ]));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tds"]));
    for line in [
        "Shah Builders\twithin surcharge threshold\tno",
        "Shah Builders\tsurcharge band\t1cr-2cr",
    ] {
        assert!(listed.contains(line), "{line:?} in {listed}");
    }
}
