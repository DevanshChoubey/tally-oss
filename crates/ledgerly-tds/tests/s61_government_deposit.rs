//! Round s61: the deposit due date of tax deducted or collected by an office of the Government.
//!
//! provenance: derived from the rules' texts, read 2026-12-08 in the built-in browser:
//! Income-tax Rules 1962 r.30(1) (wm.incometaxindia.gov.in/w/rule-30-7) for TDS and r.37CA(1)
//! (wm.incometaxindia.gov.in/w/rule-37ca) for TCS, and Income-tax Rules 2026 r.218(1)
//! (incometaxindia.gov.in/income-tax-rule-2026) for both under the 2025 Act. An office of the
//! Government pays, by clause (a), on the same day where the tax is paid without an income-tax
//! challan and, by clause (b), within seven days from the end of the month of the deduction or
//! collection where it is paid with one. Sub-rule (1) has no March exception (that is
//! sub-rule (2)'s, for deductors other than the Government).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Outcome;
use ledgerly_tds::government_deposit_due_date;
use time::macros::date;

#[test]
fn without_a_challan_the_tax_is_due_the_same_day() {
    for tcs in [false, true] {
        for d in [
            date!(2023 - 08 - 14),
            date!(2025 - 03 - 31),
            date!(2026 - 06 - 15),
        ] {
            assert_eq!(
                government_deposit_due_date(d, tcs, false).unwrap(),
                Outcome::Value(d)
            );
        }
    }
}

#[test]
fn with_a_challan_it_is_due_seven_days_after_the_month_march_included() {
    for tcs in [false, true] {
        let due = |d| government_deposit_due_date(d, tcs, true).unwrap();
        assert_eq!(
            due(date!(2023 - 08 - 14)),
            Outcome::Value(date!(2023 - 09 - 07))
        );
        // No 30 April for March: r.30(1)(b) and r.218(1)(b) are seven days after the month.
        assert_eq!(
            due(date!(2024 - 03 - 31)),
            Outcome::Value(date!(2024 - 04 - 07))
        );
        assert_eq!(
            due(date!(2026 - 12 - 31)),
            Outcome::Value(date!(2027 - 01 - 07))
        );
        assert_eq!(
            due(date!(2027 - 03 - 10)),
            Outcome::Value(date!(2027 - 04 - 07))
        );
    }
}

#[test]
fn before_2023_24_it_is_refused() {
    for challan in [false, true] {
        assert!(
            government_deposit_due_date(date!(2023 - 03 - 31), false, challan)
                .unwrap()
                .is_unsupported()
        );
    }
}
