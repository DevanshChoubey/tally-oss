//! Round s68: the permanent-establishment answer of a TCS buyer outside India, and the file it
//! lets be made.
//!
//! provenance: derived from Protean's Form 27EQ file format, version 6.9, sheet `File Format_R`
//! (tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html, read 2026-12-18): collectee
//! record field 31 "Whether resident or non resident (Y/N)" ("Y" for Non-Resident) and field 32
//! "Deductee is having Permanent Establishment in India", mandatory with "Y" in field 31; and
//! from Form 143 version 1.2 (sheet `FIleformat_R`), field 11 "Whether non- resident (Y/N)" and
//! field 13 "Whether collectee has a permanent establishment in India". Both records are
//! `^`-delimited, so field n is the (n-1)th split item.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeSet;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::StatementContact;
use ledgerly_api::tds::statement::{StatementFile, StatementOptions};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, Pan, SignedAmount, StateCode, Unsupported, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
use time::Date;
use time::macros::{date, datetime};

/// The fixture with books from 1-4-2023 and the statement contact filled in.
fn file() -> (tempfile::TempDir, Api) {
    let mut details = deductor();
    *details.statement = StatementContact {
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
    };
    details.seller_years.insert(2023, false);
    let mut company = company();
    company.books_begin = date!(2023 - 04 - 01);
    company.pan = Some(Pan::parse("AABCF1234E").unwrap());
    company.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    let (dir, mut api) = tds_file_with(&company, &details);
    // Setup: the buyer was not a specified person (s.206CCA) in 2023-24.
    assert_eq!(
        api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(false))
            .unwrap(),
        Outcome::Value(())
    );
    (dir, api)
}

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        collectees_confirmed: true,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    }
}

/// Puts `country` in the scrap buyer's address.
fn buyer_in(api: &mut Api, country: &str) {
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&SCRAP_BUYER).unwrap().clone();
    country.clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("setup: altering the buyer's address: {u:?}"),
    }
}

/// Posts a scrap sale of Rs 1,00,000 to the buyer on `on` with its TCS applied.
fn sell(api: &mut Api, on: Date) {
    let mut sale: Voucher = voucher(
        1,
        BaseVoucherKind::Sales,
        on,
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    sale.party = Some(SCRAP_BUYER);
    let sale = match api.apply_tcs(sale).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("setup: TCS on the sale: {u:?}"),
    };
    post(api, sale);
}

/// Pays the month's tax as voucher 2 with its challan, and makes the quarter's TCS file.
fn statement(
    api: &mut Api,
    month: (Date, Date),
    paid: Date,
    year: i32,
    quarter: u8,
) -> Outcome<StatementFile> {
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tcs,
            month.0,
            month.1,
            &by_neft(BANK),
            paid,
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!("setup: the payment draft")
    };
    post(api, payment);
    api.set_challan(VoucherId(2), "0510308", "00456", paid)
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-11-15 10:00 UTC)));
    api.statement_file(TaxKind::Tcs, year, quarter, &options())
        .unwrap()
}

/// The Q2 2023-24 Form 27EQ for a sale on 1-8-2023.
fn q2_2023(api: &mut Api) -> Outcome<StatementFile> {
    statement(
        api,
        (date!(2023 - 08 - 01), date!(2023 - 08 - 31)),
        date!(2023 - 09 - 05),
        2023,
        2,
    )
}

/// Field `n` (1-based) of the first deductee detail record.
fn dd_field(f: &StatementFile, n: usize) -> String {
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    lines[3].split('^').nth(n - 1).unwrap().to_owned()
}

fn refused(o: Outcome<StatementFile>) -> Unsupported {
    match o {
        Outcome::Unsupported(u) => u,
        Outcome::Value(f) => panic!(
            "the file was made; its first deductee record: {:?}",
            f.text.split("\r\n").nth(3)
        ),
    }
}

#[test]
fn a_27eq_row_for_a_buyer_outside_india_carries_its_answer() {
    for (answer, want) in [(true, "Y"), (false, "N")] {
        let (_dir, mut api) = file();
        buyer_in(&mut api, "United Arab Emirates");
        assert_eq!(
            api.set_tcs_permanent_establishment(SCRAP_BUYER, Some(answer))
                .unwrap(),
            Outcome::Value(())
        );
        sell(&mut api, date!(2023 - 08 - 01));
        let f = match q2_2023(&mut api) {
            Outcome::Value(f) => f,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        assert_eq!(f.form, "Form 27EQ");
        assert_eq!(
            (dd_field(&f, 31), dd_field(&f, 32)),
            ("Y".to_owned(), want.to_owned())
        );
    }
}

#[test]
fn a_form_143_row_for_a_buyer_outside_india_carries_its_answer() {
    let (_dir, mut api) = file();
    buyer_in(&mut api, "United Arab Emirates");
    api.set_tcs_permanent_establishment(SCRAP_BUYER, Some(false))
        .unwrap();
    sell(&mut api, date!(2026 - 05 - 04));
    let f = match statement(
        &mut api,
        (date!(2026 - 05 - 01), date!(2026 - 05 - 31)),
        date!(2026 - 06 - 05),
        2026,
        1,
    ) {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        (dd_field(&f, 11), dd_field(&f, 13)),
        ("Y".to_owned(), "N".to_owned())
    );
}

/// An answer cleared is unanswered again: the file is refused with the reason.
#[test]
fn a_cleared_answer_is_refused_again() {
    let (_dir, mut api) = file();
    buyer_in(&mut api, "United Arab Emirates");
    api.set_tcs_permanent_establishment(SCRAP_BUYER, Some(true))
        .unwrap();
    api.set_tcs_permanent_establishment(SCRAP_BUYER, None)
        .unwrap();
    assert!(
        api.tcs_permanent_establishments().unwrap().is_empty(),
        "cleared"
    );
    sell(&mut api, date!(2023 - 08 - 01));
    let u = refused(q2_2023(&mut api));
    assert!(u.reason.contains("permanent establishment"), "{u:?}");
}

/// An answer on a buyer who is in India changes nothing: field 31 is "N" and 32 is empty.
#[test]
fn an_answer_on_a_buyer_in_india_is_not_written() {
    let (_dir, mut api) = file();
    api.set_tcs_permanent_establishment(SCRAP_BUYER, Some(true))
        .unwrap();
    sell(&mut api, date!(2023 - 08 - 01));
    let f = match q2_2023(&mut api) {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        (dd_field(&f, 31), dd_field(&f, 32)),
        ("N".to_owned(), String::new())
    );
}
