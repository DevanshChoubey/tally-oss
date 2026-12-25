//! S111: the Cash/Bank Summary.
//!
//! Sources, read 2026-12-25: help.tallysolutions.com/cash-bank-book-tally/ (the screen) and
//! `docs/te9rel65/Creating_Masters/Accounts_Info/Intro_Groups.htm` ("An account under Cash-in-hand
//! group or Bank Accounts/Bank OCC A/c group is printed as a separate Cash Book": the ledgers).
//!
//! Provenance: `derived` from the vouchers of `tests/s26_fixture`, April to September 2026:
//!
//! ```text
//! Cash          50,000 Dr   Cr 30,000 + 10,000 + 5,000 = 45,000                       5,000 Dr
//! First Bank  1,50,000 Dr   Dr 2,00,000 + 1,00,000 + 5,000 = 3,05,000   Cr 60,000  3,95,000 Dr
//! Overdraft          -      Cr 20,000                                                20,000 Cr
//! Together    2,00,000 Dr   Dr 3,05,000   Cr 1,25,000                              3,80,000 Dr
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, Period, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Books, Scenario};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::cash_bank_book::cash_bank_book;
use ledgerly_reports::{Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn cr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(n)))
}

fn asked() -> ReportParams {
    let kind = ReportKind::Analysis(AnalysisKind::CashBankBook);
    params(kind, Detail::Condensed)
}

fn run(b: &Books, p: &ReportParams) -> Report {
    match cash_bank_book(b, p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

#[test]
fn cash_bank_and_overdraft_ledgers_are_listed_with_their_balances() {
    let report = run(&books(), &asked());
    let keys: Vec<_> = report.rows.iter().map(|r| r.key.clone().unwrap()).collect();
    assert_eq!(
        keys,
        [
            DrillKey::Group(CASH_IN_HAND),
            DrillKey::Ledger(CASH),
            DrillKey::Group(BANK_ACCOUNTS),
            DrillKey::Ledger(BANK),
            DrillKey::Group(BANK_OD),
            DrillKey::Ledger(OVERDRAFT),
        ]
    );
    let none = Cell::Empty;
    let cash = [dr(50_000), none.clone(), cr(45_000), dr(5_000)];
    let bank = [dr(150_000), dr(305_000), cr(60_000), dr(395_000)];
    let overdraft = [dr(0), none, cr(20_000), cr(20_000)];
    assert_eq!(report.rows[1].cells, cash);
    assert_eq!(report.rows[0].cells, cash, "the group is its one ledger");
    assert_eq!(report.rows[3].cells, bank);
    assert_eq!(report.rows[5].cells, overdraft);
    assert_eq!(
        report.totals,
        [dr(200_000), dr(305_000), cr(125_000), dr(380_000)]
    );
    assert!(report.notes.iter().any(|n| n.contains("Bank OD A/c")));
}

#[test]
fn a_later_period_opens_with_what_came_before_it() {
    let p = ReportParams {
        period: Period::new(date!(2026 - 07 - 01), as_of()).unwrap(),
        ..asked()
    };
    let report = run(&books(), &p);
    // Cash 50,000 - 30,000 before July, then 10,000 + 5,000 out.
    let cash = [dr(20_000), Cell::Empty, cr(15_000), dr(5_000)];
    assert_eq!(report.rows[1].cells, cash);
    // First Bank 1,50,000 + 2,00,000 before July.
    assert_eq!(report.rows[3].cells[0], dr(350_000));
}

#[test]
fn a_scenario_adds_its_provisional_vouchers() {
    let mut b = books();
    let mut types = b.masters.voucher_types.values();
    let memo = types.find(|t| t.base == BaseVoucherKind::Memorandum);
    let memo = memo.unwrap().id;
    let mut all = postings();
    all.extend(two_lines(
        20,
        date!(2026 - 08 - 31),
        memo,
        RENT,
        CASH,
        rs(1_000),
    ));
    all.sort_by_key(|p| (p.date, p.voucher));
    b.postings = all.into();
    assert_eq!(run(&b, &asked()).rows[1].cells[3], dr(5_000));
    let p = ReportParams {
        scenario: Scenario::WithTypes(vec![memo]),
        ..asked()
    };
    // 5,000 - 1,000.
    assert_eq!(run(&b, &p).rows[1].cells[3], dr(4_000));
}

#[test]
fn columns_and_filters_are_refused() {
    let mut p = ReportParams {
        columns: ColumnSpec::Monthly,
        ..asked()
    };
    let refused = cash_bank_book(&books(), &p).unwrap();
    assert!(matches!(refused, Outcome::Unsupported(_)));
    p.columns = ColumnSpec::Single;
    p.filter.ledgers = vec![CASH];
    let refused = cash_bank_book(&books(), &p).unwrap();
    assert!(matches!(refused, Outcome::Unsupported(_)));
}
