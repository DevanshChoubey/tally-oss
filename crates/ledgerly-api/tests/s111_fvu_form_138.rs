//! Round s111: the Form 138 (24Q) file of a quarter, as it was given to Protean's File Validation
//! Utility, is written the same today.
//!
//! Provenance: `observed`, as in `s111_fvu_files.rs`; the salaries and the tax are derived in
//! `s26_form_138.rs` and `s111_form_138_government.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod fvu_kept;
mod s26_payroll_fixture;

use fvu_kept::{kept, numbers};
use ledgerly_api::Command;
use ledgerly_api::payroll::form138::{Form138Options, SalaryChallanDetails};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, GovernmentDetails};
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_tds::statement::GovernmentCategory;
use s26_payroll_fixture::*;
use time::macros::date;

/// April's and May's salary, each month's tax paid by its own challan or book entry.
fn quarter(book_entry: bool) -> String {
    let (_dir, mut api) = form_138_books();
    let mut details = DeductorDetails {
        tan: numbers().tan,
        ..tds_details()
    };
    if book_entry {
        details.office = DeductorOffice::Government;
        details.government_challan = Some(false);
        details.government = GovernmentDetails {
            category: Some(GovernmentCategory::Central),
            ministry: "46".to_owned(),
            ain: numbers().ain,
            ..GovernmentDetails::default()
        };
    }
    ok(api
        .set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap());
    let bsr = if book_entry {
        numbers().receipt
    } else {
        "0510308".to_owned()
    };
    for (month, first, last, voucher, payment, number) in [
        (
            4,
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            9101,
            9301,
            "00061",
        ),
        (
            5,
            date!(2026 - 05 - 01),
            date!(2026 - 05 - 31),
            9102,
            9302,
            "00062",
        ),
    ] {
        salary_month(&mut api, 2026, month, last, voucher);
        let Outcome::Value(draft) = api
            .salary_tax_payment_draft(first, last, &by_neft(BANK), last, VoucherId(payment))
            .unwrap()
        else {
            panic!("the payment draft")
        };
        let r = api.execute(Command::PostVoucher(draft));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
        ok(api
            .set_salary_challan(
                VoucherId(payment),
                &SalaryChallanDetails {
                    bsr_code: bsr.clone(),
                    challan_number: number.to_owned(),
                    challan_date: last,
                    interest: rs(0),
                    fee: rs(0),
                },
            )
            .unwrap());
    }
    let options = Form138Options {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        on_duty_counted: None,
    };
    match api.form_138_file(1, &options).unwrap() {
        Outcome::Value(f) => f.text,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn form_138() {
    kept("138-2026-book-entry", &quarter(true));
    kept("138-2026-challan", &quarter(false));
}

/// Batch header field 49, "Count of Salary Details Records", is 0 in quarters 1 to 3. The format's
/// sheet says "No value should be specified"; the utility 1.2 answers an empty field with
/// T-FV-2127, "Invalid count of salary detail record", and takes 0 (2026-12-25), as Protean's own
/// sample for quarter 1 has it (`138RQ1.txt`, read the same day).
#[test]
fn the_count_of_salary_details_is_zero_not_empty() {
    for book_entry in [true, false] {
        let text = quarter(book_entry);
        let header = text.lines().nth(1).unwrap();
        assert_eq!(header.split('^').nth(48), Some("0"), "{header}");
    }
}
