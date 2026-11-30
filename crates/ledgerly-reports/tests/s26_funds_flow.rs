//! S26: Funds Flow, the working capital of each month, and the Funds Flow Summary a month opens.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/funds-flow-report-tally/`:
//!   the movement of working capital for each month, with the Opening Balance, the Closing
//!   Balance and a Funds Flow column, blank when there was no movement and negative "when the
//!   application of funds is more than the source"; the summary's Sources and Applications show
//!   the Nett Profit or Nett Loss and the assets and liabilities that moved the funds.
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/`:
//!   working capital is Current Assets less Current Liabilities.
//!
//! Provenance: `derived` from the fixture's vouchers (`tests/s26_fixture`). The stock passed in is
//! none before 30 September and 40,000 from then on. Working capital (Current Assets + Current
//! Liabilities, debit positive):
//!
//! ```text
//! before 1 Apr (opening balances)  Cash 50,000 + First Bank 1,50,000         = 2,00,000
//! 30 Apr  Supplier One Cr 1,20,000                                           =   80,000
//! 31 May  Customer One Dr 3,00,000                                           = 3,80,000
//! 30 Jun  bank in 2,00,000 from Customer One (no change); rent 30,000 cash   = 3,50,000
//! 31 Jul  furniture 60,000 from the bank; term loan 1,00,000 into it          = 3,90,000
//! 31 Aug  freight 10,000 cash; Supplier One paid 20,000 from the overdraft   = 4,00,000
//!         (the overdraft is under Loans (Liability), not working capital)
//! 30 Sep  closing stock 40,000                                               = 4,40,000
//! ```
//!
//! Summaries: July, Fixed Assets up 60,000 (application) and Loans (Liability) up 1,00,000 Cr
//! (source), no profit or loss: 1,00,000 - 60,000 = 40,000. August, a Nett Loss of 10,000 (freight)
//! and the overdraft's 20,000 (source): 20,000 - 10,000 = 10,000. April, the first month, a Nett
//! Loss of 1,20,000 (purchases, no closing stock), nothing else: -1,20,000.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use std::collections::BTreeMap;

use ledgerly_core::{Date, Outcome, Period, SignedAmount};
use ledgerly_reports::analysis::{AnalysisDrill, AnalysisKind};
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::funds_flow::{funds_flow, funds_flow_summary, sheet_dates};
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::{Cell, Detail, DrillKey, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

fn report(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// The stock passed in on `on`: 40,000 from 30 September on (no voucher moves it after), none
/// before.
fn stock_on(on: Date) -> Outcome<Vec<ledgerly_stock::StockValuation>> {
    if on >= date!(2026 - 09 - 30) {
        stock(on, rs(40_000))
    } else {
        no_stock()
    }
}

fn sheets(books: &ledgerly_model::Books, p: &ReportParams) -> BTreeMap<Date, Outcome<Report>> {
    sheet_dates(books, p)
        .unwrap()
        .into_iter()
        .map(|d| {
            let mut bs = params(ReportKind::BalanceSheet, Detail::Condensed);
            bs.as_of = d;
            (d, balance_sheet(books, &bs, &stock_on(d)).unwrap())
        })
        .collect()
}

fn pl(books: &ledgerly_model::Books, period: Period) -> Outcome<Report> {
    let mut p = params(ReportKind::ProfitAndLoss, Detail::Condensed);
    p.period = period;
    p.as_of = period.to();
    let before = period.from().previous_day().unwrap();
    profit_loss(books, &p, &stock_on(before), &stock_on(period.to())).unwrap()
}

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn signed(n: i64) -> Cell {
    Cell::Signed(rs(n))
}

#[test]
fn each_month_shows_its_opening_and_closing_working_capital_and_the_flow() {
    let books = books();
    let p = params(
        ReportKind::Analysis(AnalysisKind::FundsFlow),
        Detail::Condensed,
    );
    let r = report(funds_flow(&books, &p, &sheets(&books, &p)).unwrap());
    let rows: Vec<_> = r
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.cells.clone()))
        .collect();
    // provenance: derived (module table)
    assert_eq!(
        rows,
        [
            ("Apr 2026", vec![dr(200_000), dr(80_000), signed(-120_000)]),
            ("May 2026", vec![dr(80_000), dr(380_000), signed(300_000)]),
            ("Jun 2026", vec![dr(380_000), dr(350_000), signed(-30_000)]),
            ("Jul 2026", vec![dr(350_000), dr(390_000), signed(40_000)]),
            ("Aug 2026", vec![dr(390_000), dr(400_000), signed(10_000)]),
            ("Sep 2026", vec![dr(400_000), dr(440_000), signed(40_000)]),
        ]
    );
}

#[test]
fn a_month_without_movement_leaves_the_funds_flow_blank() {
    // provenance: derived; the help: "the Funds Flow column is blank which indicates that there
    // was no movement". No voucher is dated in October.
    let books = books();
    let mut p = params(
        ReportKind::Analysis(AnalysisKind::FundsFlow),
        Detail::Condensed,
    );
    p.period = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    p.as_of = p.period.to();
    let r = report(funds_flow(&books, &p, &sheets(&books, &p)).unwrap());
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].cells[2], Cell::Empty);
}

fn summary(books: &ledgerly_model::Books, month: Period) -> Report {
    let p = params(
        ReportKind::Analysis(AnalysisKind::FundsFlow),
        Detail::Condensed,
    );
    let monthly = report(funds_flow(books, &p, &sheets(books, &p)).unwrap());
    let key = DrillKey::Analysis(AnalysisDrill::FundsFlowSummary(month));
    let row = monthly
        .rows
        .iter()
        .position(|r| r.key.as_ref() == Some(&key))
        .unwrap();
    let opened = drill_down(&monthly, row).unwrap();
    assert_eq!(
        opened.kind,
        ReportKind::Analysis(AnalysisKind::FundsFlowSummary)
    );
    assert_eq!(opened.period, month);
    report(funds_flow_summary(books, &opened, &sheets(books, &opened), &pl(books, month)).unwrap())
}

fn lines(r: &Report) -> Vec<(&str, Vec<Cell>)> {
    r.rows
        .iter()
        .map(|r| (r.label.as_str(), r.cells.clone()))
        .collect()
}

#[test]
fn july_shows_the_loan_as_a_source_and_the_furniture_as_an_application() {
    let books = books();
    let july = Period::new(date!(2026 - 07 - 01), date!(2026 - 07 - 31)).unwrap();
    let s = summary(&books, july);
    // provenance: derived (module notes, July)
    assert_eq!(
        lines(&s),
        [
            ("Fixed Assets", vec![Cell::Empty, signed(60_000)]),
            ("Loans (Liability)", vec![signed(100_000), Cell::Empty]),
            ("Funds Flow", vec![signed(40_000), Cell::Empty]),
        ]
    );
    assert_eq!(s.totals, vec![signed(100_000), signed(60_000)]);
}

#[test]
fn a_nett_loss_is_an_application_and_opens_the_profit_and_loss() {
    let books = books();
    let august = Period::new(date!(2026 - 08 - 01), date!(2026 - 08 - 31)).unwrap();
    let s = summary(&books, august);
    // provenance: derived (module notes, August)
    assert_eq!(
        lines(&s),
        [
            ("Nett Loss", vec![Cell::Empty, signed(10_000)]),
            ("Loans (Liability)", vec![signed(20_000), Cell::Empty]),
            ("Funds Flow", vec![signed(10_000), Cell::Empty]),
        ]
    );
    assert_eq!(
        s.rows[0].key,
        Some(DrillKey::Analysis(AnalysisDrill::ProfitAndLoss))
    );
}

#[test]
fn the_first_month_starts_from_the_opening_balances() {
    let books = books();
    let april = Period::new(date!(2026 - 04 - 01), date!(2026 - 04 - 30)).unwrap();
    let s = summary(&books, april);
    // provenance: derived (module notes, April)
    assert_eq!(
        lines(&s),
        [
            ("Nett Loss", vec![Cell::Empty, signed(120_000)]),
            ("Funds Flow", vec![signed(-120_000), Cell::Empty]),
        ]
    );
}
