//! S50: TDS on a voucher with amounts in a foreign currency is refused with the law's reason
//! until the rate the law names is kept.
//!
//! Source: Income-tax Rules, rule 207(1) and (3)(b) (incometaxindia.gov.in/w/rule-207-1, read
//! 2026-12-07 in the browser pane by round s49): for income payable in foreign currency, "the
//! rate of exchange for calculation of the value in rupees shall be the telegraphic transfer
//! buying rate of such currency as on the date on which such tax is required to be deducted"
//! (the State Bank of India's). The books keep no such rate, and working TDS on the voucher's own
//! rate would put a figure on the wrong rate whenever they differ; before this round the TDS was
//! applied on the rupee amount and the party's foreign amount was left stale, so the voucher was
//! refused only later by the engine (`forex_vouchers.rs` `check_entry`) with an unrelated reason.
//!
//! Every company and figure here is a fictional fixture.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_core::{CurrencyId, Decimal, Outcome, Rate};
use ledgerly_model::{ForexAmount, ForexTarget, LineForex};
use s25_tds_fixture::*;
use time::macros::date;

/// A contract bill of USD 1,000 at 83 (Rs 83,000) crediting the builder in dollars.
fn dollar_bill() -> ledgerly_model::Voucher {
    let mut v = journal(1, date!(2026 - 06 - 10), CONTRACT, BUILDER, 83_000);
    v.rare.forex = vec![LineForex {
        target: ForexTarget::Line(1),
        amount: ForexAmount {
            currency: CurrencyId(1),
            amount: Decimal::new(1000, 0),
            rate: Rate(Decimal::new(83, 0)),
        },
    }]
    .into();
    v
}

// provenance: derived: rule 207 (module docs) values the sum at a rate the books do not keep.
#[test]
fn tds_on_a_party_in_a_foreign_currency_is_refused_with_rule_207() {
    let (_dir, api) = tds_file();
    match api.apply_tds(dollar_bill()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("rule 207"), "{u:?}");
            assert!(
                u.reason.contains("telegraphic transfer buying rate"),
                "{u:?}"
            );
        }
        Outcome::Value(v) => panic!("TDS applied: {:?} {:?}", v.ledger_lines, v.rare.forex),
    }
    match api.tds_working(&dollar_bill()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("rule 207"), "{u:?}"),
        Outcome::Value(w) => panic!("working given: {w:?}"),
    }
}

// provenance: derived: the same bill in rupees only still gets its TDS (regression guard).
#[test]
fn the_same_bill_in_rupees_still_gets_its_tds() {
    let (_dir, api) = tds_file();
    let mut v = dollar_bill();
    v.rare.forex = Vec::new().into();
    let applied = applied(&api, v);
    assert!(amount_on(&applied, TDS_CONTRACT).is_some(), "{applied:?}");
}
