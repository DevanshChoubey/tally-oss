//! Round s63: a TCS statement row for a buyer whose address is outside India.
//!
//! provenance: derived from Protean's Form 27EQ file format, sheet `File Format_R`
//! (tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html,
//! `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_%2027052025_201011.xls`, read 2026-12-08),
//! deductee detail record field 31, "Whether resident or non resident (Y/N)": "Mention "Y" for
//! Non-Resident or "N" otherwise", and field 32, "Deductee is having Permanent Establishment in
//! India": "Mandatory to mention value 'Y' or 'N', if value "Y" is mentioned in field no. 31"
//! (sheet rows 193-194). So a row for a collectee the books place outside India can never say
//! "N" in field 31, and with "Y" it needs the permanent-establishment answer, which the books do
//! not record: the file is refused for that row, naming the buyer. Form 143 (2025 Act) takes the
//! same answer in its field 11 from the same row, so it is refused the same way.
//!
//! A buyer in India (or with no country) still gets "N": that test is the control and passes
//! before the change too.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeSet;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{StatementContact, TcsSurchargeAnswer};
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

/// Round s68: a sale to a buyer outside India needs the surcharge answer for its year (within the
/// first threshold), or its TCS is not worked out.
fn within_threshold(api: &mut Api, year: i32) {
    let a = TcsSurchargeAnswer {
        within_surcharge_threshold: true,
        past_threshold: None,
    };
    api.set_tcs_surcharge_answer(SCRAP_BUYER, year, Some(a))
        .unwrap();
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
fn a_27eq_row_for_a_buyer_outside_india_is_refused_not_written_as_resident() {
    let (_dir, mut api) = file();
    buyer_in(&mut api, "United Arab Emirates");
    within_threshold(&mut api, 2023);
    sell(&mut api, date!(2023 - 08 - 01));
    let u = refused(q2_2023(&mut api));
    assert!(
        u.reason.contains("Metal Recyclers") && u.reason.contains("permanent establishment"),
        "{u:?}"
    );
}

#[test]
fn a_buyer_moved_outside_india_after_the_sale_is_refused_too() {
    let (_dir, mut api) = file();
    sell(&mut api, date!(2023 - 08 - 01));
    buyer_in(&mut api, "United Arab Emirates");
    let u = refused(q2_2023(&mut api));
    assert!(
        u.reason.contains("Metal Recyclers") && u.reason.contains("permanent establishment"),
        "{u:?}"
    );
}

#[test]
fn a_buyer_whose_country_is_not_on_the_list_is_refused() {
    let (_dir, mut api) = file();
    sell(&mut api, date!(2023 - 08 - 01));
    buyer_in(&mut api, "Atlantis");
    let u = refused(q2_2023(&mut api));
    assert!(
        u.reason.contains("Metal Recyclers") && u.reason.contains("Atlantis"),
        "{u:?}"
    );
}

#[test]
fn a_form_143_row_for_a_buyer_outside_india_is_refused() {
    let (_dir, mut api) = file();
    buyer_in(&mut api, "United Arab Emirates");
    within_threshold(&mut api, 2026);
    sell(&mut api, date!(2026 - 05 - 04));
    let u = refused(statement(
        &mut api,
        (date!(2026 - 05 - 01), date!(2026 - 05 - 31)),
        date!(2026 - 06 - 05),
        2026,
        1,
    ));
    assert!(
        u.reason.contains("Metal Recyclers") && u.reason.contains("permanent establishment"),
        "{u:?}"
    );
}

/// Control: a buyer in India, by name or with no country, needs no answer. Fields 31 and 32 are
/// empty beside its PAN (`observed`, File Validation Utility 9.5, T-FV-4339, 2026-12-25; N before
/// round s111).
#[test]
fn a_buyer_in_india_is_written_as_resident() {
    for country in ["", "India"] {
        let (_dir, mut api) = file();
        buyer_in(&mut api, country);
        sell(&mut api, date!(2023 - 08 - 01));
        let f = match q2_2023(&mut api) {
            Outcome::Value(f) => f,
            Outcome::Unsupported(u) => panic!("{country:?}: {u:?}"),
        };
        assert_eq!(f.form, "Form 27EQ");
        assert_eq!(
            (dd_field(&f, 31), dd_field(&f, 32)),
            // Form 27EQ takes no value here for a buyer with a PAN (corrected in round s111 from "N";
            // FVU 9.5, T-FV-4339).
            (String::new(), String::new())
        );
    }
}
