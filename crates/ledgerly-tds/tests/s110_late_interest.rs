//! S110: interest on tax deposited late.
//!
//! Provenance: `derived` by hand from s.398(3)(a)(ii) of the Income-tax Act 2025, 1.5% for every
//! month or part of a month, and `published`: ICAI, Direct Tax Laws chapter 13, illustration 16
//! and its footnote (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, read 2026-12-21).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_tds::{LateInterest, late_payment_interest};
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn worked(tax: Paise, deducted: Date, paid: Date) -> LateInterest {
    match late_payment_interest(tax, deducted, paid).unwrap() {
        Outcome::Value(i) => i,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn icai_illustration_16_and_its_footnote() {
    // published: 11,000 deducted on 28-2-2027 and deposited on 22-6-2027: 1.5% for 4 months is
    // 660; the processing cell counts 5 months: 11,000 x 7.5% = 825.
    let i = worked(rs(11_000), date!(2027 - 02 - 28), date!(2027 - 06 - 22));
    assert_eq!((i.months_from_day, i.from_day), (4, rs(660)));
    assert_eq!((i.calendar_months, i.by_calendar), (5, rs(825)));
}

#[test]
fn the_two_counts_agree_when_the_last_month_is_begun() {
    // derived: 12,000 deducted on 18-9-2026, paid on 21-12-2026: three months to 18 December and
    // a part, 4; the calendar months are September to December, 4. 12,000 x 6% = 720.
    let i = worked(rs(12_000), date!(2026 - 09 - 18), date!(2026 - 12 - 21));
    assert_eq!((i.months_from_day, i.from_day), (4, rs(720)));
    assert_eq!((i.calendar_months, i.by_calendar), (4, rs(720)));
}

#[test]
fn a_whole_month_to_the_day_is_one_month() {
    // derived: 18-9 to 18-10 is one month from the day, two calendar months: 1,000 x 1.5% = 15
    // and x 3% = 30.
    let i = worked(rs(1_000), date!(2026 - 09 - 18), date!(2026 - 10 - 18));
    assert_eq!((i.from_day, i.by_calendar), (rs(15), rs(30)));
}

#[test]
fn tax_of_the_1961_act_is_refused() {
    let o = late_payment_interest(rs(1_000), date!(2026 - 03 - 31), date!(2026 - 06 - 01)).unwrap();
    assert!(matches!(o, Outcome::Unsupported(_)), "{o:?}");
}
