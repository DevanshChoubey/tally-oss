//! S26: Ratio Analysis, the principal groups and principal ratios, with their drill-down.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/`:
//!   the principal groups (Working Capital "calculated by subtracting Current Liabilities from
//!   Current Assets", Cash-in-Hand, Bank Accounts, Bank OD A/c, Sundry Debtors and Sundry
//!   Creditors due as of the date of the statement, Sales and Purchase Accounts for the period,
//!   Stock-in-Hand as on the date of the report, Nett Profit, Wkg. Capital Turnover (Sales Accounts
//!   / Working Capital), Inventory Turnover (Sales Accounts / Closing Stock)) and the principal
//!   ratios; the Current Ratio drills to the Balance Sheet and the Gross Profit % to the Profit &
//!   Loss A/c; Show Explanation is on by default.
//! - `help.tallysolutions.com/article/te9rel54/Reports/MIS_Reports/Principal_Ratios.htm`: Current
//!   Ratio (Current Assets : Current Liabilities), Quick Ratio (Current Assets - Stock in Hand :
//!   Current Liabilities), Debt Equity Ratio (Loans (Liabilities) : Capital + Net Profit), Gross
//!   Profit % (Gross Profit / total Turnover), Net Profit % (Net Profit / Total Turnover),
//!   Operating Cost % (as percentage of Sales Accounts), Return on Investment % (Nett Profit /
//!   Capital Account + Nett Profit).
//! - `help.tallysolutions.com/ratio-analysis-tally/`: Recv. Turnover in days "is the balance
//!   outstanding in relation to the total sales made, multiplied by the total number of days in the
//!   period"; Return on Wkg. Capital % is Nett Profit / Working Capital.
//!
//! Total turnover is the Sales Accounts: the te9 page defines the Operating Cost % turnover as
//! "Sales Accounts", and the turnovers above divide the Sales Accounts. Operating cost itself is
//! defined on no page, so the Operating Cost % is `Unsupported`.
//!
//! Provenance: `derived` from the fixture's vouchers (`tests/s26_fixture`). Balances on 30 September
//! 2026, worked once here:
//!
//! ```text
//! Cash          50,000 - 30,000 - 10,000 - 5,000                = Dr     5,000
//! First Bank  1,50,000 + 2,00,000 - 60,000 + 1,00,000 + 5,000   = Dr  3,95,000
//! Customer    3,00,000 - 2,00,000                               = Dr  1,00,000
//! Stock (injected)                                              = Dr    40,000
//! Current Assets  5,000 + 3,95,000 + 1,00,000 + 40,000          = Dr  5,40,000
//! Supplier    1,20,000 - 20,000      = Current Liabilities      = Cr  1,00,000
//! Loans (Liability)  Term Loan 1,00,000 + Overdraft 20,000      = Cr  1,20,000
//! Capital Account                                               = Cr  2,00,000
//! Gross profit  3,00,000 + 40,000 - 1,20,000 - 10,000           =     2,10,000
//! Nett profit   2,10,000 - 30,000 (rent)                        =     1,80,000
//! Days in the period, 1 April to 30 September 2026: 30+31+30+31+31+30 = 183
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_reports::analysis::{AnalysisDrill, AnalysisKind};
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::ratios::ratio_analysis;
use ledgerly_reports::{Cell, Detail, DrillKey, Report, ReportKind, ReportRow};
use s26_fixture::*;

fn bs(books: &ledgerly_model::Books) -> Outcome<Report> {
    balance_sheet(
        books,
        &params(ReportKind::BalanceSheet, Detail::Detailed),
        &stock(as_of(), rs(40_000)),
    )
    .unwrap()
}

fn pl(books: &ledgerly_model::Books) -> Outcome<Report> {
    profit_loss(
        books,
        &params(ReportKind::ProfitAndLoss, Detail::Condensed),
        &no_stock_before(),
        &stock(as_of(), rs(40_000)),
    )
    .unwrap()
}

/// Opening stock is the valuation on 31 March 2026: none.
fn no_stock_before() -> Outcome<Vec<ledgerly_stock::StockValuation>> {
    no_stock()
}

fn ratios() -> Report {
    let books = books();
    match ratio_analysis(
        &books,
        &params(
            ReportKind::Analysis(AnalysisKind::RatioAnalysis),
            Detail::Condensed,
        ),
        &bs(&books),
        &pl(&books),
    )
    .unwrap()
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {} {}", u.what, u.reason),
    }
}

fn row<'a>(report: &'a Report, label: &str) -> &'a ReportRow {
    report
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:#?}", report.rows))
}

fn text(report: &Report, label: &str) -> String {
    match &row(report, label).cells[0] {
        Cell::Text(t) => t.clone(),
        other => panic!("{label}: expected text, got {other:?}"),
    }
}

fn amount(report: &Report, label: &str) -> SignedAmount {
    match &row(report, label).cells[0] {
        Cell::Amount(a) => *a,
        other => panic!("{label}: expected an amount, got {other:?}"),
    }
}

#[test]
fn principal_groups_are_the_balances_and_flows_of_the_period() {
    let r = ratios();
    // provenance: derived (module docs): 5,40,000 - 1,00,000.
    assert_eq!(amount(&r, "Working Capital"), SignedAmount::dr(rs(440_000)));
    // provenance: derived: Cash 5,000; First Bank 3,95,000; Overdraft Cr 20,000.
    assert_eq!(amount(&r, "Cash-in-Hand"), SignedAmount::dr(rs(5_000)));
    assert_eq!(amount(&r, "Bank Accounts"), SignedAmount::dr(rs(395_000)));
    assert_eq!(amount(&r, "Bank OD A/c"), SignedAmount::cr(rs(20_000)));
    // provenance: derived: Customer One Dr 1,00,000; Supplier One Cr 1,00,000.
    assert_eq!(
        amount(&r, "Sundry Debtors (due till today)"),
        SignedAmount::dr(rs(100_000))
    );
    assert_eq!(
        amount(&r, "Sundry Creditors (due till today)"),
        SignedAmount::cr(rs(100_000))
    );
    // provenance: derived: vouchers 2 and 1.
    assert_eq!(amount(&r, "Sales Accounts"), SignedAmount::cr(rs(300_000)));
    assert_eq!(
        amount(&r, "Purchase Accounts"),
        SignedAmount::dr(rs(120_000))
    );
    // provenance: derived: the injected closing stock.
    assert_eq!(amount(&r, "Stock-in-Hand"), SignedAmount::dr(rs(40_000)));
    // provenance: derived: 2,10,000 - 30,000, a profit stands on the credit side.
    assert_eq!(amount(&r, "Nett Profit"), SignedAmount::cr(rs(180_000)));
    // provenance: derived: 3,00,000 / 4,40,000 = 0.6818.. -> 0.68.
    assert_eq!(text(&r, "Wkg. Capital Turnover"), "0.68");
    // provenance: derived: 3,00,000 / 40,000 = 7.5.
    assert_eq!(text(&r, "Inventory Turnover"), "7.50");
}

#[test]
fn principal_ratios_follow_the_help_formulas() {
    let r = ratios();
    // provenance: derived: 5,40,000 : 1,00,000.
    assert_eq!(text(&r, "Current Ratio"), "5.40 : 1");
    // provenance: derived: (5,40,000 - 40,000) : 1,00,000.
    assert_eq!(text(&r, "Quick Ratio"), "5.00 : 1");
    // provenance: derived: 1,20,000 : (2,00,000 + 1,80,000) = 0.3157.. -> 0.32.
    assert_eq!(text(&r, "Debt/Equity Ratio"), "0.32 : 1");
    // provenance: derived: 2,10,000 / 3,00,000 x 100.
    assert_eq!(text(&r, "Gross Profit %"), "70.00 %");
    // provenance: derived: 1,80,000 / 3,00,000 x 100.
    assert_eq!(text(&r, "Nett Profit %"), "60.00 %");
    // provenance: derived: 1,00,000 / 3,00,000 x 183 = 61.
    assert_eq!(text(&r, "Recv. Turnover in days"), "61.00");
    // provenance: derived: 1,80,000 / 3,80,000 x 100 = 47.368.. -> 47.37.
    assert_eq!(text(&r, "Return on Investment %"), "47.37 %");
    // provenance: derived: 1,80,000 / 4,40,000 x 100 = 40.909.. -> 40.91.
    assert_eq!(text(&r, "Return on Wkg. Capital %"), "40.91 %");
}

#[test]
fn operating_cost_is_unsupported_because_no_page_defines_operating_cost() {
    let r = ratios();
    match &row(&r, "Operating Cost %").cells[0] {
        Cell::Unsupported(u) => assert!(u.reason.contains("operating cost"), "{}", u.reason),
        other => panic!("expected unsupported, got {other:?}"),
    }
}

#[test]
fn rows_carry_an_explanation_of_their_formula() {
    let r = ratios();
    assert_eq!(r.columns.len(), 2);
    assert_eq!(r.columns[1].label, "Explanation");
    match &row(&r, "Current Ratio").cells[1] {
        Cell::Text(t) => assert_eq!(t, "(Current Assets : Current Liabilities)"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn current_ratio_drills_to_the_balance_sheet_and_gross_profit_to_the_profit_and_loss() {
    let r = ratios();
    let at = |label: &str| r.rows.iter().position(|x| x.label == label).unwrap();
    assert_eq!(
        row(&r, "Current Ratio").key,
        Some(DrillKey::Analysis(AnalysisDrill::BalanceSheet))
    );
    let to_bs = drill_down(&r, at("Current Ratio")).unwrap();
    assert_eq!(to_bs.kind, ReportKind::BalanceSheet);
    assert_eq!(to_bs.as_of, as_of());
    let to_pl = drill_down(&r, at("Gross Profit %")).unwrap();
    assert_eq!(to_pl.kind, ReportKind::ProfitAndLoss);
    assert_eq!(to_pl.period, period());
    // A principal group drills to its group summary.
    assert_eq!(
        row(&r, "Sundry Debtors (due till today)").key,
        Some(DrillKey::Group(SUNDRY_DEBTORS))
    );
}

#[test]
fn a_zero_denominator_is_unsupported_not_zero() {
    // No sales at all (vouchers 2 and 3 left out): every turnover and percentage of turnover divides by zero.
    let mut books = books();
    books
        .postings
        .retain(|p| p.voucher.0 != 2 && p.voucher.0 != 3);
    let r = match ratio_analysis(
        &books,
        &params(
            ReportKind::Analysis(AnalysisKind::RatioAnalysis),
            Detail::Condensed,
        ),
        &bs(&books),
        &pl(&books),
    )
    .unwrap()
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    };
    for label in ["Gross Profit %", "Nett Profit %", "Recv. Turnover in days"] {
        assert!(
            matches!(row(&r, label).cells[0], Cell::Unsupported(_)),
            "{label}: {:?}",
            row(&r, label).cells[0]
        );
    }
}

#[test]
fn an_unsupported_profit_and_loss_leaves_the_balance_sheet_figures() {
    let books = books();
    let refused: Outcome<Report> = Outcome::unsupported("profit and loss", "test refusal");
    let r = match ratio_analysis(
        &books,
        &params(
            ReportKind::Analysis(AnalysisKind::RatioAnalysis),
            Detail::Condensed,
        ),
        &bs(&books),
        &refused,
    )
    .unwrap()
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    };
    assert_eq!(text(&r, "Current Ratio"), "5.40 : 1");
    assert!(matches!(
        row(&r, "Nett Profit").cells[0],
        Cell::Unsupported(_)
    ));
    assert!(matches!(
        row(&r, "Debt/Equity Ratio").cells[0],
        Cell::Unsupported(_)
    ));
}
