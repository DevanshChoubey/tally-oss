//! S26: Cash Flow, month by month, and the Cash Flow Summary a month drills into.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/`:
//!   "the term 'cash' stands for cash and bank balances"; each month shows its inflow, outflow and
//!   Nett Flow, negative "if you have more cash outflow and less cash inflow for a particular
//!   month"; a month drills to the Cash Flow Summary.
//! - `help.tallysolutions.com/article/Tally.ERP9/Reports/MIS_Reports/Cash_Flow_in_Tally.ERP.htm`:
//!   "Cash Flow is the inflow and outflow of cash during an accounting period".
//!
//! How a voucher splits into inflow and outflow is not on the pages; the rule is ours
//! (`ledgerly_reports::cash_flow`): each line of a voucher that touches cash, other than its cash
//! lines, is one flow of its primary group, a credit coming in and a debit going out.
//!
//! Provenance: `derived` from the fixture's vouchers (`tests/s26_fixture`). Cash is Cash (Cash-in-
//! Hand), First Bank (Bank Accounts) and Overdraft A/c (Bank OD A/c):
//!
//! ```text
//! Apr  V1 purchase on credit: no cash                                    in        0  out      0
//! May  V2 sale on credit: no cash                                        in        0  out      0
//! Jun  V3 Customer One Cr 2,00,000 (Current Assets) into First Bank      in 2,00,000
//!      V4 Rent Dr 30,000 (Indirect Expenses) from Cash                             out 30,000
//! Jul  V5 Furniture Dr 60,000 (Fixed Assets) from First Bank                       out 60,000
//!      V6 Term Loan Cr 1,00,000 (Loans (Liability)) into First Bank      in 1,00,000
//! Aug  V7 Freight Inward Dr 10,000 (Direct Expenses) from Cash                     out 10,000
//!      V8 Supplier One Dr 20,000 (Current Liabilities) from Overdraft A/c          out 20,000
//!      V9 Cash to First Bank 5,000: a transfer between cash accounts, no flow
//! Sep  nothing
//! Totals: in 3,00,000, out 1,20,000, nett 1,80,000.
//! Check: cash and bank 50,000 + 1,50,000 = 2,00,000 on 1 Apr; 5,000 + 3,95,000 - 20,000 =
//! 3,80,000 on 30 Sep; the change is 1,80,000.
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, Paise, Period};
use ledgerly_reports::analysis::{AnalysisDrill, AnalysisKind};
use ledgerly_reports::cash_flow::{cash_flow, cash_flow_summary};
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::{Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind};
use s26_fixture::*;
use time::macros::date;

fn report(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn flows(cells: &[Cell]) -> (Paise, Paise, Paise) {
    let get = |c: &Cell| match c {
        Cell::Signed(p) => *p,
        other => panic!("not a flow: {other:?}"),
    };
    (get(&cells[0]), get(&cells[1]), get(&cells[2]))
}

#[test]
fn each_month_shows_its_inflow_outflow_and_nett_flow() {
    let books = books();
    let p = params(
        ReportKind::Analysis(AnalysisKind::CashFlow),
        Detail::Condensed,
    );
    let r = report(cash_flow(&books, &p).unwrap());
    let months: Vec<&str> = r.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        months,
        [
            "Apr 2026", "May 2026", "Jun 2026", "Jul 2026", "Aug 2026", "Sep 2026"
        ]
    );
    let by_month: Vec<_> = r.rows.iter().map(|r| flows(&r.cells)).collect();
    // provenance: derived (module table)
    assert_eq!(by_month[0], (rs(0), rs(0), rs(0)));
    assert_eq!(by_month[2], (rs(200_000), rs(30_000), rs(170_000)));
    assert_eq!(by_month[3], (rs(100_000), rs(60_000), rs(40_000)));
    // The contra of 25 August is no flow; the overdraft paying the supplier is an outflow.
    assert_eq!(by_month[4], (rs(0), rs(30_000), rs(-30_000)));
    assert_eq!(flows(&r.totals), (rs(300_000), rs(120_000), rs(180_000)));
}

#[test]
fn a_month_opens_its_cash_flow_summary_by_group() {
    let books = books();
    let p = params(
        ReportKind::Analysis(AnalysisKind::CashFlow),
        Detail::Condensed,
    );
    let r = report(cash_flow(&books, &p).unwrap());
    let july = Period::new(date!(2026 - 07 - 01), date!(2026 - 07 - 31)).unwrap();
    assert_eq!(
        r.rows[3].key,
        Some(DrillKey::Analysis(AnalysisDrill::CashFlowSummary(july)))
    );
    let opened = drill_down(&r, 3).unwrap();
    assert_eq!(
        opened.kind,
        ReportKind::Analysis(AnalysisKind::CashFlowSummary)
    );
    assert_eq!(opened.period, july);
    let s = report(cash_flow_summary(&books, &opened).unwrap());
    let rows: Vec<_> = s
        .rows
        .iter()
        .map(|r| (r.label.as_str(), flows(&r.cells)))
        .collect();
    // provenance: derived (module table, July)
    assert_eq!(
        rows,
        [
            ("Fixed Assets", (rs(0), rs(60_000), rs(-60_000))),
            ("Loans (Liability)", (rs(100_000), rs(0), rs(100_000))),
        ]
    );
    assert_eq!(flows(&s.totals), (rs(100_000), rs(60_000), rs(40_000)));
}

#[test]
fn the_summary_of_the_period_names_every_group_cash_moved_against() {
    let books = books();
    let p = params(
        ReportKind::Analysis(AnalysisKind::CashFlowSummary),
        Detail::Condensed,
    );
    let s = report(cash_flow_summary(&books, &p).unwrap());
    let rows: Vec<_> = s
        .rows
        .iter()
        .map(|r| (r.label.as_str(), flows(&r.cells)))
        .collect();
    // provenance: derived (module table, all months), by group name
    assert_eq!(
        rows,
        [
            ("Current Assets", (rs(200_000), rs(0), rs(200_000))),
            ("Current Liabilities", (rs(0), rs(20_000), rs(-20_000))),
            ("Direct Expenses", (rs(0), rs(10_000), rs(-10_000))),
            ("Fixed Assets", (rs(0), rs(60_000), rs(-60_000))),
            ("Indirect Expenses", (rs(0), rs(30_000), rs(-30_000))),
            ("Loans (Liability)", (rs(100_000), rs(0), rs(100_000))),
        ]
    );
    assert_eq!(flows(&s.totals), (rs(300_000), rs(120_000), rs(180_000)));
}

#[test]
fn monthly_columns_and_named_scenarios_are_refused() {
    let books = books();
    let mut p = params(
        ReportKind::Analysis(AnalysisKind::CashFlow),
        Detail::Condensed,
    );
    p.columns = ColumnSpec::Monthly;
    match cash_flow(&books, &p).unwrap() {
        Outcome::Unsupported(u) => assert!(u.what.starts_with("Cash Flow"), "{u:?}"),
        Outcome::Value(_) => panic!("monthly columns were not refused"),
    }
    let mut p = params(
        ReportKind::Analysis(AnalysisKind::CashFlow),
        Detail::Condensed,
    );
    p.scenario = ledgerly_model::Scenario::Including(vec![]);
    assert!(matches!(
        cash_flow(&books, &p).unwrap(),
        Outcome::Unsupported(_)
    ));
}
