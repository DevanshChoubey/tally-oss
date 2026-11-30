//! S26: the Trial Balance and the Group Summary with a budget's Budget, Actuals and Budget
//! Variance columns.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/budgets/`: "Open Trial Balance > F10 (Budget Variance)" and "You
//!   will see the three distinct columns for the Budget, Actuals, and Budget Variance"; a negative
//!   variance means the actual has exceeded the budget. Its screenshot
//!   (`wp-content/uploads/2020/08/trial-balance-budget.gif`) shows the budget figure only on the
//!   budgeted row and the trial balance's closing balance in Actuals on every row.
//! - `help.tallysolutions.com/docs/te9rel61/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm`:
//!   the variance can be viewed from the Trial Balance and the Group Summary; "Corporate Budget -
//!   Actuals = Corporate Budget Variance".
//!
//! Ours (no page states them; see `ledgerly_reports::budget_columns`): a budgeted row's Actuals is
//! the figure its Type of Budget measures; a group with budgets only under it has its Budget and
//! Variance `Unsupported`; the columns are not totalled.
//!
//! Provenance: `derived` from the fixture (`tests/s26_fixture`), 1 April to 30 September 2026:
//!
//! ```text
//! Current Assets   closing Dr 5,00,000: Cash 5,000 + First Bank 3,95,000 + Customer One 1,00,000
//! Indirect Exp.    closing Dr 30,000 (Rent, V4)
//! Sales Accounts   closing Cr 3,00,000 (V2)
//! Capital Account  closing Cr 2,00,000 (opening)
//! First Bank       opening Dr 1,50,000; period nett 2,00,000 - 60,000 + 1,00,000 + 5,000
//!                  = Dr 2,45,000; closing Dr 3,95,000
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
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::budget_columns::{base_params, budget_columns};
use ledgerly_reports::budgets::{Budget, BudgetBasis, BudgetLine, BudgetTarget};
use ledgerly_reports::drill::drill_down;
use ledgerly_reports::ledger::group_summary;
use ledgerly_reports::trial_balance::trial_balance;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind, ReportParams, ReportRow,
};
use s26_fixture::*;

const NAME: &str = "Half Year";

fn budget(lines: Vec<BudgetLine>) -> Budget {
    Budget {
        name: NAME.to_owned(),
        under: None,
        period: period(),
        lines,
    }
}

fn line(target: BudgetTarget, amount: SignedAmount) -> BudgetLine {
    BudgetLine { target, amount }
}

fn report(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// The Trial Balance with `b`'s columns.
fn trial(b: &Budget, p: &ReportParams) -> Outcome<Report> {
    let base = report(trial_balance(&books(), &base_params(p).unwrap()).unwrap());
    budget_columns(&books(), p, b, &base).unwrap()
}

/// The Group Summary with `b`'s columns.
fn summary(b: &Budget, p: &ReportParams) -> Report {
    let bp = base_params(p).unwrap();
    let ReportKind::GroupSummary(group) = bp.kind else {
        panic!("not a group summary: {:?}", bp.kind)
    };
    let base = report(group_summary(&books(), &bp, group).unwrap());
    report(budget_columns(&books(), p, b, &base).unwrap())
}

fn trial_params() -> ReportParams {
    params(
        ReportKind::Analysis(AnalysisKind::TrialBalanceBudget(NAME.to_owned())),
        Detail::Condensed,
    )
}

fn summary_params(group: ledgerly_core::GroupId) -> ReportParams {
    params(
        ReportKind::Analysis(AnalysisKind::GroupSummaryBudget(group, NAME.to_owned())),
        Detail::Condensed,
    )
}

fn row<'a>(r: &'a Report, label: &str) -> &'a ReportRow {
    r.rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("no row {label} in {:?}", r.rows))
}

fn dr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(n)))
}

fn cr(n: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(rs(n)))
}

fn variance(n: i64) -> Cell {
    Cell::Signed(rs(n))
}

fn is_unsupported(cell: &Cell) -> bool {
    matches!(cell, Cell::Unsupported(_))
}

#[test]
fn the_trial_balance_gets_budget_actuals_and_variance_on_the_budgeted_row_alone() {
    let b = budget(vec![line(
        BudgetTarget::Group {
            group: CURRENT_ASSETS,
            basis: BudgetBasis::ClosingBalance,
        },
        SignedAmount::dr(rs(400_000)),
    )]);
    let r = report(trial(&b, &trial_params()));
    let heads: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(heads, ["Budget", "Actuals", "Budget Variance"]);
    // provenance: derived (module table): 4,00,000 - 5,00,000 = -1,00,000, the budget is exceeded
    assert_eq!(
        row(&r, "Current Assets").cells,
        vec![dr(400_000), dr(500_000), variance(-100_000)]
    );
    // provenance: derived (module table): no line, so the closing balance alone
    assert_eq!(
        row(&r, "Sales Accounts").cells,
        vec![Cell::Empty, cr(300_000), Cell::Empty]
    );
    assert_eq!(
        row(&r, "Capital Account").cells,
        vec![Cell::Empty, cr(200_000), Cell::Empty]
    );
    assert_eq!(r.totals, vec![Cell::Empty, Cell::Empty, Cell::Empty]);
}

#[test]
fn a_group_with_budgets_only_under_it_does_not_add_them_up() {
    let b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: RENT,
            basis: BudgetBasis::NettTransactions,
        },
        SignedAmount::dr(rs(25_000)),
    )]);
    let r = report(trial(&b, &trial_params()));
    let cells = &row(&r, "Indirect Expenses").cells;
    assert!(is_unsupported(&cells[0]), "{cells:?}");
    // provenance: derived (module table): the trial balance's own closing balance
    assert_eq!(cells[1], dr(30_000));
    assert!(is_unsupported(&cells[2]), "{cells:?}");
    // The cell is too narrow for the reason, so the report says it in a note.
    assert!(
        r.notes
            .iter()
            .any(|n| n.contains("no page says they are added up")),
        "{:?}",
        r.notes
    );
}

#[test]
fn a_nett_budget_on_a_ledger_with_an_opening_is_set_against_the_period_alone() {
    let b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: BANK,
            basis: BudgetBasis::NettTransactions,
        },
        SignedAmount::dr(rs(200_000)),
    )]);
    let r = summary(&b, &summary_params(BANK_ACCOUNTS));
    // provenance: derived (module table): nett Dr 2,45,000, not the closing 3,95,000;
    // 2,00,000 - 2,45,000 = -45,000
    assert_eq!(
        row(&r, "First Bank").cells,
        vec![dr(200_000), dr(245_000), variance(-45_000)]
    );
    let net = &row(&r, "Net balance of Bank Accounts").cells;
    assert!(is_unsupported(&net[0]), "{net:?}");
    assert_eq!(net[1], dr(395_000));
}

#[test]
fn a_closing_budget_reads_the_figure_the_report_shows() {
    let b = budget(vec![
        line(
            BudgetTarget::Group {
                group: CURRENT_ASSETS,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(600_000)),
        ),
        line(
            BudgetTarget::Ledger {
                ledger: BANK,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(400_000)),
        ),
    ]);
    let r = summary(&b, &summary_params(CURRENT_ASSETS));
    // provenance: derived (module table): the group is the summary's subject, on its net row;
    // 6,00,000 - 5,00,000 = 1,00,000
    assert_eq!(
        row(&r, "Net balance of Current Assets").cells,
        vec![dr(600_000), dr(500_000), variance(100_000)]
    );
    let bank = summary(&b, &summary_params(BANK_ACCOUNTS));
    // provenance: derived (module table): closing Dr 3,95,000; 4,00,000 - 3,95,000 = 5,000
    assert_eq!(
        row(&bank, "First Bank").cells,
        vec![dr(400_000), dr(395_000), variance(5_000)]
    );
    assert_eq!(r.title, "Group Summary: Current Assets: Half Year");
}

#[test]
fn a_group_row_drills_into_its_summary_with_the_same_budget() {
    let b = budget(vec![]);
    let r = report(trial(&b, &trial_params()));
    let at = r
        .rows
        .iter()
        .position(|row| row.key == Some(DrillKey::Group(CURRENT_ASSETS)))
        .unwrap();
    assert_eq!(
        drill_down(&r, at).unwrap().kind,
        ReportKind::Analysis(AnalysisKind::GroupSummaryBudget(
            CURRENT_ASSETS,
            NAME.to_owned()
        ))
    );
}

#[test]
fn monthly_columns_and_another_report_are_refused() {
    let b = budget(vec![]);
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..trial_params()
    };
    let base = report(trial_balance(&books(), &base_params(&trial_params()).unwrap()).unwrap());
    assert!(matches!(
        budget_columns(&books(), &monthly, &b, &base).unwrap(),
        Outcome::Unsupported(_)
    ));
    // The base report must be the one the kind names.
    assert!(budget_columns(&books(), &summary_params(CURRENT_ASSETS), &b, &base).is_err());
    let other = budget(vec![]);
    let renamed = Budget {
        name: "Other".to_owned(),
        ..other
    };
    assert!(budget_columns(&books(), &trial_params(), &renamed, &base).is_err());
}

#[test]
fn a_report_over_part_of_the_budgets_period_does_not_show_the_whole_budget_against_it() {
    // F10 on the Trial Balance keeps the report's own period (the help's screenshot is "For
    // 1-Apr-23" with a year's budget); no page says how a budget is apportioned over part of
    // its period, so a Nett Transactions line's Budget and Variance are not shown, while its
    // Actuals is the period's own figure.
    let b = budget(vec![
        line(
            BudgetTarget::Group {
                group: INDIRECT_EXPENSES,
                basis: BudgetBasis::NettTransactions,
            },
            SignedAmount::dr(rs(25_000)),
        ),
        line(
            BudgetTarget::Group {
                group: CURRENT_ASSETS,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(400_000)),
        ),
    ]);
    let june = time::macros::date!(2026 - 06 - 30);
    let p = ReportParams {
        period: ledgerly_core::Period::new(time::macros::date!(2026 - 04 - 01), june).unwrap(),
        as_of: june,
        ..trial_params()
    };
    let r = report(trial(&b, &p));
    let cells = &row(&r, "Indirect Expenses").cells;
    assert!(is_unsupported(&cells[0]), "{cells:?}");
    // provenance: derived (fixture vouchers 1 to 4): the nett of 1 April to 30 June is Rent's
    // Dr 30,000 (V4, 30 Jun)
    assert_eq!(cells[1], dr(30_000));
    assert!(is_unsupported(&cells[2]), "{cells:?}");
    // provenance: derived (fixture): a closing budget is read on 30 June, inside its period:
    // Cash 50,000 - 30,000 + First Bank 1,50,000 + 2,00,000 + Customer One 3,00,000 - 2,00,000
    // = Dr 4,70,000; 4,00,000 - 4,70,000 = -70,000
    assert_eq!(
        row(&r, "Current Assets").cells,
        vec![dr(400_000), dr(470_000), variance(-70_000)]
    );
    assert!(
        r.notes.iter().any(|n| n.contains("apportioned")),
        "{:?}",
        r.notes
    );
}
