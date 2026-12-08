//! Round s26: the outstanding report and a bill raised in a foreign currency.
//!
//! The currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30) shows a $10,000 sale at 74.16 received at 76 in Party Outstanding as 18,400 of
//! Forex Gain/Loss, not as a bill still owed. This report has no forex column, so for a party
//! with a bill in a foreign currency it says it cannot show it (the report in the foreign
//! currency does) instead of listing the 18,400 as an ordinary credit bill.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{Outcome, Period, SignedAmount};
use ledgerly_model::{BillRefKind, Books, Scenario};
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s26_fixture::{
    BANK, DEBTOR, SALES, T_RECEIPT, T_SALES, USD, bill, books_with_usd, fx, line, on_bill, on_line,
    paise, rates, voucher, with_voucher,
};
use time::macros::date;

/// derived: $10,000 at 74.16 = 741,600.00 Dr, received at 76 = 760,000.00 Cr.
fn faq_books() -> Books {
    let b = books_with_usd(vec![rates(
        date!(2021 - 04 - 01),
        Some("74.16"),
        None,
        None,
    )]);
    let mut sale = voucher(
        1,
        T_SALES,
        date!(2021 - 05 - 02),
        vec![
            line(
                DEBTOR,
                SignedAmount::dr(paise(74_160_000)),
                vec![bill(
                    BillRefKind::New,
                    "E1",
                    SignedAmount::dr(paise(74_160_000)),
                )],
            ),
            line(SALES, SignedAmount::cr(paise(74_160_000)), Vec::new()),
        ],
    );
    sale.party = Some(DEBTOR);
    sale.rare.forex = vec![
        on_line(0, fx("10000", "74.16")),
        on_bill(0, 0, fx("10000", "74.16")),
    ]
    .into();
    let mut receipt = voucher(
        2,
        T_RECEIPT,
        date!(2021 - 05 - 05),
        vec![
            line(BANK, SignedAmount::dr(paise(76_000_000)), Vec::new()),
            line(
                DEBTOR,
                SignedAmount::cr(paise(76_000_000)),
                vec![bill(
                    BillRefKind::Against,
                    "E1",
                    SignedAmount::cr(paise(76_000_000)),
                )],
            ),
        ],
    );
    receipt.rare.forex = vec![
        on_line(1, fx("10000", "76")),
        on_bill(1, 0, fx("10000", "76")),
    ]
    .into();
    let _ = USD;
    with_voucher(with_voucher(b, sale), receipt)
}

#[test]
fn a_party_with_a_dollar_bill_is_not_listed_as_an_ordinary_bill() {
    let p = ReportParams {
        kind: ReportKind::Outstanding { receivable: true },
        period: Period::new(date!(2021 - 04 - 01), date!(2021 - 05 - 31)).unwrap(),
        as_of: date!(2021 - 05 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    match outstanding(&faq_books(), &p, true).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("foreign currency"), "{u:?}"),
        Outcome::Value(r) => panic!("expected Unsupported, got {r:?}"),
    }
}
