//! S25: TDS outstandings and the quarterly return data.
//!
//! Provenance: `derived`. Figures as in `s25_tds_voucher` (s.194C firm 2%; s.206AA 20%;
//! s.194C(5) and its proviso). Due dates from Income-tax Rules 1962 r.30(2) (read 2026-11-29).
//! Report shape from the product's TDS Outstandings and Form 26Q pages
//! (help.tallysolutions.com/tally-prime/india-tds/tds-outstanding-challan/ and /form-26q-tally/,
//! read 2026-11-29), which also say Form 140 and Form 143 replace Form 26Q and Form 27EQ from tax
//! year 2026-27.
//!
//! Seen failing (round s25, added after the tests were written): each test was checked by
//! breaking `tds/reports.rs` one way, watching the test fail, and restoring it:
//! - R1 every section merged into the first in `by_section`:
//!   `outstandings_show_how_many_days_each_deduction_is_overdue`.
//! - R2 overdue days no longer floored at 0:
//!   `outstandings_leave_out_later_deductions_and_count_nothing_before_the_due_date`.
//! - R3 the challan row's amount not summed from what it covers:
//!   `the_second_quarter_lists_both_deductions_and_the_august_challan`.
//! - R4 the caught-up earlier bills left out of a row's amount (`catch_up` taken as empty):
//!   `a_catch_up_row_carries_the_earlier_bills`.
//! - R5 the 2025 Act TDS form named Form 26Q instead of Form 140:
//!   `the_form_follows_the_act_of_the_quarter`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::reports::{Outstandings, ReturnData};
use ledgerly_api::tds::rules::RateBasis;
use ledgerly_core::{Decimal, Outcome, Rate, VoucherId};
use s25_tds_fixture::*;
use time::macros::date;

fn two_deductions() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    post(&mut api, v);
    (dir, api)
}

fn outstandings(api: &Api, on: time::Date) -> Outstandings {
    match api.tds_outstandings(TaxKind::Tds, on).unwrap() {
        Outcome::Value(o) => o,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn ret(api: &Api, tax: TaxKind, year: i32, q: u8) -> ReturnData {
    match api.quarterly_return(tax, year, q).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn outstandings_show_how_many_days_each_deduction_is_overdue() {
    // provenance: derived — on 10-10-2025: 700.00 due 7-9-2025 is 33 days overdue (23 days left
    // in September + 10); 12,000.00 due 7-10-2025 is 3 days overdue. Total 12,700.00.
    let (_dir, api) = two_deductions();
    let o = outstandings(&api, date!(2025 - 10 - 10));
    assert_eq!(o.rows.len(), 2);
    assert_eq!(o.rows[0].overdue_days, Some(33));
    assert_eq!(o.rows[1].overdue_days, Some(3));
    assert_eq!(o.total_pending, rs(12_700));
    assert_eq!(
        o.by_section,
        vec![
            ("194C".to_owned(), rs(700)),
            ("194J(1)(a)".to_owned(), rs(12_000))
        ]
    );
}

#[test]
fn outstandings_leave_out_later_deductions_and_count_nothing_before_the_due_date() {
    // provenance: derived — on 31-8-2025 only the 1-8-2025 deduction exists; it is due 7-9-2025,
    // so 0 days overdue.
    let (_dir, api) = two_deductions();
    let o = outstandings(&api, date!(2025 - 08 - 31));
    assert_eq!(o.rows.len(), 1);
    assert_eq!(o.rows[0].overdue_days, Some(0));
    assert_eq!(o.total_pending, rs(700));
}

#[test]
fn the_second_quarter_lists_both_deductions_and_the_august_challan() {
    // provenance: derived — Q2 of 2025-26 is July to September. Row 1: Shah Builders, PAN
    // AAAFS1234K, 194C, 2%, 35,000.00, tax 700.00, paid with the August challan. Row 2: Rao
    // Consultants without PAN (PANNOTAVBL), 194J(1)(a), 20%, 60,000.00, tax 12,000.00, unpaid,
    // which is uncertain. One challan row of 700.00 for one deduction.
    let (_dir, mut api) = two_deductions();
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(3),
        )
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(3), "0510308", "00123", date!(2025 - 09 - 05))
        .unwrap();
    let data = ret(&api, TaxKind::Tds, 2025, 2);
    assert_eq!(data.form, "Form 26Q");
    assert_eq!(
        (data.from, data.to),
        (date!(2025 - 07 - 01), date!(2025 - 09 - 30))
    );
    assert_eq!(data.deductees.len(), 2);
    let first = &data.deductees[0];
    assert_eq!(
        (
            first.party_name.as_str(),
            first.pan.as_str(),
            first.section.as_str()
        ),
        ("Shah Builders", "AAAFS1234K", "194C")
    );
    assert_eq!(
        (first.rate, first.amount, first.tax),
        (Rate(Decimal::from(2)), rs(35_000), rs(700))
    );
    let paid = first.challan.as_ref().unwrap();
    assert_eq!(
        (paid.bsr_code.as_deref(), paid.challan_number.as_deref()),
        (Some("0510308"), Some("00123"))
    );
    let second = &data.deductees[1];
    assert_eq!(
        (
            second.pan.as_str(),
            second.section.as_str(),
            second.rate_basis
        ),
        ("PANNOTAVBL", "194J(1)(a)", RateBasis::NoPan)
    );
    assert_eq!(
        (second.rate, second.amount, second.tax),
        (Rate(Decimal::from(20)), rs(60_000), rs(12_000))
    );
    assert_eq!(second.challan, None);
    assert_eq!(data.challans.len(), 1);
    assert_eq!(
        (data.challans[0].amount, data.challans[0].deductions),
        (rs(700), 1)
    );
    assert_eq!(data.uncertain.len(), 1);
    assert!(
        data.uncertain[0].contains("not paid"),
        "{:?}",
        data.uncertain
    );
}

#[test]
fn a_catch_up_row_carries_the_earlier_bills() {
    // provenance: derived — the November bill of 29,000 taxes 1,07,000 in all (25,000 + 25,000 +
    // 28,000 + 29,000) for 2,140.00; Q3 (October to December) has that one row.
    let (_dir, mut api) = tds_file();
    for (id, on, r) in [
        (1, date!(2025 - 05 - 01), 25_000),
        (2, date!(2025 - 06 - 01), 25_000),
        (3, date!(2025 - 07 - 01), 28_000),
        (4, date!(2025 - 11 - 01), 29_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, r));
        post(&mut api, v);
    }
    let r = ret(&api, TaxKind::Tds, 2025, 3);
    assert_eq!(r.deductees.len(), 1);
    assert_eq!(
        (r.deductees[0].amount, r.deductees[0].tax),
        (rs(107_000), rs(2_140))
    );
    assert_eq!(ret(&api, TaxKind::Tds, 2025, 1).deductees, Vec::new());
}

#[test]
fn the_form_follows_the_act_of_the_quarter() {
    // provenance: derived — the product's pages: Form 140 / 143 from tax year 2026-27, Form 26Q /
    // 27EQ before.
    let (_dir, api) = tds_file();
    assert_eq!(ret(&api, TaxKind::Tds, 2026, 1).form, "Form 140");
    assert_eq!(ret(&api, TaxKind::Tcs, 2026, 1).form, "Form 143");
    assert_eq!(ret(&api, TaxKind::Tcs, 2025, 4).form, "Form 27EQ");
    assert!(
        api.quarterly_return(TaxKind::Tds, 2025, 5)
            .unwrap()
            .is_unsupported()
    );
    // Round s61 opened 2023-24 (Form 26Q): the refused quarter moved from Q1 of 2023-24 to Q4
    // of 2022-23, before Ledgerly's rules start.
    assert!(
        api.quarterly_return(TaxKind::Tds, 2022, 4)
            .unwrap()
            .is_unsupported()
    );
}
