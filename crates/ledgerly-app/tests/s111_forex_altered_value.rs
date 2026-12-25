//! Round s111: a rupee value typed after the rate of exchange, `$1205.68 @ 74.16 = 89413.22`.
//!
//! Provenance: `derived` from the currency FAQ's fourth solution
//! (<https://help.tallysolutions.com/currency-in-tallyprime-faq/>, read 2026-12-25), where the
//! value of a payment is altered by hand so that its two bills, 44,669.53 and 44,743.69, add up:
//! 89,413.22. Without it the text is worth 1,205.68 x 74.16 = 89,413.2288 -> 89,413.23.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::screens::voucher_entry::{eval_amount, parse_forex};
use ledgerly_core::{Decimal, Paise};

#[test]
fn the_value_typed_after_the_rate_is_the_amount() {
    assert_eq!(eval_amount("$1205.68 @ 74.16"), Ok(Paise::new(8_941_323)));
    assert_eq!(
        eval_amount("$1205.68 @ 74.16 = 89,413.22"),
        Ok(Paise::new(8_941_322))
    );
    // The dollars and the rate stay as typed.
    let read = parse_forex("$1205.68 @ 74.16 = 89413.22").unwrap().unwrap();
    assert_eq!(read.amount, Decimal::new(120_568, 2));
    assert_eq!(read.rate.0, Decimal::new(7_416, 2));
}

#[test]
fn a_value_that_is_no_amount_is_refused() {
    for text in ["$5 @ 74 =", "$5 @ 74 = x", "$5 @ 74 = 0", "$5 @ 74 = 1.234"] {
        assert!(eval_amount(text).is_err(), "{text}");
    }
}
