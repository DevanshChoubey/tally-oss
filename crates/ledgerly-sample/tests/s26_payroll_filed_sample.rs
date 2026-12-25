//! S26: the payroll sample with its salary challans and deductor details, for the Form 138
//! (24Q) states of the mock (`payroll.income-tax`, `payroll.salary-tax-pay`,
//! `payroll.salary-challan`, `payroll.form138*`, design/mock-v2/index.html).
//!
//! Provenance: `derived` by hand. Meera Shah's tax is 13,867 a month from April to October
//! (`s26_payroll_sample.rs`: 1,66,400 / 12 = 13,866.67, rounded up to the rupee); Ravi Patil
//! (16,000 a month) and Arjun Rao (16,000 in October, 14,800 in November) are below the first
//! slab of section 202 (2,40,000 or less a year, less the 75,000 standard deduction, is under
//! 4,00,000), so they have no tax and are left out of the file. The six salary challans are
//! those of `SALARY_CHALLANS`, each paying one month: 13,867.00. On the sample's day, 21 Nov
//! 2026, October's 13,867 is the only salary tax pending. The quarter 3 file is made on that
//! day: its one deductee row is Meera's October salary, 1,56,250.00 paid and 13,867.00
//! deducted (Form 138 DD fields 20, 24 and 25).
//!
//! Seen failing: with `create_payroll_filed` posting no salary tax payment, the payments test
//! failed on the length (0 against 6). The file test pays October itself, so it does not hang
//! on those payments; it first failed on its own field indexes (the PAN read from DD field 9).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::payroll::form138::{Form138Options, SalaryChallanDetails};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Clock, Outcome, Paise, VoucherId};
use ledgerly_sample::payroll::{
    BANK, MEERA, SALARY_BSR, SALARY_CHALLANS, TAN, create_payroll_filed,
};
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn sample(dir: &std::path::Path) -> Api {
    let today = ledgerly_sample::today().unwrap();
    let clock = Clock::Fixed(today.with_hms(4, 30, 0).unwrap().assume_utc());
    create_payroll_filed(&dir.join("krishna-filed.ledgerly"), clock).unwrap()
}

#[test]
fn april_to_september_are_paid_by_a_salary_challan_each() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path());
    let paid = value(api.salary_tax_payments());
    assert_eq!(paid.len(), 6);
    for (p, (_, on, id, challan)) in paid.iter().zip(SALARY_CHALLANS) {
        assert_eq!(p.payment, VoucherId(id));
        assert_eq!(p.date, on);
        assert_eq!(p.amount, rs(13_867));
        assert_eq!(p.challan.bsr_code.as_deref(), Some(SALARY_BSR));
        assert_eq!(p.challan.challan_number.as_deref(), Some(challan));
        assert_eq!(p.challan.challan_date, Some(on));
    }
    let pending = value(api.pending_salary_tax());
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].employee, MEERA);
    assert_eq!(pending[0].date, date!(2026 - 10 - 31));
    assert_eq!(pending[0].pending, rs(13_867));
}

#[test]
fn the_third_quarter_file_holds_october_and_names_the_factory_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path());
    let draft = value(api.salary_tax_payment_draft(
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 31),
        &ledgerly_api::PaidFrom::bank(
            BANK,
            ledgerly_api::PaymentInstrument {
                kind: ledgerly_model::InstrumentKind::Neft,
                number: None,
                date: None,
            },
        ),
        date!(2026 - 11 - 07),
        VoucherId(18),
    ));
    value(api.execute(Command::PostVoucher(draft)));
    value(api.set_salary_challan(
        VoucherId(18),
        &SalaryChallanDetails {
            bsr_code: SALARY_BSR.to_owned(),
            challan_number: "00107".to_owned(),
            challan_date: date!(2026 - 11 - 07),
            interest: Paise::ZERO,
            fee: Paise::ZERO,
        },
    ));
    let f = value(api.form_138_file(
        3,
        &Form138Options {
            sequence: 1,
            earlier_regular: false,
            previous_token: None,
            on_duty_counted: None,
        },
    ));
    assert_eq!(f.file_name, format!("{TAN}_138_Q3_2026-27.txt"));
    assert_eq!(
        f.left_out,
        vec!["Ravi Patil".to_owned(), "Arjun Rao".to_owned()]
    );
    let dd: Vec<&str> = f
        .text
        .split("\r\n")
        .filter(|l| l.contains("^DD^"))
        .collect();
    assert_eq!(dd.len(), 1, "{}", f.text);
    let fields: Vec<&str> = dd[0].split('^').collect();
    // The line number comes first, so DD field n is at index n - 1.
    assert_eq!(fields[7], "ZZZZZ0103Z");
    assert_eq!(fields[8], "Meera Shah");
    assert_eq!(fields[19], "156250.00");
    assert_eq!(fields[23], "13867.00");
    assert_eq!(fields[24], "13867.00");
}
