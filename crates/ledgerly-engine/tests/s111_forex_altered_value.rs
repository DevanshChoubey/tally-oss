//! Round s111: a payment line whose rupee value is what its bills are worth.
//!
//! Provenance: `derived` from the currency FAQ
//! (<https://help.tallysolutions.com/currency-in-tallyprime-faq/>, read 2026-12-25): two purchases
//! of $602.34 and $603.34 at 74.16 are paid together. 602.34 x 74.16 = 44,669.5344 -> 44,669.53;
//! 603.34 x 74.16 = 44,743.6944 -> 44,743.69; together 89,413.22, while 1,205.68 x 74.16 =
//! 89,413.2288 -> 89,413.23. The FAQ's fourth solution alters the value of the payment by hand.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests may unwrap and panic (engineering rule B2)"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::vouchers::post_voucher;
use ledgerly_model::{BillRefKind, Books, Voucher};
use s26_fixture::{
    BANK, CREDITOR, PURCHASE, T_PAYMENT, T_PURCHASE, bill, books_with_usd, fx, line, on_bill,
    on_line, paise, voucher, with_voucher,
};
use time::macros::date;

/// A purchase of `dollars` at 74.16, worth `value` paise, on bill `name`.
fn purchase(id: u64, name: &str, dollars: &str, value: i64) -> Voucher {
    let owed = SignedAmount::cr(paise(value));
    let mut v = voucher(
        id,
        T_PURCHASE,
        date!(2021 - 08 - 25),
        vec![
            line(CREDITOR, owed, vec![bill(BillRefKind::New, name, owed)]),
            line(PURCHASE, SignedAmount::dr(paise(value)), Vec::new()),
        ],
    );
    v.party = Some(CREDITOR);
    v.rare.forex = vec![
        on_line(0, fx(dollars, "74.16")),
        on_bill(0, 0, fx(dollars, "74.16")),
    ]
    .into();
    v
}

fn bought() -> Books {
    let b = books_with_usd(Vec::new());
    let b = with_voucher(b, purchase(1, "P1", "602.34", 4_466_953));
    with_voucher(b, purchase(2, "P2", "603.34", 4_474_369))
}

/// The payment of both bills, `value` paise in all, the bills worth `first` and `second`.
fn payment(value: i64, first: i64, second: i64) -> Voucher {
    let against = |name, value| bill(BillRefKind::Against, name, SignedAmount::dr(paise(value)));
    let mut v = voucher(
        3,
        T_PAYMENT,
        date!(2021 - 09 - 10),
        vec![
            line(BANK, SignedAmount::cr(paise(value)), Vec::new()),
            line(
                CREDITOR,
                SignedAmount::dr(paise(value)),
                vec![against("P1", first), against("P2", second)],
            ),
        ],
    );
    v.rare.forex = vec![
        on_line(1, fx("1205.68", "74.16")),
        on_bill(1, 0, fx("602.34", "74.16")),
        on_bill(1, 1, fx("603.34", "74.16")),
    ]
    .into();
    v
}

#[test]
fn the_faq_payment_posts_at_what_its_bills_are_worth() {
    // 44,669.53 + 44,743.69 = 89,413.22.
    let posted = post_voucher(payment(8_941_322, 4_466_953, 4_474_369), &bought());
    assert!(matches!(posted, Ok(Outcome::Value(_))), "{posted:?}");
}

#[test]
fn any_other_value_is_still_refused() {
    // A paisa less than the bills are worth, taken off the second bill, which is then not worth
    // its dollars at the rate.
    let posted = post_voucher(payment(8_941_321, 4_466_953, 4_474_368), &bought());
    assert!(
        matches!(&posted, Err(EngineError::Invalid { field, .. }) if field == "forex amount"),
        "{posted:?}"
    );
}
