//! Round s110: `ledgerly gstin` and `stock note --gstin` on a company with a second GSTIN.
//!
//! Provenance: `derived`. CGST Act s.25(4) and CGST Rule 55(1) (a delivery challan is serially
//! numbered by the person who sends the goods), read 2026-12-21; the counts and amounts are by
//! hand beside each case. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::VoucherId;
use ledgerly_model::{BaseVoucherKind, VoucherMode};
use s23_fixture::{COMPANY, PURCHASE, SUPPLIER, company_file, gstin_of, invoice, items, ok};
use time::macros::date;

const MAHARASHTRA: &str = "27ABCDE1234F1Z";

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

/// The reason of a command that did not run (exit code 2).
fn refused(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(2));
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// The Karnataka company with 100 Widgets bought on 1 May 2026, one voucher that carries GST.
fn company() -> (tempfile::TempDir, String) {
    let (dir, mut api) = company_file();
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = items(100, 1_000_000, PURCHASE).into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/1".to_owned().into());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    drop(api);
    let file = dir.path().join("company.ledgerly");
    (dir, file.to_string_lossy().into_owned())
}

fn add_maharashtra(file: &str) {
    let gstin = gstin_of(MAHARASHTRA).to_string();
    let out = ledgerly(&[
        "gstin",
        "add",
        file,
        "--gstin",
        &gstin,
        "--from",
        "2026-05-01",
    ]);
    assert_eq!(stdout(&out), format!("added\t{gstin}\n"));
}

/// A delivery note of one Widget on 1 June, under `gstin` when given.
fn note(file: &str, gstin: Option<&str>) -> Output {
    let mut args = vec![
        "stock",
        "note",
        file,
        "--kind",
        "delivery-note",
        "--party",
        "Ka Buyer",
        "--date",
        "2026-06-01",
        "--line",
        "item=Widget,qty=1,rate=150",
    ];
    if let Some(gstin) = gstin {
        args.extend(["--gstin", gstin]);
    }
    ledgerly(&args)
}

#[test]
fn a_second_gstin_is_added_listed_and_the_vouchers_before_it_recorded() {
    let (_dir, file) = company();
    let (ka, mh) = (gstin_of(COMPANY), gstin_of(MAHARASHTRA));
    add_maharashtra(&file);
    assert_eq!(
        stdout(&ledgerly(&["gstin", "list", &file])),
        format!("{ka}\tKarnataka\t2026-04-01\tregular\n{mh}\tMaharashtra\t2026-05-01\tregular\n")
    );
    // The one purchase of 1 May; none in June.
    let count = |from: &str, to: &str| {
        stdout(&ledgerly(&[
            "gstin",
            "unrecorded",
            &file,
            "--from",
            from,
            "--to",
            to,
        ]))
    };
    assert_eq!(count("2026-05-01", "2026-05-31"), "unrecorded\t1\n");
    assert_eq!(count("2026-06-01", "2026-06-30"), "unrecorded\t0\n");
    let ka = ka.to_string();
    let out = ledgerly(&[
        "gstin",
        "record",
        &file,
        "--from",
        "2026-05-01",
        "--to",
        "2026-05-31",
        "--gstin",
        &ka,
    ]);
    assert_eq!(stdout(&out), "recorded\t1\n");
    assert_eq!(count("2026-05-01", "2026-05-31"), "unrecorded\t0\n");
}

// derived: nothing names Maharashtra, so it goes; Karnataka is the company's first.
#[test]
fn a_gstin_added_by_mistake_is_removed() {
    let (_dir, file) = company();
    add_maharashtra(&file);
    let (ka, mh) = (
        gstin_of(COMPANY).to_string(),
        gstin_of(MAHARASHTRA).to_string(),
    );
    let remove = |gstin: &str| ledgerly(&["gstin", "remove", &file, "--gstin", gstin]);
    assert!(refused(&remove(&ka)).contains("first GSTIN"));
    assert_eq!(stdout(&remove(&mh)), format!("removed\t{mh}\n"));
    assert_eq!(
        stdout(&ledgerly(&["gstin", "list", &file])),
        format!("{ka}\tKarnataka\t2026-04-01\tregular\n")
    );
}

#[test]
fn a_delivery_note_names_its_gstin_and_takes_that_ones_number() {
    let (_dir, file) = company();
    add_maharashtra(&file);
    let reason = refused(&note(&file, None));
    assert!(reason.contains("--gstin"), "{reason}");
    // Rule 55(1): each registration numbers its own challans, so both start at the same number.
    let number = |gstin: &str| {
        let text = stdout(&note(&file, Some(gstin)));
        text.trim_end().split('\t').nth(2).unwrap().to_owned()
    };
    let (ka, mh) = (
        gstin_of(COMPANY).to_string(),
        gstin_of(MAHARASHTRA).to_string(),
    );
    assert_eq!(number(&ka), "1");
    assert_eq!(number(&mh), "1");
    assert_eq!(number(&mh), "2");
}

#[test]
fn a_company_with_one_gstin_needs_none_named() {
    let (_dir, file) = company();
    assert!(stdout(&note(&file, None)).starts_with("posted\t"));
    let mh = gstin_of(MAHARASHTRA).to_string();
    let reason = refused(&note(&file, Some(&mh)));
    assert!(reason.contains("not a GSTIN of the company"), "{reason}");
}
