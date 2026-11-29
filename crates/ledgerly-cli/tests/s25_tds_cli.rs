//! S25: the `tds` commands reach the TDS/TCS masters, the working of a voucher, the stat
//! payment with its challan, the outstandings and the quarterly return data.
//!
//! Provenance: `derived`, as in the API tests `s25_tds_voucher` and `s25_tds_reports`: s.194C
//! firm 2% (35,000.00 -> 700.00), s.194J(1)(a) with no PAN at 20% under s.206AA
//! (60,000.00 -> 12,000.00), deposit by the 7th of the next month (r.30(2), read 2026-11-29).
//! A TAN is ten capital letters and digits (r.114A); a BSR code is digits.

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
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeductorStatus, TdsNature};
use ledgerly_core::Outcome;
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

fn path_of(dir: &tempfile::TempDir) -> String {
    dir.path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned()
}

/// The fixture company with a contract bill (700.00 deducted) on 1-8-2025 and a professional
/// bill from a party with no PAN (12,000.00 deducted) on 1-9-2025.
fn two_deductions() -> (tempfile::TempDir, String) {
    let (dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    post(&mut api, v);
    drop(api);
    let file = path_of(&dir);
    (dir, file)
}

#[test]
fn deductor_details_are_set_shown_and_a_bad_tan_is_refused() {
    let (dir, api) = bare_file();
    drop(api);
    let file = path_of(&dir);
    let out = ledgerly(&["tds", "deductor", &file, "--tax", "tds"]);
    assert!(stdout(&out).contains("TDS is not enabled"));
    let bad = ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan",
        "pnef12345c",
        "--status",
        "not_individual_huf",
        "--office",
        "other",
        "--name",
        "Asha Kulkarni",
        "--designation",
        "Director",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unsupported"));
    let set = ledgerly(&[
        "tds",
        "deductor",
        &file,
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
    ]);
    stdout(&set);
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("TAN\tPNEF12345C"), "{shown}");
    assert!(
        shown.contains("responsible person\tAsha Kulkarni"),
        "{shown}"
    );
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let d = api.deductor_details(TaxKind::Tds).unwrap().unwrap();
    assert_eq!(d.status, DeductorStatus::NotIndividualHuf);
    assert_eq!(api.deductor_details(TaxKind::Tcs).unwrap(), None);
}

#[test]
fn a_ledger_role_is_set_by_ledger_name_and_listed() {
    let (dir, mut api) = bare_file();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()))
            .unwrap(),
        Outcome::Value(())
    );
    drop(api);
    let file = path_of(&dir);
    stdout(&ledgerly(&[
        "tds",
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
    ]));
    stdout(&ledgerly(&[
        "tds",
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
    ]));
    // A party ledger cannot be a duty ledger: its type of duty is not TDS.
    let refused = ledgerly(&[
        "tds",
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Shah Builders",
        "--role",
        "duty",
    ]);
    assert_eq!(refused.status.code(), Some(2));
    let missing = ledgerly(&[
        "tds", "ledger", &file, "--tax", "tds", "--ledger", "Nobody", "--role", "none",
    ]);
    assert_eq!(missing.status.code(), Some(2));
    let listed = stdout(&ledgerly(&["tds", "ledgers", &file, "--tax", "tds"]));
    assert!(
        listed.contains("Contract Charges\texpense\tcontractor"),
        "{listed}"
    );
    assert!(listed.contains("Shah Builders\tdeductee\tfirm"), "{listed}");
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&CONTRACT),
        Some(&TdsLedgerRole::Expense {
            nature: TdsNature::Contractor
        })
    );
}

#[test]
fn the_working_of_a_posted_voucher_is_printed() {
    // provenance: derived — 2% of 35,000.00 = 700.00 under s.194C (a firm, PAN furnished).
    let (_dir, file) = two_deductions();
    let text = stdout(&ledgerly(&[
        "tds",
        "working",
        &file,
        "--tax",
        "tds",
        "--voucher",
        "1",
    ]));
    assert!(text.contains("section\t194C"), "{text}");
    assert!(text.contains("rate\t2"), "{text}");
    assert!(text.contains("base\t35000.00"), "{text}");
    assert!(text.contains("tax\t700.00"), "{text}");
}

#[test]
fn outstandings_list_each_pending_deduction() {
    // provenance: derived — on 10-10-2025: 700.00 due 7-9-2025 is 33 days overdue; 12,000.00
    // due 7-10-2025 is 3 days overdue; total 12,700.00.
    let (_dir, file) = two_deductions();
    let text = stdout(&ledgerly(&[
        "tds",
        "outstandings",
        &file,
        "--tax",
        "tds",
        "--on",
        "2025-10-10",
    ]));
    assert!(
        text.contains("2025-08-01\t1\tShah Builders\t194C\t700.00\t700.00\t2025-09-07\t33"),
        "{text}"
    );
    assert!(
        text.contains(
            "2025-09-01\t2\tRao Consultants\t194J(1)(a)\t12000.00\t12000.00\t2025-10-07\t3"
        ),
        "{text}"
    );
    assert!(text.contains("section\t194C\t700.00"), "{text}");
    assert!(text.contains("total\t12700.00"), "{text}");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one flow from payment to return, read top to bottom"
)]
fn pay_and_challan_then_the_return_shows_the_challan() {
    // provenance: derived — paying August pays the 700.00 only; the September 12,000.00 stays
    // pending, and the Q2 return lists both deductees and the one challan.
    let (_dir, file) = two_deductions();
    let paid = stdout(&ledgerly(&[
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
        "--date",
        "2025-09-05",
    ]));
    assert!(paid.contains("posted\t3\t700.00"), "{paid}");
    let bad = ledgerly(&[
        "tds",
        "challan",
        &file,
        "--payment",
        "3",
        "--bsr",
        "05A",
        "--challan",
        "00123",
        "--challan-date",
        "2025-09-05",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    stdout(&ledgerly(&[
        "tds",
        "challan",
        &file,
        "--payment",
        "3",
        "--bsr",
        "0510308",
        "--challan",
        "00123",
        "--challan-date",
        "2025-09-05",
    ]));
    let left = stdout(&ledgerly(&[
        "tds",
        "outstandings",
        &file,
        "--tax",
        "tds",
        "--on",
        "2025-10-10",
    ]));
    assert!(!left.contains("Shah Builders"), "{left}");
    assert!(left.contains("total\t12000.00"), "{left}");
    let ret = stdout(&ledgerly(&[
        "tds",
        "return",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "2",
    ]));
    assert!(ret.contains("form\tForm 26Q"), "{ret}");
    assert!(
        ret.contains(
            "deductee\t2025-08-01\t1\tShah Builders\tAAAFS1234K\t194C\t2\tnormal\t-\t35000.00\t700.00\t00123"
        ),
        "{ret}"
    );
    assert!(
        ret.contains(
            "deductee\t2025-09-01\t2\tRao Consultants\tPANNOTAVBL\t194J(1)(a)\t20\tno PAN\t-\t60000.00\t12000.00\t-"
        ),
        "{ret}"
    );
    assert!(
        ret.contains("challan\t3\t2025-09-05\t0510308\t00123\t2025-09-05\t700.00\t1"),
        "{ret}"
    );
    assert!(ret.contains("uncertain\t"), "{ret}");
    let q5 = ledgerly(&[
        "tds",
        "return",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "5",
    ]);
    assert_eq!(q5.status.code(), Some(2));
}
