//! Round s111: the Form 138 (24Q) statement file of a Government office, quarters 1 to 3.
//!
//! Provenance: `derived` from Protean's "File Format for Form Number 138 Q1 to Q3 Version 1.2"
//! (`Form Number 138-24Q - Q1 to Q3_22072026.xlsx`, linked from
//! <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>, read 2026-12-25):
//! batch header 32 the Annexure 4 category; 54 "Mandatory if deductor type is State Govt. (code
//! S)", no value for a Central one; 55, 56, 60 and 61 fillers; 57 the Annexure 3 ministry,
//! mandatory for A; 68 the AIN "only in case the deductor category is Central Govt. or State
//! Govt. and mode of deposit ... is through Book Entry"; challan 13 "B", 15 the Form 24G receipt
//! number, 17 the DDO serial number, 23 the minor head "as marked on challan"; Annexure 2: 1003
//! "Payments made to Union Govt. employees", 1001 "Payments made to Govt. employees other than
//! Union Govt. employees". The salaries are `s26_form_138`'s: Meera, tax 13,867 a month (HRA
//! 1,56,250 x 12 = 18,75,000 less 75,000 = 18,00,000; slabs 20,000 + 40,000 + 60,000 + 40,000 =
//! 1,60,000, cess 6,400: 1,66,400 a year; / 12 = 13,866.67, upward 13,867).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::form138::{Form138File, Form138Options, SalaryChallanDetails};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::GovernmentDetails;
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, StateCode, VoucherId};
use ledgerly_tds::statement::GovernmentCategory;
use s26_payroll_fixture::*;
use time::macros::date;

fn office(category: GovernmentCategory, state: Option<u8>, ministry: &str) -> GovernmentDetails {
    GovernmentDetails {
        category: Some(category),
        state: state.map(|s| StateCode::new(s).unwrap()),
        ministry: ministry.to_owned(),
        ministry_other: String::new(),
        pao_code: String::new(),
        pao_registration: String::new(),
        ddo_code: String::new(),
        ddo_registration: String::new(),
        ain: "1000234".to_owned(),
    }
}

/// The Q1 file of April's salary, its tax paid the same day; `challan` as the details ask.
fn file(government: GovernmentDetails, challan: bool) -> Outcome<Form138File> {
    let (_dir, mut api) = form_138_books();
    let details = ledgerly_api::tds::masters::DeductorDetails {
        office: DeductorOffice::Government,
        government_challan: Some(challan),
        government,
        ..tds_details()
    };
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    pay(&mut api);
    api.form_138_file(
        1,
        &Form138Options {
            sequence: 1,
            earlier_regular: false,
            previous_token: None,
            on_duty_counted: None,
        },
    )
    .unwrap()
}

fn pay(api: &mut Api) {
    let Outcome::Value(draft) = api
        .salary_tax_payment_draft(
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            &by_neft(BANK),
            date!(2026 - 04 - 30),
            VoucherId(9301),
        )
        .unwrap()
    else {
        panic!("the payment draft")
    };
    assert!(matches!(
        api.execute(Command::PostVoucher(draft)).unwrap(),
        Outcome::Value(_)
    ));
    ok(api
        .set_salary_challan(
            VoucherId(9301),
            &SalaryChallanDetails {
                bsr_code: "2400118".to_owned(),
                challan_number: "00061".to_owned(),
                challan_date: date!(2026 - 04 - 30),
                interest: rs(0),
                fee: rs(0),
            },
        )
        .unwrap());
}

fn records(out: Outcome<Form138File>) -> Vec<Vec<String>> {
    match out {
        Outcome::Value(f) => f
            .text
            .split("\r\n")
            .filter(|l| !l.is_empty())
            .map(|l| l.split('^').map(str::to_owned).collect())
            .collect(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn at<'a>(record: &'a [String], ns: &[usize]) -> Vec<&'a str> {
    ns.iter().map(|n| record[n - 1].as_str()).collect()
}

#[test]
fn a_central_office_by_book_entry_reports_union_government_employees() {
    let r = records(file(office(GovernmentCategory::Central, None, "46"), false));
    assert_eq!(
        at(&r[1], &[5, 32, 54, 55, 56, 57, 58, 60, 61, 68]),
        ["138", "A", "", "", "", "46", "", "", "", "1000234"]
    );
    assert_eq!(
        at(&r[2], &[8, 12, 13, 15, 17, 19, 23]),
        [
            "13867.00", "13867.00", "B", "2400118", "00061", "30042026", ""
        ]
    );
    assert_eq!(at(&r[3], &[9, 15, 24]), ["Meera Shah", "1003", "13867.00"]);
}

#[test]
fn a_state_office_by_challan_reports_other_government_employees() {
    // Maharashtra (GST 27) is Annexure 5 code 19. A challan: mode C, minor head 200, no AIN; a
    // State office has no ministry.
    let r = records(file(office(GovernmentCategory::State, Some(27), ""), true));
    assert_eq!(at(&r[1], &[32, 54, 57, 68]), ["S", "19", "", ""]);
    assert_eq!(at(&r[2], &[13, 23]), ["C", "200"]);
    assert_eq!(at(&r[3], &[15]), ["1001"]);
}

#[test]
fn the_section_code_of_a_statutory_bodys_employees_is_not_settled() {
    match file(
        office(GovernmentCategory::StatutoryCentral, None, "46"),
        true,
    ) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("statutory body"), "{u:?}"),
        Outcome::Value(f) => panic!("{}", f.text),
    }
}
