//! S110: `invoice-printing` keeps what the company prints on its invoices.
//!
//! provenance: derived: a new company prints no terms; the terms set are read back word for word;
//! an empty text takes them away again.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::process::{Command, Output};

use ledgerly_api::{Address, Api, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_core::{Clock, CompanyId, Date, Month, OffsetDateTime, StateCode};

const PNG: &str = "89504e470d0a1a0a0000000d4948445200000002000000010806000000f4227f8a0000000e49444154789c63f8cfc000420d000f7a037e77e97f970000000049454e44ae426082";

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
fn the_terms_are_none_until_set_and_none_again_when_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let show = || text(&ledgerly(&["invoice-printing", "show", &file]));
    assert!(show().contains("Terms: none"), "{}", show());
    let words = "Payment is due in 15 days.";
    let out = ledgerly(&["invoice-printing", "set", &file, "--terms", words]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(show().contains(words), "{}", show());
    let out = ledgerly(&["invoice-printing", "set", &file, "--terms", ""]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(show().contains("Terms: none"), "{}", show());
}

#[test]
fn set_with_nothing_to_set_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&["invoice-printing", "set", &file]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
}

#[test]
fn a_logo_is_copied_into_the_company_file_and_a_file_that_is_not_a_png_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let picture = dir.path().join("logo.png");
    let picture = picture.to_str().unwrap();
    // A PNG file of 2 by 1 pixels, written by hand.
    let png: Vec<u8> = PNG
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    std::fs::write(picture, png).unwrap();
    let out = ledgerly(&["invoice-printing", "logo", &file, "--set", picture]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    std::fs::write(picture, b"GIF89a").unwrap();
    let out = ledgerly(&["invoice-printing", "logo", &file, "--set", picture]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    // The first logo is still there: it is kept in the company file.
    let show = text(&ledgerly(&["invoice-printing", "show", &file]));
    assert!(show.contains("Logo: 2 by 1 pixels"), "{show}");
    let out = ledgerly(&["invoice-printing", "logo", &file, "--clear"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let show = text(&ledgerly(&["invoice-printing", "show", &file]));
    assert!(show.contains("Logo: none"), "{show}");
}

#[test]
fn a_bank_ledger_or_a_voucher_not_in_the_books_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let file = company_file(dir.path());
    let out = ledgerly(&["invoice-printing", "set", &file, "--bank", "Test Current"]);
    assert_ne!(out.status.code(), Some(0));
    assert!(
        text(&out).contains("no ledger named Test Current"),
        "{}",
        text(&out)
    );
    let pdf = dir.path().join("out.pdf");
    let pdf = pdf.to_str().unwrap();
    let args = ["print-voucher", &file, "--voucher", "SI/0009", "--out", pdf];
    let out = ledgerly(&args);
    assert_ne!(out.status.code(), Some(0));
    assert!(text(&out).contains("SI/0009"), "{}", text(&out));
}
