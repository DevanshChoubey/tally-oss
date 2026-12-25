//! Round s111: the statement's rows with no tax: sums within the limit in Forms 26Q and 140, and
//! goods sold under a buyer's declaration in Forms 27EQ and 143.
//!
//! Provenance. `observed`: files laid out as these are, with rows of these remarks and codes, were
//! found valid by the File Validation Utility on 2026-12-25 (version 9.5 for Forms 26Q and 27EQ,
//! 1.2 for Forms 140 and 143; tinpan.proteantech.in/downloads/e-tds/). It asks for one-character
//! deductee codes (T-FV-4056), a ten-character reference (`T_FV_4325`), a PAN beside remark Y
//! (T-FV-4295) and no residence beside a PAN (T-FV-4339). `derived`: a contract of 20,000.00 is
//! within the 30,000.00 of 1961 s.194C(5) and 2025 s.393(1) Table Sl. 6(i); fees of 20,000.00
//! within the 50,000.00 of 1961 s.194J(1); goods under s.206C(1A)'s declaration are sold with no
//! tax; the nil challan stands on the last day of the quarter (CD field 18 or 19).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact, TcsLedgerRole};
use ledgerly_api::tds::statement::{StatementFile, StatementOptions};
use ledgerly_core::{Clock, Date, Outcome, Pan, SignedAmount, StateCode};
use ledgerly_model::{Address, BaseVoucherKind, Company};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

fn file() -> (tempfile::TempDir, Api) {
    let company = Company {
        pan: Some(Pan::parse("AABCF1234E").unwrap()),
        address: Address {
            lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
            pincode: Some("411026".to_owned()),
            state: Some(StateCode::new(27).unwrap()),
            country: String::new(),
        },
        ..company()
    };
    let details = DeductorDetails {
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
    };
    tds_file_with(&company, &details)
}

fn made(api: &mut Api, tax: TaxKind, year: i32, options: &StatementOptions) -> StatementFile {
    api.set_clock(Clock::Fixed(if year == 2025 {
        datetime!(2025-10-10 10:00 UTC)
    } else {
        datetime!(2026-10-10 10:00 UTC)
    }));
    match api.statement_file(tax, year, 2, options).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn records(f: &StatementFile) -> Vec<Vec<&str>> {
    f.text.lines().map(|l| l.split('^').collect()).collect()
}

/// Fields `at` (counted from 1) of a record.
fn fields<'a>(record: &[&'a str], at: &[usize]) -> Vec<&'a str> {
    at.iter().map(|n| record[n - 1]).collect()
}

fn within_limit() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        within_limit: true,
        ..StatementOptions::default()
    }
}

#[test]
fn a_sum_within_the_limit_is_a_row_when_asked_for() {
    let (_dir, mut api) = file();
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 20_000),
    );
    assert_eq!(amount_on(&bill, TDS_CONTRACT), None);
    post(&mut api, bill);
    // Not asked for: nothing to file.
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let plain = StatementOptions {
        within_limit: false,
        ..within_limit()
    };
    let r = api.statement_file(TaxKind::Tds, 2025, 2, &plain).unwrap();
    assert!(r.is_unsupported(), "{r:?}");

    let f = made(&mut api, TaxKind::Tds, 2025, &within_limit());
    assert_eq!(f.left_out, Vec::<String>::new());
    let r = records(&f);
    assert_eq!(r.len(), 4, "FH, BH, CD, DD");
    // The nil challan: Y, no bank details, 30 September, all nil.
    assert_eq!(
        fields(&r[2], &[6, 12, 16, 18, 27, 37, 40]),
        ["Y", "", "", "30092025", "0.00", "", ""]
    );
    // A firm: 2. Its ledger is number 10.
    assert_eq!(
        fields(&r[3], &[8, 10, 12, 17, 22, 23, 24, 26, 30, 33, 34]),
        [
            "2",
            "AAAFS1234K",
            "0000000010",
            "0.00",
            "20000.00",
            "01082025",
            "",
            "0.0000",
            "Y",
            "94C",
            ""
        ]
    );
}

#[test]
fn the_same_in_form_140() {
    let (_dir, mut api) = file();
    let bill = applied(
        &api,
        journal(1, date!(2026 - 08 - 01), CONTRACT, BUILDER, 20_000),
    );
    post(&mut api, bill);
    let f = made(&mut api, TaxKind::Tds, 2026, &within_limit());
    let r = records(&f);
    assert_eq!(
        fields(&r[2], &[6, 12, 13, 15, 17, 19, 23]),
        ["Y", "0.00", "", "", "", "30092026", ""]
    );
    assert_eq!(
        fields(&r[3], &[8, 15, 20, 24, 27, 28, 32]),
        ["AAAFS1234K", "1024", "20000.00", "0.00", "", "0.0000", "Y"]
    );
}

#[test]
fn a_party_without_a_pan_is_named_and_left_out() {
    let (_dir, mut api) = file();
    for (id, party) in [(1, BUILDER), (2, CONSULTANT_NO_PAN)] {
        let bill = applied(
            &api,
            journal(id, date!(2025 - 08 - 01), PROFESSIONAL, party, 20_000),
        );
        post(&mut api, bill);
    }
    let f = made(&mut api, TaxKind::Tds, 2025, &within_limit());
    assert_eq!(records(&f).len(), 4, "one row");
    assert_eq!(f.left_out.len(), 1);
    assert!(
        f.left_out[0].contains("Rao Consultants"),
        "{:?}",
        f.left_out
    );
    assert!(f.left_out[0].contains("no PAN"), "{:?}", f.left_out);
}

/// Scrap sold for 1,00,000.00 on `on` to a buyer that declared it is for manufacture.
fn declared_sale(api: &mut Api, on: Date) {
    let Some(TcsLedgerRole::Buyer {
        buyer,
        certificates,
        sale_of_goods,
        non_filer_years,
        ..
    }) = api.tcs_ledger_roles().unwrap().remove(&SCRAP_BUYER)
    else {
        panic!("a buyer")
    };
    let role = TcsLedgerRole::Buyer {
        buyer,
        manufacturing_declaration: true,
        certificates,
        sale_of_goods,
        non_filer_years,
    };
    assert_eq!(
        api.set_tcs_ledger_role(SCRAP_BUYER, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        on,
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(100_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!("tcs")
    };
    assert_eq!(amount_on(&v, TCS_ANY), None);
    post(api, v);
}

fn collectees() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        collectees_confirmed: true,
        ..StatementOptions::default()
    }
}

#[test]
fn goods_under_a_declaration_are_rows_of_form_27eq() {
    let (_dir, mut api) = file();
    declared_sale(&mut api, date!(2025 - 08 - 01));
    let f = made(&mut api, TaxKind::Tcs, 2025, &collectees());
    let r = records(&f);
    assert_eq!(r.len(), 4);
    assert_eq!(
        fields(&r[2], &[6, 12, 16, 18, 27, 40]),
        ["Y", "", "", "30092025", "0.00", ""]
    );
    // A company: 01 (Annexure 8). Scrap: E. Fields 31 and 32 empty beside a PAN.
    assert_eq!(
        fields(&r[3], &[8, 10, 17, 21, 22, 23, 24, 26, 30, 31, 32, 33, 49]),
        [
            "01",
            "AABCM1234F",
            "0.00",
            "100000.00",
            "100000.00",
            "01082025",
            "",
            "0.0000",
            "B",
            "",
            "",
            "E",
            "N"
        ]
    );
}

#[test]
fn and_of_form_143_with_who_opted_out() {
    let (_dir, mut api) = file();
    declared_sale(&mut api, date!(2026 - 08 - 01));
    let mut options = collectees();
    options.opted_out.insert(SCRAP_BUYER);
    let f = made(&mut api, TaxKind::Tcs, 2026, &options);
    let r = records(&f);
    assert_eq!(
        fields(&r[2], &[6, 13, 15, 17, 19, 23]),
        ["Y", "", "", "", "30092026", ""]
    );
    assert_eq!(
        fields(&r[3], &[8, 11, 12, 13, 14, 15, 20, 24, 27, 28, 32]),
        [
            "AABCM1234F",
            "N",
            "1",
            "",
            "Y",
            "1073",
            "100000.00",
            "0.00",
            "",
            "0.0000",
            "B"
        ]
    );
}
