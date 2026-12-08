//! Round s61: the Form 26Q and Form 27EQ statements of a 2023-24 quarter.
//!
//! provenance: derived from Protean's file formats, sheet `File Format_R`
//! (tinpan.proteantech.in/downloads/e-tds/,
//! `File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls` and
//! `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_%2027052025_201011.xls`, read 2026-12-08).
//! Both take a statement for any financial year from 2007-08 (batch header fields 16 and 17,
//! Assessment Yr and Financial Yr, sheet rows 58-59 of 26Q and 60-61 of 27EQ: "Assessment year -
//! Financial Year must be = 1"), so Q2 of 2023-24 is AY 202425, FY 202324. The codes a 2023-24
//! row takes carry no later "applicable from": 26Q section code 94C and remark U "from FY 2021-22
//! and Q2 onwards" (row 436); 27EQ collection code E (scrap), remark I "FY 2021-22 and Q2
//! onwards" (row 421) and field 49, the collectee's opting out of s.115BAC(1A), "Applicable from
//! FY 2023-24 onwards" (row 211).
//!
//! The amounts are derived from s.194C, s.206C(1) and ss.206AB / 206CCA as they stood in 2023
//! (cited in `ledgerly-tds/tests/s60_fy_2023_24.rs` and `s61_tcs_fy_2023_24.rs`): a firm's
//! contract 2%, scrap 1%, and for a specified person the higher of twice the rate and 5%:
//! 1,00,000 x 5% = 5,000.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeSet;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::StatementContact;
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_core::{Clock, Outcome, Pan, SignedAmount, StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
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
    tds_file_with(&company, &details)
}

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        collectees_confirmed: true,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    }
}

/// Pays the tax of August 2023 on 5-9-2023 as voucher 2 and returns the Q2 statement's batch
/// header and first row, split into fields.
fn q2_statement(api: &mut Api, tax: TaxKind) -> (String, Vec<String>, Vec<String>) {
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            tax,
            date!(2023 - 08 - 01),
            date!(2023 - 08 - 31),
            &by_neft(BANK),
            date!(2023 - 09 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(api, payment);
    api.set_challan(VoucherId(2), "0510308", "00456", date!(2023 - 09 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2023-10-15 10:00 UTC)));
    let f = match api.statement_file(tax, 2023, 2, &options()).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let split = |l: &str| l.split('^').map(str::to_owned).collect::<Vec<_>>();
    (f.form.to_owned(), split(lines[1]), split(lines[3]))
}

#[test]
fn a_2023_24_form_26q_statement_lists_the_specified_contractor() {
    let (_dir, mut api) = file();
    api.set_tds_non_filer(BUILDER, 2023, Some(true)).unwrap();
    let v = applied(
        &api,
        journal(1, date!(2023 - 08 - 01), CONTRACT, BUILDER, 100_000),
    );
    post(&mut api, v);
    match api.quarterly_return(TaxKind::Tds, 2023, 2).unwrap() {
        Outcome::Value(r) => {
            assert_eq!(r.form, "Form 26Q");
            assert_eq!(r.deductees.len(), 1);
            assert_eq!(r.deductees[0].tax, rs(5_000));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let (form, bh, dd) = q2_statement(&mut api, TaxKind::Tds);
    assert_eq!(form, "Form 26Q");
    assert_eq!((bh[15].as_str(), bh[16].as_str()), ("202425", "202324"));
    // DD fields 14 (tax), 26 (rate), 30 (remark) and 33 (section code).
    assert_eq!(
        (
            dd[13].as_str(),
            dd[25].as_str(),
            dd[29].as_str(),
            dd[32].as_str()
        ),
        ("5000.00", "5.0000", "U", "94C")
    );
}

#[test]
fn a_2023_24_form_27eq_statement_lists_the_specified_buyer_of_scrap() {
    let (_dir, mut api) = file();
    api.set_tcs_non_filer(SCRAP_BUYER, 2023, Some(true))
        .unwrap();
    let mut sale: Voucher = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2023 - 08 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    sale.party = Some(SCRAP_BUYER);
    let sale = match api.apply_tcs(sale).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    post(&mut api, sale);
    match api.quarterly_return(TaxKind::Tcs, 2023, 2).unwrap() {
        Outcome::Value(r) => {
            assert_eq!(r.form, "Form 27EQ");
            assert_eq!(r.deductees.len(), 1);
            assert_eq!(r.deductees[0].tax, rs(5_000));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let (form, bh, dd) = q2_statement(&mut api, TaxKind::Tcs);
    assert_eq!(form, "Form 27EQ");
    assert_eq!((bh[15].as_str(), bh[16].as_str()), ("202425", "202324"));
    // DD fields 14 (tax), 26 (rate), 30 (remark), 33 (collection code) and 49 (opted out).
    assert_eq!(
        (
            dd[13].as_str(),
            dd[25].as_str(),
            dd[29].as_str(),
            dd[32].as_str(),
            dd[48].as_str()
        ),
        ("5000.00", "5.0000", "I", "E", "N")
    );
}

/// Before 2023-24 nothing is built: the quarter is refused, not written under the wrong year.
#[test]
fn a_2022_23_statement_is_refused() {
    let (_dir, api) = file();
    for tax in [TaxKind::Tds, TaxKind::Tcs] {
        assert!(api.quarterly_return(tax, 2022, 4).unwrap().is_unsupported());
    }
}
