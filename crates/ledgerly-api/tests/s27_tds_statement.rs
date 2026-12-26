//! S27: the quarterly statement file over a company file.
//!
//! Provenance: `derived`. Each expected record is laid out by hand from Protean's file format
//! for Form 26Q, `File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls` (version
//! 7.8), and for Form 27EQ, `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_ 27052025_201011.xls`
//! (version 6.9), both from <https://tinpan.proteantech.in/downloads/e-tds/> and read
//! 2026-11-30: fields by their Sr. No., `^` between them, CR LF after each record, amounts with
//! two decimals, the rate with four, dates ddmmyyyy. The tax figures are those of
//! `s25_tds_voucher` (s.194C, a firm, 2%; s.206C(1) scrap 1% of the amount debited).
//!
//! Seen failing: each test against `Api::statement_file` returning a refusal, except
//! `details_saved_before_the_statement_fields_still_read` (with `#[serde(default)]` removed) and
//! `tax_year_2026_27_writes_form_140` (with an empty country left empty, not read as India).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeSet;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact};
use ledgerly_api::tds::statement::{StatementFile, StatementOptions};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, Paise, Pan, SignedAmount, StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Company};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn full_details() -> DeductorDetails {
    DeductorDetails {
        buyer_years: std::collections::BTreeMap::new(),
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

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        collectees_confirmed: false,
        opted_out: BTreeSet::new(),
        ..StatementOptions::default()
    }
}

/// Two contract bills to Shah Builders (a firm, PAN AAAFS1234K): 35,000.00 on 1-8-2025 (Q2, tax
/// 700.00) and 40,000.00 on 3-10-2025 (Q3, tax 800.00), both paid by one payment of 1,500.00 on
/// 5-11-2025 with challan 00123 at BSR 0510308.
fn paid_file(company: &Company) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(company, &full_details());
    for (id, on, rupees) in [
        (1, date!(2025 - 08 - 01), 35_000),
        (2, date!(2025 - 10 - 03), 40_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, rupees));
        post(&mut api, v);
    }
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 10 - 31),
            &by_neft(BANK),
            date!(2025 - 11 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(3), "0510308", "00123", date!(2025 - 11 - 05))
        .unwrap();
    // The payment is late (round s110): nothing for interest is on this challan.
    let answered = DepositDetails {
        interest: Some(Paise::ZERO),
        ..DepositDetails::default()
    };
    assert_eq!(
        api.set_deposit(VoucherId(3), &answered).unwrap(),
        Outcome::Value(())
    );
    api.set_clock(Clock::Fixed(datetime!(2025-11-10 10:00 UTC)));
    (dir, api)
}

fn record(count: usize, set: &[(usize, &str)]) -> String {
    let mut f = vec![String::new(); count];
    for (n, v) in set {
        f[n - 1] = (*v).to_string();
    }
    f.join("^")
}

fn file(api: &Api, tax: TaxKind, q: u8, o: &StatementOptions) -> StatementFile {
    match api.statement_file(tax, 2025, q, o).unwrap() {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refusal(api: &Api, tax: TaxKind, q: u8, o: &StatementOptions) -> String {
    match api.statement_file(tax, 2025, q, o).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(f) => panic!("expected a refusal, got {}", f.text),
    }
}

/// Q2 of 2025-26 holds the August bill. The challan deposits 1,500.00 (CD fields 22 and 27, BH
/// field 47: the deposit "as per Challan"), of which the quarter's row is 700.00 (CD fields 29,
/// 30 and 33). Deductee code 2 (a firm is "other than companies"), reference 10 (the ledger, with
/// zeros before it to ten characters; both corrected in round s111, the utility FVU 9.5 refuses
/// "02" and a shorter reference),
/// section code 94C (Annexure 2 for 194C). Deductor category K, state 19 (Maharashtra, GST 27).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one record per field list, as the format lists them"
)]
fn the_second_quarter_file_holds_the_august_bill_under_the_whole_challan() {
    let (_dir, api) = paid_file(&full_company());
    let f = file(&api, TaxKind::Tds, 2, &options());
    assert_eq!(f.form, "Form 26Q");
    // Corrected in round s111: the utility stops at a file name of more than 12 characters.
    assert_eq!(f.file_name, "26QQ225.txt");
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "NS1"),
            (4, "R"),
            (5, "10112025"),
            (6, "1"),
            (7, "D"),
            (8, "PNEF12345C"),
            (9, "1"),
            (10, "Ledgerly"),
        ],
    );
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "26Q"),
            (13, "PNEF12345C"),
            (15, "AABCF1234E"),
            (16, "202627"),
            (17, "202526"),
            (18, "Q2"),
            (19, "Fictional Fabricators"),
            (20, "Pune works"),
            (21, "Plot 4, MIDC Bhosari"),
            (26, "19"),
            (27, "411026"),
            (28, "accounts@fictional.example"),
            (31, "N"),
            (32, "K"),
            (33, "Asha Kulkarni"),
            (34, "Director"),
            (35, "7 Lake View"),
            (40, "19"),
            (41, "411001"),
            (42, "asha@fictional.example"),
            (43, "9800000001"),
            (46, "N"),
            (47, "1500.00"),
            (51, "N"),
            (52, "N"),
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        41,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),
            (12, "00123"),
            (16, "0510308"),
            (18, "05112025"),
            (22, "1500.00"),
            (23, "0.00"),
            (24, "0.00"),
            (25, "0.00"),
            (26, "0.00"),
            (27, "1500.00"),
            (29, "700.00"),
            (30, "700.00"),
            (31, "0.00"),
            (32, "0.00"),
            (33, "700.00"),
            (34, "0.00"),
            (35, "0.00"),
            (37, "N"),
            (39, "0.00"),
            (40, "200"),
        ],
    );
    let dd = record(
        54,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "O"),
            (8, "2"),
            (10, "AAAFS1234K"),
            (12, "0000000010"),
            (13, "Shah Builders"),
            (14, "700.00"),
            (15, "0.00"),
            (16, "0.00"),
            (17, "700.00"),
            (19, "700.00"),
            (22, "35000.00"),
            (23, "01082025"),
            (24, "01082025"),
            (26, "2.0000"),
            (33, "94C"),
        ],
    );
    assert_eq!(f.text, format!("{fh}\r\n{bh}\r\n{cd}\r\n{dd}\r\n"));
}

/// Q3 holds the October bill under the same challan: CD 27 is still 1,500.00, the rows 800.00.
#[test]
fn the_third_quarter_file_holds_the_october_bill() {
    let (_dir, api) = paid_file(&full_company());
    let f = file(&api, TaxKind::Tds, 3, &options());
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let cd: Vec<&str> = lines[2].split('^').collect();
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(
        (cd[26], cd[28]),
        ("1500.00", "800.00"),
        "CD fields 27 and 29"
    );
    assert_eq!((dd[21], dd[22], dd[16]), ("40000.00", "03102025", "800.00"));
}

/// A deduction not yet paid is one of the return's corrections: no file until it is paid.
#[test]
fn an_unpaid_deduction_holds_the_file_back() {
    let (_dir, mut api) = tds_file_with(&full_company(), &full_details());
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    api.set_clock(Clock::Fixed(datetime!(2025-11-10 10:00 UTC)));
    let why = refusal(&api, TaxKind::Tds, 2, &options());
    assert!(why.contains("not paid"), "{why}");
}

/// BH field 15 is mandatory ("If deductor is not required to have a PAN mention PANNOTREQD");
/// a company must have one, so a company without a PAN recorded is refused, not PANNOTREQD.
#[test]
fn a_company_without_its_pan_is_refused() {
    let mut c = full_company();
    c.pan = None;
    let (_dir, api) = paid_file(&c);
    let why = refusal(&api, TaxKind::Tds, 2, &options());
    assert!(why.contains("PAN"), "{why}");
}

/// General note 8: "No date should be a future date". A file made on 4-11-2025 cannot hold
/// the challan of 5-11-2025.
#[test]
fn a_file_cannot_hold_a_date_after_the_day_it_is_made() {
    let (_dir, mut api) = paid_file(&full_company());
    api.set_clock(Clock::Fixed(datetime!(2025-11-04 10:00 UTC)));
    let why = refusal(&api, TaxKind::Tds, 2, &options());
    assert!(why.contains("after the day it is made"), "{why}");
}

/// Details saved before the statement fields existed still read, with those fields empty.
#[test]
fn details_saved_before_the_statement_fields_still_read() {
    let mut old = serde_json::to_value(deductor()).unwrap();
    old.as_object_mut().unwrap().remove("statement");
    let read: DeductorDetails = serde_json::from_value(old).unwrap();
    assert_eq!(read, deductor());
}

/// A missing mandatory field names where it is entered.
#[test]
fn a_missing_email_is_refused_and_says_where_to_enter_it() {
    let (_dir, mut api) = paid_file(&full_company());
    let mut d = full_details();
    d.statement.email.clear();
    api.set_deductor_details(TaxKind::Tds, Some(&d)).unwrap();
    let why = refusal(&api, TaxKind::Tds, 2, &options());
    assert!(why.contains("E-mail of the deductor is needed"), "{why}");
    assert!(why.contains("TDS or TCS details"), "{why}");
}

/// TCS on scrap, 1,18,000.00 debited to Metal Recyclers (a company, PAN AABCM1234F) on
/// 1-6-2025, 1,180.00 collected, paid 5-7-2025. F27EQ: collectee code 01 (Annexure 8, fourth PAN
/// character C), collection code E (scrap), field 21 total value of purchase and field 22 amount
/// received 118000.00, field 31 empty beside a PAN (`observed`, File Validation Utility 9.5,
/// T-FV-4339, 2026-12-25), field 49 opting out of 115BAC(1A) as confirmed.
#[test]
fn a_tcs_file_needs_the_collectees_confirmed_and_writes_who_opted_out() {
    let (_dir, mut api) = tds_file_with(&full_company(), &full_details());
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!()
    };
    let r = api.execute(Command::PostVoucher(v));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tcs,
            date!(2025 - 06 - 01),
            date!(2025 - 06 - 30),
            &by_neft(BANK),
            date!(2025 - 07 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00456", date!(2025 - 07 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2025-07-20 10:00 UTC)));

    let why = refusal(&api, TaxKind::Tcs, 1, &options());
    assert!(why.contains("opted"), "{why}");

    let mut o = options();
    o.collectees_confirmed = true;
    let f = file(&api, TaxKind::Tcs, 1, &o);
    assert_eq!(f.form, "Form 27EQ");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    assert!(lines[0].starts_with("1^FH^TC1^R^20072025^1^D^PNEF12345C^"));
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(
        (
            dd[7], dd[9], dd[13], dd[20], dd[21], dd[25], dd[30], dd[32], dd[48]
        ),
        (
            "01",
            "AABCM1234F",
            "1180.00",
            "118000.00",
            "118000.00",
            "1.0000",
            // Field 31: no value for a row with a PAN (corrected in round s111, FVU 9.5, T-FV-4339).
            "",
            "E",
            "N"
        )
    );

    o.opted_out.insert(SCRAP_BUYER);
    let f = file(&api, TaxKind::Tcs, 1, &o);
    let dd: Vec<&str> = f.text.split("\r\n").nth(3).unwrap().split('^').collect();
    assert_eq!(dd[48], "Y");
}

/// Tax year 2026-27 falls under the 2025 Act: Form 140 (file format `Form Number 140 - 26Q -
/// Q1 to Q4_22072026.xlsx`, version 1.1). BH field 20 is the country ("India" for an empty
/// country, which the company address reads as India), 29 and 30 the contact country code and
/// number, 43 to 45 the responsible person's country, code and number; DD field 15 is section
/// code 1024, a contractor "other than individual or Hindu undivided family"; field 18 Y.
#[test]
fn tax_year_2026_27_writes_form_140() {
    let (_dir, mut api) = tds_file_with(&full_company(), &full_details());
    let v = applied(
        &api,
        journal(1, date!(2026 - 05 - 04), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2026 - 05 - 01),
            date!(2026 - 05 - 31),
            &by_neft(BANK),
            date!(2026 - 06 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00789", date!(2026 - 06 - 05))
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));
    let f = match api
        .statement_file(TaxKind::Tds, 2026, 1, &options())
        .unwrap()
    {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(f.form, "Form 140");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    let bh: Vec<&str> = lines[1].split('^').collect();
    assert_eq!(bh.len(), 72);
    assert_eq!(
        (
            bh[4], bh[15], bh[16], bh[19], bh[28], bh[29], bh[42], bh[43], bh[44]
        ),
        (
            "140",
            "202728",
            "202627",
            "India",
            "91",
            "2027120000",
            "India",
            "91",
            "9800000001"
        )
    );
    let dd: Vec<&str> = lines[3].split('^').collect();
    assert_eq!(dd.len(), 45);
    assert_eq!(
        (dd[7], dd[14], dd[17], dd[19], dd[23], dd[27]),
        ("AAAFS1234K", "1024", "Y", "35000.00", "700.00", "2.0000")
    );
}
