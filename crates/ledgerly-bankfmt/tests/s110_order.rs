//! Round s110: the order of a statement's lines is settled by its running balances, never guessed.
//!
//! Provenance `derived`: a running balance is the one before it plus the credit less the debit, and
//! each expected balance is worked out by hand beside its lines. Amounts are paise.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_bankfmt::order::settle_order;
use ledgerly_bankfmt::{BankFmtError, RawLine, RawStatement};
use ledgerly_core::{Date, Month, Paise};

/// A line of April 2026: `change` is a credit when positive, a debit when negative.
fn line(row: u32, day: u8, change: i64, balance: Option<i64>) -> RawLine {
    RawLine {
        row,
        date: Date::from_calendar_date(2026, Month::April, day).unwrap(),
        value_date: None,
        description: format!("line {row}"),
        reference: None,
        debit: Paise::new((-change).max(0)),
        credit: Paise::new(change.max(0)),
        balance: balance.map(Paise::new),
        raw: Vec::new(),
    }
}

fn file(lines: Vec<RawLine>) -> RawStatement {
    RawStatement {
        format_id: "fictional".to_owned(),
        account_hint: None,
        opening: None,
        closing: None,
        lines,
    }
}

fn rows(raw: &RawStatement) -> Vec<u32> {
    raw.lines.iter().map(|l| l.row).collect()
}

fn refusal(raw: RawStatement) -> String {
    match settle_order(raw) {
        Err(e @ BankFmtError::Format { .. }) => e.to_string(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn an_oldest_first_file_stays_as_it_is() {
    // 150000 - 50000 = 100000 opening; 150000 - 30000 = 120000 closing.
    let out = settle_order(file(vec![
        line(2, 5, 50_000, Some(150_000)),
        line(3, 12, -30_000, Some(120_000)),
    ]))
    .unwrap();
    assert_eq!(rows(&out), vec![2, 3]);
    assert_eq!(out.opening, Some(Paise::new(100_000)));
    assert_eq!(out.closing, Some(Paise::new(120_000)));
}

#[test]
fn a_newest_first_file_is_turned_over_and_keeps_its_row_numbers() {
    // From the last line up: 100000 + 50000 = 150000 (row 4), - 30000 = 120000 (row 3),
    // - 1000 = 119000 (row 2). Rows 2 and 3 share a day, so only the balances order them.
    let out = settle_order(file(vec![
        line(2, 12, -1_000, Some(119_000)),
        line(3, 12, -30_000, Some(120_000)),
        line(4, 5, 50_000, Some(150_000)),
    ]))
    .unwrap();
    assert_eq!(rows(&out), vec![4, 3, 2]);
    assert_eq!(out.opening, Some(Paise::new(100_000)));
    assert_eq!(out.closing, Some(Paise::new(119_000)));
}

/// Two lines that undo each other add up both ways: down, 100000 + 10000 = 110000, - 10000 =
/// 100000; up, 110000 - 10000 = 100000, + 10000 = 110000.
fn both_ways(first: u8, second: u8) -> RawStatement {
    file(vec![
        line(2, first, 10_000, Some(110_000)),
        line(3, second, -10_000, Some(100_000)),
    ])
}

#[test]
fn balances_that_add_up_both_ways_are_ordered_by_the_dates() {
    let down = settle_order(both_ways(5, 6)).unwrap();
    assert_eq!(rows(&down), vec![2, 3]);
    assert_eq!(down.opening, Some(Paise::new(100_000)));
    assert_eq!(down.closing, Some(Paise::new(100_000)));
    let up = settle_order(both_ways(6, 5)).unwrap();
    assert_eq!(rows(&up), vec![3, 2]);
    assert_eq!(up.opening, Some(Paise::new(110_000)));
    assert_eq!(up.closing, Some(Paise::new(110_000)));
}

#[test]
fn balances_that_add_up_both_ways_on_one_day_are_refused_naming_the_order() {
    let why = refusal(both_ways(5, 5));
    assert!(why.contains("the order of the lines is not clear"), "{why}");
}

#[test]
fn dates_that_run_against_the_balances_are_refused() {
    // Up: 100000 + 50000 = 150000 (row 3), - 30000 = 120000 (row 2); but row 2 is the older date.
    let why = refusal(file(vec![
        line(2, 5, -30_000, Some(120_000)),
        line(3, 12, 50_000, Some(150_000)),
    ]));
    assert!(why.contains("the order of the lines is not clear"), "{why}");
}

#[test]
fn balances_that_add_up_neither_way_keep_the_order_for_the_statement_check() {
    // Down: 150000 - 30000 = 120000, not 119900. Up: 119900 + 30000 = 149900 opening, 119900,
    // + 50000 = 169900, not 150000.
    let out = settle_order(file(vec![
        line(2, 5, 50_000, Some(150_000)),
        line(3, 12, -30_000, Some(119_900)),
    ]))
    .unwrap();
    assert_eq!(rows(&out), vec![2, 3]);
    assert_eq!(out.opening, Some(Paise::new(100_000)));
}

#[test]
fn a_file_without_running_balances_is_put_in_date_order() {
    // Newest first, two lines on the 12th: turned over, so row 3 comes before row 2.
    let mut raw = file(vec![
        line(2, 12, -1_000, None),
        line(3, 12, -30_000, None),
        line(4, 5, 50_000, None),
    ]);
    raw.opening = Some(Paise::new(100_000));
    raw.closing = Some(Paise::new(119_000));
    let out = settle_order(raw).unwrap();
    assert_eq!(rows(&out), vec![4, 3, 2]);
    assert_eq!(out.opening, Some(Paise::new(100_000)));
    assert_eq!(out.closing, Some(Paise::new(119_000)));
}
