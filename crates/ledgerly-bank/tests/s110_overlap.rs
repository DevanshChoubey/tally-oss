//! Round s110: which lines two statements of one account both list.
//!
//! Provenance `derived`: the lines are written here and which of them are one transaction follows
//! from the account's running balance, worked out by hand beside each file (amounts in paise). The
//! product's documentation describes no overlap, so there is nothing observed to compare with.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_bank::overlap::{Repeat, repeated_lines};
use ledgerly_bank::statement::{BankStatement, check_statement};
use ledgerly_bankfmt::{RawLine, RawStatement};
use ledgerly_core::{Date, LedgerId, Month, Paise};

/// (day of April 2026, change in paise, reference); the rows are 1, 2, 3 and so on.
type Line = (u8, i64, Option<&'static str>);

fn statement(format: &str, opening: i64, closing: i64, lines: &[Line]) -> BankStatement {
    let lines = lines
        .iter()
        .zip(1_u32..)
        .map(|((day, change, reference), row)| RawLine {
            row,
            date: Date::from_calendar_date(2026, Month::April, *day).unwrap(),
            value_date: None,
            description: "fictional".to_owned(),
            reference: reference.map(str::to_owned),
            debit: Paise::new((-change).max(0)),
            credit: Paise::new((*change).max(0)),
            balance: None,
            raw: Vec::new(),
        })
        .collect();
    let raw = RawStatement {
        format_id: format.to_owned(),
        account_hint: None,
        opening: Some(Paise::new(opening)),
        closing: Some(Paise::new(closing)),
        lines,
    };
    check_statement(raw, b"fictional", LedgerId(7), &[]).unwrap()
}

fn csv(opening: i64, closing: i64, lines: &[Line]) -> BankStatement {
    statement("csv", opening, closing, lines)
}

#[test]
fn the_tail_of_one_file_is_the_head_of_the_next() {
    // First: 100000 + 50000 = 150000, - 11800 = 138200. Second: 150000 - 11800 = 138200,
    // - 11800 = 126400. The charge of the 15th leaves 138200 in both; that of the 28th is new.
    let first = csv(100_000, 138_200, &[(2, 50_000, None), (15, -11_800, None)]);
    let second = csv(
        150_000,
        126_400,
        &[(15, -11_800, None), (28, -11_800, None)],
    );
    assert_eq!(
        repeated_lines(&second, &first),
        BTreeMap::from([(1, Repeat::Same(2))])
    );
}

#[test]
fn a_second_equal_charge_on_the_same_day_is_new_when_the_balance_goes_on() {
    // First closes at 138200 on the 15th. Second opens there: 138200 - 11800 = 126400, so its
    // charge of the 15th comes after the first file's last line.
    let first = csv(100_000, 138_200, &[(2, 50_000, None), (15, -11_800, None)]);
    let second = csv(138_200, 126_400, &[(15, -11_800, None)]);
    assert_eq!(repeated_lines(&second, &first), BTreeMap::new());
}

#[test]
fn two_equal_charges_pair_with_the_two_charges_they_are() {
    // 150000 - 11800 = 138200, - 11800 = 126400, both on the 15th.
    let first = csv(
        150_000,
        126_400,
        &[(15, -11_800, None), (15, -11_800, None)],
    );
    // The whole day again, and 126400 + 5000 = 131400.
    let whole = csv(
        150_000,
        131_400,
        &[(15, -11_800, None), (15, -11_800, None), (16, 5_000, None)],
    );
    assert_eq!(
        repeated_lines(&whole, &first),
        BTreeMap::from([(1, Repeat::Same(1)), (2, Repeat::Same(2))])
    );
    // From the middle of the day: 138200 - 11800 = 126400 is the second charge.
    let half = csv(138_200, 131_400, &[(15, -11_800, None), (16, 5_000, None)]);
    assert_eq!(
        repeated_lines(&half, &first),
        BTreeMap::from([(1, Repeat::Same(2))])
    );
}

/// 100000 - 11800 = 88200, + 11800 = 100000: a charge and its return on the 15th.
fn charge_and_return(references: [Option<&'static str>; 2]) -> [Line; 2] {
    let [charge, back] = references;
    [(15, -11_800, charge), (15, 11_800, back)]
}

#[test]
fn lines_that_leave_the_same_balances_twice_are_unclear_without_a_reference() {
    // The second file opens with the balance the first closes with, on the same day, so it may go
    // on after the first; its first two lines also leave the balances the first file's do.
    let first = csv(100_000, 100_000, &charge_and_return([None, None]));
    let [charge, back] = charge_and_return([None, None]);
    let second = csv(100_000, 99_000, &[charge, back, (16, -1_000, None)]);
    assert_eq!(
        repeated_lines(&second, &first),
        BTreeMap::from([(1, Repeat::Unclear(vec![1])), (2, Repeat::Unclear(vec![2])),])
    );
}

#[test]
fn the_reference_settles_what_the_balances_do_not() {
    let first = csv(
        100_000,
        100_000,
        &charge_and_return([Some("A1"), Some("A2")]),
    );
    let [charge, back] = charge_and_return([Some("A1"), Some("A2")]);
    let same = csv(100_000, 99_000, &[charge, back, (16, -1_000, Some("A3"))]);
    assert_eq!(
        repeated_lines(&same, &first),
        BTreeMap::from([(1, Repeat::Same(1)), (2, Repeat::Same(2))])
    );
    let [charge, back] = charge_and_return([Some("B1"), Some("B2")]);
    let other = csv(100_000, 99_000, &[charge, back, (16, -1_000, Some("A3"))]);
    assert_eq!(repeated_lines(&other, &first), BTreeMap::new());
}

#[test]
fn a_line_the_bank_added_later_does_not_hide_the_lines_both_files_have() {
    // First: 100000 + 50000 = 150000, - 11800 = 138200, - 2000 = 136200.
    let first = csv(
        100_000,
        136_200,
        &[(14, 50_000, None), (15, -11_800, None), (16, -2_000, None)],
    );
    // Later the bank lists 700 more on the 15th: 150000, - 700 = 149300, - 11800 = 137500,
    // - 2000 = 135500, - 500 = 135000.
    let later = csv(
        100_000,
        135_000,
        &[
            (14, 50_000, None),
            (15, -700, None),
            (15, -11_800, None),
            (16, -2_000, None),
            (17, -500, None),
        ],
    );
    // Row 1 leaves 150000 in both. Both files list the whole of the 15th with one charge of 11800.
    // The first file may stop in the middle of the 16th, so row 4 is not certain.
    assert_eq!(
        repeated_lines(&later, &first),
        BTreeMap::from([
            (1, Repeat::Same(1)),
            (3, Repeat::Same(2)),
            (4, Repeat::Unclear(vec![3])),
        ])
    );
}

#[test]
fn files_of_two_formats_are_compared_without_their_references() {
    // One file gives the customer's reference and the other the bank's.
    let first = csv(150_000, 138_200, &[(15, -11_800, Some("CUST1"))]);
    let second = statement(
        "mt940",
        150_000,
        137_700,
        &[(15, -11_800, Some("BK9")), (16, -500, None)],
    );
    assert_eq!(
        repeated_lines(&second, &first),
        BTreeMap::from([(1, Repeat::Same(1))])
    );
}

#[test]
fn statements_of_other_days_share_nothing() {
    let first = csv(150_000, 138_200, &[(15, -11_800, Some("A1"))]);
    let second = csv(150_000, 138_200, &[(20, -11_800, Some("A1"))]);
    assert_eq!(repeated_lines(&second, &first), BTreeMap::new());
}
