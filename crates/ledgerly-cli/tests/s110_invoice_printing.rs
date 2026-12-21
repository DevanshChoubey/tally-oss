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
