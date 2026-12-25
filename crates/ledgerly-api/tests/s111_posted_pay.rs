//! Round s111: what was paid in posted months stays as it was paid when a pay head's tax settings
//! are altered, and pay for travel on duty does not stop the quarter's Form 138.
//!
//! Provenance: `derived`. The salaries and tax are those of `s111_form_138_government.rs` (Meera:
//! 1,56,250 a month, tax 13,867). Pay for travel on duty is no income (its component's source is
//! in `ledgerly_payroll::masters`), so with 5,000 of it the tax is the same.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::form138::{Form138File, Form138Options, SalaryChallanDetails};
use ledgerly_api::payroll::rules::masters::{Calculation, PayHeadType, SalaryOwner, TaxComponent};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Outcome, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn refusal<T: std::fmt::Debug>(out: Outcome<T>) -> String {
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("not refused: {v:?}"),
    }
}

#[test]
fn whether_a_posted_pay_head_is_taxed_does_not_change() {
    let (_dir, mut api) = form_138_books();
    let paid = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    let mut on_duty = paid.clone();
    on_duty.tax_component = TaxComponent::OnDuty;
    let mut not_taxable = paid.clone();
    not_taxable.taxable = false;
    // Nothing is posted yet: both can be chosen, and taken back.
    for h in [&on_duty, &not_taxable, &paid] {
        ok(api.put_pay_head(h).unwrap());
    }
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    // April's 1,56,250 was paid as taxed salary; either change would take it out of Form 16 and
    // Form 138.
    for h in [&on_duty, &not_taxable] {
        let why = refusal(api.put_pay_head(h).unwrap());
        assert!(why.contains("create another pay head"), "{why}");
    }
    // House rent allowance is paid and taxed as before; only its exemption is worked.
    let mut rent = paid;
    rent.tax_component = TaxComponent::HouseRent;
    ok(api.put_pay_head(&rent).unwrap());
}

/// The first quarter's file when Meera is also paid 5,000 for travel on duty in April.
fn with_travel(counted: Option<bool>) -> Outcome<Form138File> {
    let (_dir, mut api) = form_138_books();
    let mut travel = head(BASIC, PayHeadType::Earnings, Calculation::FlatRate);
    travel.tax_component = TaxComponent::OnDuty;
    ok(api.put_pay_head(&travel).unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(156_250)), (BASIC, Some(5_000)), (TDS, None)],
        ))
        .unwrap());
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    pay(&mut api);
    api.form_138_file(
        1,
        &Form138Options {
            sequence: 1,
            earlier_regular: false,
            previous_token: None,
            on_duty_counted: counted,
        },
    )
    .unwrap()
}

fn pay(api: &mut Api) {
    let (from, on) = (date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let draft = api
        .salary_tax_payment_draft(from, on, &by_neft(BANK), on, VoucherId(9301))
        .unwrap();
    let Outcome::Value(draft) = draft else {
        panic!("{draft:?}")
    };
    let posted = api.execute(Command::PostVoucher(draft)).unwrap();
    assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
    ok(api
        .set_salary_challan(
            VoucherId(9301),
            &SalaryChallanDetails {
                bsr_code: "2400118".to_owned(),
                challan_number: "00061".to_owned(),
                challan_date: on,
                interest: rs(0),
                fee: rs(0),
            },
        )
        .unwrap());
}

/// Fields 20 (amount paid) and 24 (tax) of the file's one employee row.
fn row(out: Outcome<Form138File>) -> (String, String) {
    let Outcome::Value(f) = out else {
        panic!("{out:?}")
    };
    let line = f.text.split("\r\n").nth(3).unwrap();
    let fields: Vec<&str> = line.split('^').collect();
    (fields[19].to_owned(), fields[23].to_owned())
}

#[test]
fn pay_for_travel_on_duty_is_asked_about_and_does_not_stop_the_quarters_file() {
    // The format does not settle whether "the Amount paid to Employee" counts it.
    let why = refusal(with_travel(None));
    assert!(why.contains("say whether"), "{why}");
    let tax = "13867.00".to_owned();
    // 1,56,250, and with the 5,000 it is 1,61,250.
    assert_eq!(
        row(with_travel(Some(false))),
        ("156250.00".to_owned(), tax.clone())
    );
    assert_eq!(row(with_travel(Some(true))), ("161250.00".to_owned(), tax));
}
