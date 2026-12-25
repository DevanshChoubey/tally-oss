//! Round s111: an expiry given as a period after the date of manufacture.
//!
//! Provenance: derived. "Three months from the date of manufacture"
//! (<https://help.tallysolutions.com/docs/te9rel66/Voucher_Entry/Advanced_Voucher_Entry/Using_Mfg.htm>,
//! read 2026-12-25), counted by the calendar: the same day three months on.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Date;
use ledgerly_model::shelf_life::ShelfLife;
use time::macros::date;

fn end(period: &str, mfg: Date) -> Result<Date, String> {
    ShelfLife::parse(period).unwrap().expiry(mfg)
}

// derived: 15 January + 3 months = 15 April; + 12 months or 1 year = 15 January of the next year;
// 1 November + 90 days: 29 left in November, 31 in December, 30 more is 30 January; 2 weeks = 14 days.
#[test]
fn a_period_ends_on_the_day_it_names() {
    let mfg = date!(2026 - 01 - 15);
    assert_eq!(end("3 months", mfg), Ok(date!(2026 - 04 - 15)));
    assert_eq!(end("3 Months", mfg), Ok(date!(2026 - 04 - 15)));
    assert_eq!(end("12 month", mfg), Ok(date!(2027 - 01 - 15)));
    assert_eq!(end(" 1 year ", mfg), Ok(date!(2027 - 01 - 15)));
    assert_eq!(end("2 weeks", mfg), Ok(date!(2026 - 01 - 29)));
    assert_eq!(
        end("90 days", date!(2026 - 11 - 01)),
        Ok(date!(2027 - 01 - 30))
    );
    // Across a year end: November + 2 months is January.
    assert_eq!(
        end("2 months", date!(2026 - 11 - 10)),
        Ok(date!(2027 - 01 - 10))
    );
}

// derived: February 2027 has 28 days and 2027 is no leap year, so neither end exists; the 30th of
// November + 1 month is the 30th of December, which does.
#[test]
fn a_day_the_month_does_not_have_is_refused() {
    let said = end("3 months", date!(2026 - 11 - 30)).unwrap_err();
    assert!(said.contains("February 2027 has no day 30"), "{said}");
    assert!(end("3 years", date!(2024 - 02 - 29)).is_err());
    assert_eq!(
        end("4 years", date!(2024 - 02 - 29)),
        Ok(date!(2028 - 02 - 29))
    );
    assert_eq!(
        end("1 month", date!(2026 - 11 - 30)),
        Ok(date!(2026 - 12 - 30))
    );
}

#[test]
fn other_text_is_not_a_period() {
    for text in [
        "",
        "3",
        "months",
        "0 months",
        "-3 months",
        "3 moons",
        "31-03-2027",
        "1.5 years",
    ] {
        assert_eq!(ShelfLife::parse(text), None, "{text}");
    }
}
