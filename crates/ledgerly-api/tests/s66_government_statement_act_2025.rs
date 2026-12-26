//! Round s66: the Form 140 statement file of a Government office over a company file.
//!
//! Provenance: `derived` from Protean's Form 140 file format version 1.2 (linked from
//! <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>, read 2026-12-09;
//! the fields are quoted in `ledgerly-tds/tests/s66_government_statement_act_2025.rs`): batch
//! header field 32 the Annexure 4 category (A Central Government), 54 no State for it, 55 and
//! 56 fillers (no PAO or DDO code), 57 the Annexure 3 ministry (46 Railways), 68 the AIN for a
//! Central or State Government office depositing by book entry; a book adjustment writes
//! challan field 13 "B", the Form 24G receipt number in 15, the DDO serial number in 17 and no
//! minor head (23). The deduction is `s27_tds_statement`'s Form 140 one (a contract bill of
//! 35,000.00 on 4-5-2026, section code 1024).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{DeductorDetails, GovernmentDetails, StatementContact};
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Pan, StateCode, VoucherId};
use ledgerly_model::{Address, Company, ReservedGroup};
use ledgerly_tds::statement::GovernmentCategory;
use s25_tds_fixture::*;
use time::macros::{date, datetime};

/// The expense ledger interest on late tax is debited to.
const INTEREST: LedgerId = LedgerId(81);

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

/// A Central Government office under the Ministry of Railways that deposits by book entry. Its
/// PAO and DDO codes are given, as Form 26Q needs them; Form 140 has no field for them.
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

/// The May 2026 contract bill, its tax paid on `on`; the book entry has receipt 2400118 and serial
/// number 00061. An office that pays without a challan pays on the day it deducts (the rule is
/// quoted in `ledgerly_tds::due`), here 4-5-2026.
fn paid_file(details: &DeductorDetails, on: Date) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(&full_company(), details);
    let interest = ledger(INTEREST, "Interest on TDS", ReservedGroup::IndirectExpenses);
    let made = api.execute(Command::CreateLedger(interest));
    assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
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
            on,
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "2400118", "00061", on)
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-07-15 10:00 UTC)));
    (dir, api)
}

fn options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        ..StatementOptions::default()
    }
}

fn fields<'a>(line: &'a str, ns: &[usize]) -> Vec<&'a str> {
    let all: Vec<&str> = line.split('^').collect();
    ns.iter().map(|n| all[n - 1]).collect()
}

#[test]
fn a_central_government_office_by_book_entry_files_form_140() {
    let (_dir, api) = paid_file(&details(central(), Some(false)), date!(2026 - 05 - 04));
    let f = match api
        .statement_file(TaxKind::Tds, 2026, 1, &options())
        .unwrap()
    {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(f.form, "Form 140");
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    assert_eq!(
        fields(lines[1], &[5, 32, 54, 55, 56, 57, 58, 60, 61, 68]),
        ["140", "A", "", "", "", "46", "", "", "", "1000234"]
    );
    assert_eq!(
        fields(lines[2], &[13, 15, 17, 19, 23]),
        // The last day of the month (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157).
        ["B", "2400118", "00061", "31052026", ""]
    );
}

#[test]
fn form_140_does_not_ask_a_central_office_for_pao_and_ddo_codes() {
    // Form 140 has no PAO or DDO field, so an office that never entered them still files it.
    let government = GovernmentDetails {
        pao_code: String::new(),
        ddo_code: String::new(),
        ..central()
    };
    // The tax is paid late, on 5-6-2026. 2% of 35,000 is 700; from the deduction on 4-5-2026 it is
    // one month to 4 June and a part of the second, so 2: 700 x 1.5% x 2 = 21.00.
    let (_dir, mut api) = paid_file(&details(government, Some(false)), date!(2026 - 06 - 05));
    let Outcome::Unsupported(u) = api
        .statement_file(TaxKind::Tds, 2026, 1, &options())
        .unwrap()
    else {
        panic!("the interest is not entered yet")
    };
    assert!(u.reason.contains("comes to 21.00"), "{u:?}");
    let with_interest = DepositDetails {
        interest: Some(rs(21)),
        charges_ledger: Some(INTEREST),
        ..DepositDetails::default()
    };
    assert_eq!(
        api.set_deposit(VoucherId(2), &with_interest).unwrap(),
        Outcome::Value(())
    );
    let f = match api
        .statement_file(TaxKind::Tds, 2026, 1, &options())
        .unwrap()
    {
        Outcome::Value(f) => f,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let lines: Vec<&str> = f.text.split("\r\n").collect();
    assert_eq!(
        fields(lines[1], &[32, 55, 56, 57, 68]),
        ["A", "", "", "46", "1000234"]
    );
    // CD 8 the tax, 9 the interest, 10 the fee, 12 their total 700 + 21 = 721; 19 the last
    // day of the month paid in (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157); 21
    // the rows' tax; 24 repeats field 9. BH 47 is the total of the only challan.
    assert_eq!(
        fields(lines[2], &[8, 9, 10, 12, 19, 21, 24]),
        [
            "700.00", "21.00", "0.00", "721.00", "30062026", "700.00", "21.00"
        ]
    );
    assert_eq!(fields(lines[1], &[47]), ["721.00"]);
}
