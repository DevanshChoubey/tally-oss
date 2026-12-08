//! Round s29 (UX review F-08, F-10, F-23): `ledgerly voucher show`, `cancel`, `delete` and
//! `check`.
//!
//! Provenance: the figures are `derived`. What `show` prints is what the API reports for the
//! same voucher (`Api::saved_voucher`), which `crates/ledgerly-api/tests/s29_save_feedback.rs`
//! derives; a cancelled voucher keeps its number and has amount zero (the day book help page,
//! read 2026-12-01: "the voucher number gets retained"; spec section 5); the check's totals are
//! the sums of the lines this test writes.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::Output;

use ledgerly_api::Api;
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherStatus};
use time::OffsetDateTime;

fn company() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&file, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (dir, file)
}

fn ledgerly(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn stdout(run: &Output) -> String {
    String::from_utf8_lossy(&run.stdout).into_owned()
}

/// The value of the tab-separated line `key` of `text`.
fn field<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('\t')))
        .unwrap_or_else(|| panic!("no {key} line in {text}"))
}

/// A regular payment of the sample company with lines, dated after the sample's lock date (a
/// locked voucher can be neither cancelled nor deleted), and its type's name.
fn a_payment(file: &Path) -> (Voucher, String) {
    let api = Api::open(file).unwrap();
    let lock = api.lock_date();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("sample books not computed")
    };
    let v = books
        .vouchers
        .values()
        .find(|v| {
            v.status == VoucherStatus::Regular
                && lock.is_none_or(|l| v.date > l)
                && !v.ledger_lines.is_empty()
                && v.number.is_some()
                && books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Payment
        })
        .unwrap()
        .clone();
    let name = books.masters.voucher_types[&v.type_id].name.clone();
    (v, name)
}

#[test]
fn show_prints_what_the_api_reports() {
    let (_dir, file) = company();
    let (v, type_name) = a_payment(&file);
    let saved = Api::open(&file)
        .unwrap()
        .saved_voucher(v.id)
        .unwrap()
        .value()
        .unwrap();
    let run = ledgerly(&["voucher", "show", path(&file), "--id", &v.id.0.to_string()]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = stdout(&run);
    assert_eq!(field(&out, "type"), type_name);
    assert_eq!(field(&out, "number"), v.number.as_deref().unwrap());
    let Outcome::Value(amount) = saved.amount else {
        panic!("a payment has an amount")
    };
    assert_eq!(field(&out, "amount"), format!("{:.2}", amount.to_rupees()));
    assert_eq!(field(&out, "cancel"), "open");
}

#[test]
fn cancel_by_type_and_number_keeps_the_number_and_zeroes_the_amount() {
    let (_dir, file) = company();
    let (v, type_name) = a_payment(&file);
    let number = v.number.as_deref().unwrap().to_owned();
    let run = ledgerly(&[
        "voucher",
        "cancel",
        path(&file),
        "--type",
        &type_name,
        "--number",
        &number,
    ]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = stdout(&ledgerly(&[
        "voucher",
        "show",
        path(&file),
        "--id",
        &v.id.0.to_string(),
    ]));
    assert_eq!(field(&out, "number"), number);
    assert_eq!(field(&out, "amount"), "0.00");
    assert!(field(&out, "cancel").starts_with("refused"), "{out}");
}

#[test]
fn check_totals_a_voucher_and_says_whether_it_can_be_saved() {
    let (dir, file) = company();
    let (mut v, _) = a_payment(&file);
    v.id = VoucherId(0);
    v.number = None;
    // Two lines of the sample payment, set to Dr 1,000 and Cr 1,000: balanced.
    v.ledger_lines = v.ledger_lines[..2].to_vec().into();
    v.ledger_lines[0].amount = SignedAmount::dr(Paise::new(100_000));
    v.ledger_lines[1].amount = SignedAmount::cr(Paise::new(100_000));
    for l in &mut v.ledger_lines {
        l.bills.clear();
        l.cost.clear();
        l.rare.bank = None;
    }
    let json = dir.path().join("v.json");
    std::fs::write(&json, serde_json::to_string(&v).unwrap()).unwrap();
    let run = ledgerly(&["voucher", "check", path(&file), "--json", path(&json)]);
    let out = stdout(&run);
    assert_eq!(field(&out, "debit"), "1000.00", "{out}");
    assert_eq!(field(&out, "credit"), "1000.00");
    assert_eq!(field(&out, "difference"), "0.00");

    // Cr 400 instead: the debit side has 600 more, and the voucher is refused (exit 1).
    v.ledger_lines[1].amount = SignedAmount::cr(Paise::new(40_000));
    std::fs::write(&json, serde_json::to_string(&v).unwrap()).unwrap();
    let run = ledgerly(&["voucher", "check", path(&file), "--json", path(&json)]);
    let out = stdout(&run);
    assert_eq!(run.status.code(), Some(1), "{out}");
    assert_eq!(field(&out, "difference"), "600.00 Dr");
    assert_ne!(field(&out, "refused"), "");
}

#[test]
fn delete_of_an_unknown_voucher_is_refused() {
    let (_dir, file) = company();
    let run = ledgerly(&["voucher", "delete", path(&file), "--id", "999999"]);
    assert_ne!(run.status.code(), Some(0));
}
