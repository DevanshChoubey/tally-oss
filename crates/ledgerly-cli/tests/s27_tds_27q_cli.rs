//! S27: `ledgerly tds return --non-resident` lists the quarter's s.195 rows with their split and
//! country, and `ledgerly tds statement --non-resident` takes the challan's split from
//! `--challan-split`; the Form 27Q file is then refused for its rate field (DD field 26,
//! DELIBERATE: no source read says whether surcharge and cess are in it).
//!
//! Provenance: `derived`, as in `ledgerly-api/tests/s27_non_resident_statement.rs`: a firm in
//! the United Arab Emirates, other income, 1,00,000 x 30% = 30,000.00, cess 4% = 1,200.00,
//! deducted 31,200.00 (Part II of the First Schedule to the Finance Act 2025, read 2026-12-01 on
//! incometaxindia.gov.in). Protean's Form 27Q file format version 7.5 (read
//! 2026-12-01): CD 22 to 24 are the challan's split.
//!
//! Written with the flags, so break-checked rather than seen failing first: with
//! `--non-resident` ignored by `tds return`, the 27Q listing failed; with `--challan-split` not
//! passed on, the file was refused and the written-file assertion failed; with the split's
//! negative and more-than-two-places checks off, the malformed-split test failed. The listing
//! test then asserted the written file's CD and DD fields; when the rate field was made a
//! refusal it failed (exit 2), and it now asserts that refusal.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::collections::BTreeMap;
use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact};
use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
use ledgerly_core::{Outcome, Pan, StateCode};
use ledgerly_model::Address;
use s25_tds_fixture::*;
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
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

fn details() -> DeductorDetails {
    DeductorDetails {
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        statement: Box::new(StatementContact {
            branch: "Pune works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        ..deductor()
    }
}

/// The s.195 bill posted and paid by voucher 2 on 5 Sep 2025, challan 00123 at BSR 0510308.
fn paid() -> (tempfile::TempDir, String) {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    let (dir, mut api) = tds_file_with(&c, &details());
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    "United Arab Emirates".clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    assert_eq!(
        api.set_tds_non_resident(
            BUILDER,
            NonResidentAnswers {
                income: Some(NonResidentIncome::OtherIncome),
                treaty_claimed: Some(false),
                within_surcharge_threshold: Some(true),
                past_threshold: None,
            },
        )
        .unwrap(),
        Outcome::Value(())
    );
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 100_000),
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

fn statement(file: &str, out: &str, extra: &[&str]) -> Output {
    let base = [
        "tds",
        "statement",
        file,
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
        out,
    ];
    ledgerly(&[&base[..], extra].concat())
}

#[test]
fn the_27q_rows_are_listed_and_the_file_is_refused_for_its_rate_field() {
    let (dir, file) = paid();
    let quarter = ["--year", "2025", "--quarter", "2"];
    let home = stdout(&ledgerly(
        &[&["tds", "return", &file, "--tax", "tds"][..], &quarter[..]].concat(),
    ));
    assert!(home.contains("form\tForm 26Q"), "{home}");
    assert!(!home.contains("deductee\t"), "{home}");
    let abroad = stdout(&ledgerly(
        &[
            &["tds", "return", &file, "--tax", "tds", "--non-resident"][..],
            &quarter[..],
        ]
        .concat(),
    ));
    for line in [
        "form\tForm 27Q\n",
        "\tShah Builders\tAAAFS1234K\t195\t",
        "abroad\t1\tother_income\t30000.00\t0.00\t1200.00\tUnited Arab Emirates\n",
    ] {
        assert!(abroad.contains(line), "{line:?} in {abroad}");
    }

    let out = dir.path().join("q2-27q.txt");
    let out = out.to_str().unwrap();
    // Without the challan's split the file is refused and nothing is written.
    let refused = statement(&file, out, &["--non-resident", "--deductees-confirmed"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("CD fields 22 to 24"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(!std::path::Path::new(out).exists());
    // With the split given, the file reaches the writer, which refuses it for DD field 26,
    // "Rate at which Tax Deducted" (DELIBERATE; see the API test's header).
    let refused = statement(
        &file,
        out,
        &[
            "--non-resident",
            "--deductees-confirmed",
            "--challan-split",
            "2=30000,0,1200",
        ],
    );
    assert_eq!(refused.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("Form 27Q asks the \"Rate at which Tax Deducted\""),
        "{stderr}"
    );
    assert!(!std::path::Path::new(out).exists());
}

#[test]
fn a_malformed_split_and_tcs_non_resident_are_refused() {
    let (dir, file) = paid();
    let out = dir.path().join("q2.txt");
    let out = out.to_str().unwrap();
    for split in ["2=30000,1200", "x=1,2,3", "2=30000.001,0,1200", "2=-1,0,0"] {
        let o = statement(
            &file,
            out,
            &[
                "--non-resident",
                "--deductees-confirmed",
                "--challan-split",
                split,
            ],
        );
        assert_eq!(o.status.code(), Some(2), "{split}");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains("--challan-split"),
            "{split}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let o = ledgerly(&[
        "tds",
        "return",
        &file,
        "--tax",
        "tcs",
        "--year",
        "2025",
        "--quarter",
        "2",
        "--non-resident",
    ]);
    assert_eq!(o.status.code(), Some(2));
}
