//! S23: the `edoc` commands reach the e-invoice settings, report and records.
//!
//! provenance: derived: a company with no vouchers has an empty report; a date set with
//! `applicable-from --set` is read back; an address without `@` is not a UPI address.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::process::{Command, Output};

use ledgerly_api::{Address, Api, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_core::{Clock, CompanyId, Date, Month, OffsetDateTime, StateCode};

fn ledgerly(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap() + &String::from_utf8(out.stderr.clone()).unwrap()
}

fn company_file(dir: &std::path::Path) -> String {
    let april_first = Date::from_calendar_date(2026, Month::April, 1).unwrap();
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: april_first,
        books_begin: april_first,
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let path = dir.join("company.ledgerly");
    Api::create(&path, &company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn the_report_needs_the_applicable_from_date_then_lists_the_sections() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&[
        "edoc",
        "report",
        &file,
        "--from",
        "2026-10-01",
        "--to",
        "2026-10-31",
    ]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("applicable from"), "{}", text(&out));
    let out = ledgerly(&["edoc", "applicable-from", &file, "--set", "2026-10-01"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("2026-10-01"));
    let out = ledgerly(&[
        "edoc",
        "report",
        &file,
        "--from",
        "2026-10-01",
        "--to",
        "2026-10-31",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("Pending for Exchange with e-Invoice System: 0"));
}

#[test]
fn a_upi_address_is_set_and_a_bad_one_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&["edoc", "upi-address", &file, "--set", "shop@okbank"]);
    assert!(
        text(&out).contains("UPI address: shop@okbank"),
        "{}",
        text(&out)
    );
    let out = ledgerly(&["edoc", "upi-address", &file, "--set", "shop"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn an_invoice_number_not_in_the_books_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&["edoc", "einvoice", &file, "--number", "SI/0009"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out).contains("no sales invoice SI/0009"),
        "{}",
        text(&out)
    );
}

// Round s107, derived: `--debit-note` asks for document type DBN, so the lookup names a debit
// note (the voucher lookup words "no debit note DN/0009"), as `--credit-note` names a credit
// note; the two flags together are refused by the command line.
#[test]
fn a_debit_note_number_not_in_the_books_is_reported_as_a_debit_note() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&[
        "edoc",
        "einvoice",
        &file,
        "--number",
        "DN/0009",
        "--debit-note",
    ]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("no debit note DN/0009"),
        "{}",
        text(&out)
    );
}

#[test]
fn a_debit_note_and_a_credit_note_flag_together_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&[
        "edoc",
        "einvoice",
        &file,
        "--number",
        "DN/0009",
        "--debit-note",
        "--credit-note",
    ]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("cannot be used with"), "{}", text(&out));
}

// Round s111, derived: with e-invoicing applicable and no voucher in the books there is nothing
// pending generation, so nothing is written; a number that is in no row of the report is refused
// by name.
#[test]
fn an_export_with_nothing_pending_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let out = ledgerly(&["edoc", "applicable-from", &file, "--set", "2026-10-01"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let folder_text = folder.to_string_lossy().into_owned();
    let mut args = vec![
        "edoc",
        "export",
        &file,
        "--from",
        "2026-10-01",
        "--to",
        "2026-10-31",
        "--folder",
        &folder_text,
    ];
    let out = ledgerly(&args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("nothing was written"), "{}", text(&out));
    args.extend(["--number", "SI/0009"]);
    let out = ledgerly(&args);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("SI/0009"), "{}", text(&out));
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}
