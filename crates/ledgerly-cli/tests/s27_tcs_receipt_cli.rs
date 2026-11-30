//! S27: TCS at receipt on the sale of goods (1961 s.206C(1H)) through the `tds` commands: the
//! company's seller answer for a financial year is given with `tds deductor`, a buyer's receipts
//! are set to collect with `tds ledger --sale-of-goods`, and the working is shown.
//!
//! Provenance: `derived` from the Income-tax Act 1961 s.206C(1H) as cited in
//! `ledgerly-tds/src/pack.rs` (incometaxindia.gov.in/income-tax-act, read 2026-11-30): 0.1 per
//! cent of the consideration received above Rs 50 lakh in the year, to 31-3-2025.
//!
//! Seen failing: `a_seller_year_and_a_buyers_receipts_collect_tcs` failed with exit 2 (unknown
//! argument `--sale-of-goods`) before the flag existed. The `--seller-year` flag was written
//! before this test; its part was checked by making `tds deductor` drop the answer (the test
//! failed on `seller 2024-25`).
//!
//! s.206CCA (incometaxindia.gov.in/income-tax-act as amended by the Finance Act 2024 (No. 2),
//! read 2026-12-01): a specified person pays the higher of twice the rate or five per cent. The
//! receipt now needs the buyer's answer for the year, so the first test gives `--non-filer no`
//! with its role; it and `a_specified_buyer_pays_five_per_cent` failed with exit 2 (unknown
//! argument `--non-filer-year`) before the flags existed.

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
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::BaseVoucherKind;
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
#[allow(clippy::too_many_lines, reason = "one walk through the commands")]
fn a_seller_year_and_a_buyers_receipts_collect_tcs() {
    // provenance: derived — one receipt of 60,00,000 in 2024-25: 10,00,000 above Rs 50 lakh x
    // 0.1% = 1,000.00.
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
        "deductor",
        &file,
        "--tax",
        "tcs",
        "--seller-year",
        "2024",
        "--seller",
        "yes",
    ]));
    let shown = stdout(&tds(&["deductor", &file, "--tax", "tcs"]));
    assert!(shown.contains("seller 2024-25\tyes"), "{shown}");
    // The seller answer is for TCS only.
    assert_ne!(
        tds(&[
            "deductor",
            &file,
            "--tax",
            "tds",
            "--seller-year",
            "2024",
            "--seller",
            "yes"
        ])
        .status
        .code(),
        Some(0)
    );
    stdout(&tds(&[
        "ledger",
        &file,
        "--tax",
        "tcs",
        "--ledger",
        "Metal Recyclers",
        "--role",
        "buyer",
        "--deductee-type",
        "company",
        "--sale-of-goods",
        "collect",
        "--non-filer-year",
        "2024",
        "--non-filer",
        "no",
    ]));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tcs"]));
    assert!(
        listed.contains("Metal Recyclers\tsale of goods\tcollect"),
        "{listed}"
    );
    assert!(
        listed.contains("Metal Recyclers\tnon-filer 2024-25\tno"),
        "{listed}"
    );
    // Not on a goods ledger, nor for TDS.
    for args in [
        &[
            "--tax",
            "tcs",
            "--ledger",
            "Scrap Sales",
            "--role",
            "goods",
            "--nature",
            "scrap",
        ][..],
        &[
            "--tax",
            "tds",
            "--ledger",
            "Shah Builders",
            "--role",
            "deductee",
            "--deductee-type",
            "firm",
        ][..],
    ] {
        let mut all = vec!["ledger", &file];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--sale-of-goods", "collect"]);
        assert_ne!(tds(&all).status.code(), Some(0), "{args:?}");
    }

    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let v = voucher(
        1,
        BaseVoucherKind::Receipt,
        date!(2024 - 07 - 01),
        vec![
            line(BANK, SignedAmount::dr(rs(6_000_000))),
            line(SCRAP_BUYER, SignedAmount::cr(rs(6_000_000))),
        ],
    );
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!()
    };
    post(&mut api, v);
    drop(api);
    let text = stdout(&tds(&["working", &file, "--tax", "tcs", "--voucher", "1"]));
    for want in [
        "nature\tsale_of_goods",
        "section\t206C(1H)",
        "base\t6000000.00",
        "taxed\t1000000.00",
        "tax\t1000.00",
        "status\tcollected",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
}

#[test]
#[allow(clippy::too_many_lines, reason = "one walk through the commands")]
fn a_specified_buyer_pays_five_per_cent() {
    // provenance: derived — s.206CCA(1): the higher of twice 0.1% or 5%; one receipt of
    // 60,00,000: 10,00,000 above Rs 50 lakh x 5% = 50,000.00.
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    let mut details = deductor();
    details.seller_years.insert(2024, true);
    let (dir, api) = tds_file_with(&company, &details);
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let buyer = [
        "ledger",
        &file,
        "--tax",
        "tcs",
        "--ledger",
        "Metal Recyclers",
        "--role",
        "buyer",
        "--deductee-type",
        "company",
        "--sale-of-goods",
        "collect",
        "--non-filer-year",
        "2024",
        "--non-filer",
        "yes",
    ];
    stdout(&tds(&buyer));
    let listed = stdout(&tds(&["ledgers", &file, "--tax", "tcs"]));
    assert!(
        listed.contains("Metal Recyclers\tnon-filer 2024-25\tyes"),
        "{listed}"
    );
    // Only on a TCS buyer (or, since s.206AB was added, a TDS deductee): refused on goods and on
    // a TDS expense ledger.
    for args in [
        &[
            "--tax",
            "tcs",
            "--ledger",
            "Scrap Sales",
            "--role",
            "goods",
            "--nature",
            "scrap",
        ][..],
        &[
            "--tax",
            "tds",
            "--ledger",
            "Contract Charges",
            "--role",
            "expense",
            "--nature",
            "contractor",
        ][..],
    ] {
        let mut all = vec!["ledger", &file];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--non-filer-year", "2024", "--non-filer", "yes"]);
        assert_ne!(tds(&all).status.code(), Some(0), "{args:?}");
    }
    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let v = voucher(
        1,
        BaseVoucherKind::Receipt,
        date!(2024 - 07 - 01),
        vec![
            line(BANK, SignedAmount::dr(rs(6_000_000))),
            line(SCRAP_BUYER, SignedAmount::cr(rs(6_000_000))),
        ],
    );
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!()
    };
    post(&mut api, v);
    drop(api);
    let text = stdout(&tds(&["working", &file, "--tax", "tcs", "--voucher", "1"]));
    for want in ["taxed\t1000000.00", "tax\t50000.00", "s.206CCA non-filer"] {
        assert!(text.contains(want), "{want}: {text}");
    }
}
