//! Round s111: what a party with foreign bills has on account in the foreign-currency
//! outstandings.
//!
//! Provenance: `derived`. The amounts are added up in the currency they were entered in and in
//! rupees; nothing is converted and nothing is set against a bill. A party's Pending is then its
//! ledger's balance.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{Outcome, Paise, Period, SignedAmount};
use ledgerly_model::{BillRefKind, Books, LineForex, Scenario, Voucher};
use ledgerly_reports::forex::forex_gain_loss;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, ForexReport, Report, ReportFilter, ReportKind, ReportParams,
};
use s26_fixture::{
    BANK, DEBTOR, SALES, T_RECEIPT, T_SALES, bill, books_with_usd, fx, line, on_bill, on_line,
    paise, voucher, with_voucher,
};
use time::macros::date;

/// $1,000 sold at 74.00: 74,000.00 Dr on bill E1.
fn sale() -> Voucher {
    let owed = SignedAmount::dr(paise(7_400_000));
    let mut v = voucher(
        1,
        T_SALES,
        date!(2021 - 05 - 02),
        vec![
            line(DEBTOR, owed, vec![bill(BillRefKind::New, "E1", owed)]),
            line(SALES, SignedAmount::cr(paise(7_400_000)), Vec::new()),
        ],
    );
    v.rare.forex = vec![
        on_line(0, fx("1000", "74")),
        on_bill(0, 0, fx("1000", "74")),
    ]
    .into();
    v
}

/// `amount` paise received on account.
fn received(id: u64, amount: i64, forex: Vec<LineForex>) -> Voucher {
    let paid = SignedAmount::cr(paise(amount));
    let mut v = voucher(
        id,
        T_RECEIPT,
        date!(2021 - 05 - 10),
        vec![
            line(BANK, SignedAmount::dr(paise(amount)), Vec::new()),
            line(DEBTOR, paid, vec![bill(BillRefKind::OnAccount, "", paid)]),
        ],
    );
    v.rare.forex = forex.into();
    v
}

fn receivables(books: &Books) -> Report {
    let p = ReportParams {
        kind: ReportKind::Forex(ForexReport::Outstanding { receivable: true }),
        period: Period::new(date!(2021 - 04 - 01), date!(2021 - 05 - 31)).unwrap(),
        as_of: date!(2021 - 05 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    match forex_gain_loss(books, &p).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn dr(p: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(p)))
}

fn cr(p: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(Paise::new(p)))
}

#[test]
fn amounts_on_account_follow_the_bills_by_the_currency_they_were_entered_in() {
    // $100 at 75.00 = 7,500.00 and $50 at 76.00 = 3,800.00 on account in dollars: $150, 11,300.00.
    // 5,000.00 on account in rupees.
    let dollars = |amount, rate| {
        vec![
            on_line(1, fx(amount, rate)),
            on_bill(1, 0, fx(amount, rate)),
        ]
    };
    let mut b = with_voucher(books_with_usd(Vec::new()), sale());
    b = with_voucher(b, received(2, 750_000, dollars("100", "75")));
    b = with_voucher(b, received(3, 380_000, dollars("50", "76")));
    b = with_voucher(b, received(4, 500_000, Vec::new()));
    let r = receivables(&b);
    let labels: Vec<&str> = r.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["Overseas Buyer", "E1", "On account", "On account"]);
    // Pending: 74,000.00 - 11,300.00 - 5,000.00 = 57,700.00 Dr.
    assert_eq!(r.rows[0].cells[4], dr(5_770_000));
    assert_eq!(r.rows[1].cells[4], dr(7_400_000));
    // The company's currency first, then the dollars.
    assert_eq!(r.rows[2].cells[2], Cell::Empty);
    assert_eq!(r.rows[2].cells[4], cr(500_000));
    assert!(matches!(&r.rows[3].cells[2], Cell::Text(t) if t.contains("150")));
    assert_eq!(r.rows[3].cells[4], cr(1_130_000));
    assert_eq!(r.totals[4], dr(5_770_000));
}

#[test]
fn a_cancelled_receipt_is_not_on_account() {
    let mut cancelled = received(2, 500_000, Vec::new());
    cancelled.status = ledgerly_model::VoucherStatus::Cancelled;
    let b = with_voucher(books_with_usd(Vec::new()), sale());
    let r = receivables(&with_voucher(b, cancelled));
    assert_eq!(r.rows.len(), 2);
    assert_eq!(r.totals[4], dr(7_400_000));
}
