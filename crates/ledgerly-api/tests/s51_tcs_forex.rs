//! S51: TCS on a voucher holding amounts in a foreign currency.
//!
//! `apply_tcs` takes the earlier TCS lines off before working the tax again, and adds the tax to
//! the buyer's rupee amount. Before round s51 the foreign amounts kept their old line positions
//! when a line before them was taken off (so a dollar figure ended up on whatever line moved into
//! its place), and a buyer line held in dollars got the tax in rupees with its dollar figure left
//! as typed. Now the foreign amounts follow their lines; a foreign amount on the TCS line itself,
//! or a buyer line in a foreign currency whose rupee amount the tax changes, is refused with its
//! own reason (how the foreign amount moves with the tax is not built).
//!
//! The figures follow `s25_tds_voucher.rs` `scrap_sale_collects_one_percent_on_the_amount_payable`
//! (Income-tax Act 1961 s.206C(1)(vi), 1% on scrap of the amount payable, 1,18,000 -> 1,180.00).
//! Every company and figure here is a fictional fixture.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

mod s25_tds_fixture;

use ledgerly_core::{CurrencyId, Decimal, Outcome, Rate, SignedAmount};
use ledgerly_model::{BaseVoucherKind, ForexAmount, ForexTarget, LineForex, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

fn dollars(target: ForexTarget, amount: Decimal) -> LineForex {
    LineForex {
        target,
        amount: ForexAmount {
            currency: CurrencyId(1),
            amount,
            rate: Rate(Decimal::new(100, 0)),
        },
    }
}

/// A scrap sale already carrying its TCS line, placed before the goods line.
fn sale_with_tcs_line_first(forex: Vec<LineForex>) -> Voucher {
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(119_180))),
            line(TCS_ANY, SignedAmount::cr(rs(1_180))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    v.rare.forex = forex.into();
    v
}

fn the_line_of(v: &Voucher, target: ForexTarget) -> ledgerly_core::LedgerId {
    let ForexTarget::Line(i) = target else {
        panic!("not a line target: {target:?}");
    };
    v.ledger_lines[usize::try_from(i).unwrap()].ledger
}

// provenance: derived: the goods line's USD 1,000 at 100 (1,00,000) sits on line 2, after the
// TCS line on line 1. Working TCS again takes line 1 off (the goods line moves to 1, IGST to 2)
// and adds the TCS line at the end; the dollars belong to the goods line throughout.
#[test]
fn a_foreign_amount_stays_on_its_line_when_the_tcs_line_before_it_is_worked_again() {
    let (_dir, api) = tds_file();
    let v = sale_with_tcs_line_first(vec![dollars(ForexTarget::Line(2), Decimal::new(1000, 0))]);
    let out = match api.apply_tcs(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(out.rare.forex.len(), 1, "{:?}", out.rare.forex);
    assert_eq!(
        the_line_of(&out, out.rare.forex[0].target),
        SCRAP_SALES,
        "{out:?}"
    );
    assert_eq!(amount_on(&out, TCS_ANY), Some(SignedAmount::cr(rs(1_180))));
}

// provenance: derived: a dollar figure on the TCS line itself has no line to go to once the
// line is taken off to be worked again.
#[test]
fn a_foreign_amount_on_the_tcs_line_is_refused_with_its_own_reason() {
    let (_dir, api) = tds_file();
    let v = sale_with_tcs_line_first(vec![dollars(ForexTarget::Line(1), Decimal::new(1180, 2))]);
    match api.apply_tcs(v).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("foreign currency"), "{u:?}");
            assert!(u.reason.contains("TCS line"), "{u:?}");
        }
        Outcome::Value(v) => panic!("TCS worked again: {:?} {:?}", v.ledger_lines, v.rare.forex),
    }
}

// provenance: derived: the buyer owes USD 1,180 at 100 (1,18,000); 1% TCS takes the buyer's
// rupees to 1,19,180 while the dollars would stay 1,180 (1,18,000 at 100), so the foreign
// figure would no longer be the line's amount.
#[test]
fn tcs_on_a_buyer_held_in_a_foreign_currency_is_refused() {
    let (_dir, api) = tds_file();
    let mut v = voucher(
        1,
        BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, SignedAmount::cr(rs(100_000))),
            line(IGST, SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    v.rare.forex = vec![dollars(ForexTarget::Line(0), Decimal::new(1180, 0))].into();
    match api.apply_tcs(v).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("foreign currency"), "{u:?}"),
        Outcome::Value(v) => panic!("TCS applied: {:?} {:?}", v.ledger_lines, v.rare.forex),
    }
}

// provenance: derived: the buyer's USD 1,191.80 at 100 is its 1,19,180.00 with the TCS already
// in; working the same TCS again leaves the buyer at 1,19,180.00, so the voucher comes back as
// it was (regression guard: a re-save is not refused).
#[test]
fn a_buyer_in_dollars_already_carrying_the_same_tcs_is_left_as_it_was() {
    let (_dir, api) = tds_file();
    let v = sale_with_tcs_line_first(vec![dollars(
        ForexTarget::Line(0),
        Decimal::new(119_180, 2),
    )]);
    let out = match api.apply_tcs(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        amount_on(&out, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(119_180)))
    );
    assert_eq!(the_line_of(&out, out.rare.forex[0].target), SCRAP_BUYER);
    assert_eq!(out.rare.forex[0].amount.amount, Decimal::new(119_180, 2));
}
