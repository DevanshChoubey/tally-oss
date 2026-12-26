//! Round s62: the quarterly statement file of a Government office over a company file.
//!
//! Provenance: `derived` from Protean's Form 26Q file format version 7.8
//! (<https://tinpan.proteantech.in/downloads/e-tds/>, read 2026-12-08; the fields are quoted in
//! `ledgerly-tds/tests/s62_government_statement.rs`): batch header field 32 the Annexure 4
//! category (A Central Government, S State Government), 54 the Annexure 5 State (19
//! Maharashtra, GST code 27), 55 and 56 the PAO and DDO codes, 57 the Annexure 3 ministry (46
//! Railways), 68 the AIN for a Central or State Government office depositing by book entry; a
//! transfer voucher fills challan field 14 (DDO serial number) and 16 (Form 24G receipt number),
//! not 12, with 37 "Y" and no minor head (40). The deduction is `s25_tds_voucher`'s (s.194C, a
//! firm, 2% of 35,000.00 on 1-8-2025).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{DeductorDetails, GovernmentDetails, StatementContact};
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_core::{Clock, Outcome, Paise, Pan, StateCode, VoucherId};
use ledgerly_model::{Address, Company};
use ledgerly_tds::statement::GovernmentCategory;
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

/// A Central Government office under the Ministry of Railways that deposits by book entry.
fn central() -> GovernmentDetails {
    GovernmentDetails {
        category: Some(GovernmentCategory::Central),
        state: None,
        ministry: "46".to_owned(),
        ministry_other: String::new(),
        pao_code: "PAO0012".to_owned(),
        pao_registration: String::new(),
        ddo_code: "DDO0345".to_owned(),
        ddo_registration: String::new(),
        ain: "1000234".to_owned(),
    }
}

fn details(government: GovernmentDetails, challan: Option<bool>) -> DeductorDetails {
    DeductorDetails {
        office: DeductorOffice::Government,
        government_challan: challan,
        government,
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

/// The August contract bill, paid on 5-11-2025; its book entry (or challan) has receipt or BSR
/// 2400118 and serial or challan number 00061.
fn paid_file(details: &DeductorDetails) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(&full_company(), details);
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 11 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "2400118", "00061", date!(2025 - 11 - 05))
        .unwrap();
    // The payment is late (round s110): nothing for interest is on this challan.
    let answered = DepositDetails {
        interest: Some(Paise::ZERO),
        ..DepositDetails::default()
    };
    assert_eq!(
        api.set_deposit(VoucherId(2), &answered).unwrap(),
        Outcome::Value(())
    );
    // After 30 November, the date the file gives a transfer voucher of that month (round s111).
    api.set_clock(Clock::Fixed(datetime!(2025-12-02 10:00 UTC)));
    (dir, api)
}

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        ..StatementOptions::default()
    }
}

fn statement(api: &Api) -> Outcome<String> {
    match api
        .statement_file(TaxKind::Tds, 2025, 2, &options())
        .unwrap()
    {
        Outcome::Value(f) => Outcome::Value(f.text),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    }
}

fn lines(api: &Api) -> Vec<String> {
    match statement(api) {
        Outcome::Value(text) => text.split("\r\n").map(str::to_owned).collect(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refusal(api: &Api) -> String {
    match statement(api) {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(text) => panic!("expected a refusal, got {text}"),
    }
}

fn fields<'a>(line: &'a str, ns: &[usize]) -> Vec<&'a str> {
    let all: Vec<&str> = line.split('^').collect();
    ns.iter().map(|n| all[n - 1]).collect()
}

#[test]
fn a_central_government_office_by_book_entry_files_its_transfer_voucher() {
    let (_dir, api) = paid_file(&details(central(), Some(false)));
    let got = lines(&api);
    assert_eq!(
        fields(&got[1], &[32, 54, 55, 56, 57, 68]),
        ["A", "", "PAO0012", "DDO0345", "46", "1000234"]
    );
    assert_eq!(
        fields(&got[2], &[12, 14, 16, 18, 37, 40]),
        // The last day of the month (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157).
        ["", "00061", "2400118", "30112025", "Y", ""]
    );
}

#[test]
fn a_state_government_office_with_a_challan_files_its_state_and_the_challan() {
    let g = GovernmentDetails {
        category: Some(GovernmentCategory::State),
        state: Some(StateCode::new(27).unwrap()),
        ministry: String::new(),
        pao_code: String::new(),
        ddo_code: String::new(),
        ..central()
    };
    let (_dir, api) = paid_file(&details(g, Some(true)));
    let got = lines(&api);
    assert_eq!(fields(&got[1], &[32, 54, 57, 68]), ["S", "19", "", ""]);
    assert_eq!(
        fields(&got[2], &[12, 14, 16, 37, 40]),
        ["00061", "", "2400118", "N", "200"]
    );
}

#[test]
fn an_unanswered_category_or_way_of_deposit_is_refused() {
    let unanswered = GovernmentDetails {
        category: None,
        ..central()
    };
    let (_dir, api) = paid_file(&details(unanswered, Some(false)));
    assert!(refusal(&api).contains("category"), "{}", refusal(&api));
    // No way of deposit: the header is refused before any payment is read.
    let (_dir3, api3) = tds_file_with(&full_company(), &details(central(), None));
    assert!(
        refusal(&api3).contains("income-tax challan"),
        "{}",
        refusal(&api3)
    );
}

#[test]
fn a_state_office_without_its_state_is_refused() {
    let g = GovernmentDetails {
        category: Some(GovernmentCategory::LocalState),
        state: None,
        ..central()
    };
    let (_dir, api) = paid_file(&details(g, Some(false)));
    assert!(refusal(&api).contains("field 54"), "{}", refusal(&api));
}
