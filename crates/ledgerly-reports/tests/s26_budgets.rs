//! S26: budget variance, a budget's lines against the actual figures of the books.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`: a budget has a
//!   Name, Under, a Period of Budget (From, To) and budgets for groups, ledgers and cost centres;
//!   the Type of Budget is On Nett Transactions or On Closing Balance; the variance columns are
//!   Budget, Actuals and Budget Variance.
//! - `help.tallysolutions.com/article/te9rel62/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm`:
//!   "Corporate Budget - Actuals = Corporate Budget Variance"; a negative variance means the
//!   actual has exceeded the budget.
//! - `help.tallysolutions.com/article/te9rel53/Advanced_Features/Advanced_Accounting_Features/Budget_for_Ledger_Account.htm`:
//!   On Nett Transactions is the "debit amount for the specified period after reducing the
//!   credits", opening and closing balances excluded; On Closing Balance "the actual Opening
//!   Balance is also taken into account", and "each month has the same budget value".
//! - `help.tallysolutions.com/article/te9rel61/Advanced_Features/Advanced_Accounting_Features/Creating_Budgets_for_Cost_Centres.htm`:
//!   a cost centre's budget is entered as Expenses, Income and Closing Balance; no page says which
//!   figure of the books it is compared with.
//!
//! The pages do not say how a Nett Transactions budget is spread over part of its period, so a
//! report period other than the budget's is `Unsupported` on that line. Budget and actual are
//! compared on the budget's own side (a Cr budget against the credit balance), so that a negative
//! variance means exceeded for income as for expenses; that reading is ours.
//!
//! Provenance: `derived` from the fixture (`tests/s26_fixture`), 1 April to 30 September 2026:
//!
//! ```text
//! Rent            nett Dr 30,000 (V4)                       closing Dr 30,000
//! Indirect Exp.   Rent alone                                closing Dr 30,000
//! Sales           nett Cr 3,00,000 (V2)
//! Current Assets  Cash 50,000 - 30,000 - 10,000 - 5,000 = 5,000
//!                 First Bank 1,50,000 + 2,00,000 - 60,000 + 1,00,000 + 5,000 = 3,95,000
//!                 Customer One 3,00,000 - 2,00,000 = 1,00,000
//!                 closing Dr 5,00,000 (stock is not a ledger balance)
//! Customer One    closing Dr 1,00,000 on 30 Sep, opening nil
//! ```
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use ledgerly_core::{CostCategoryId, CostCentreId, Outcome, Period, SignedAmount};
use ledgerly_model::CostCentre;
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::budgets::{
    Budget, BudgetBasis, BudgetLine, BudgetTarget, CentreFigure, budget_variance,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, DrillKey, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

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

fn variance_params() -> ReportParams {
    params(
        ReportKind::Analysis(AnalysisKind::BudgetVariance(NAME.to_owned())),
        Detail::Condensed,
    )
}

fn report(outcome: Outcome<Report>) -> Report {
    match outcome {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// (budget, actual, variance) of a row whose figures could be had.
fn figures(cells: &[Cell]) -> (SignedAmount, SignedAmount, ledgerly_core::Paise) {
    let amount = |c: &Cell| match c {
        Cell::Amount(a) => *a,
        other => panic!("not an amount: {other:?}"),
    };
    let variance = match &cells[3] {
        Cell::Signed(p) => *p,
        other => panic!("not a variance: {other:?}"),
    };
    (amount(&cells[1]), amount(&cells[2]), variance)
}

#[test]
fn a_ledger_over_its_nett_budget_shows_a_negative_variance() {
    let books = books();
    let b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: RENT,
            basis: BudgetBasis::NettTransactions,
        },
        SignedAmount::dr(rs(25_000)),
    )]);
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    assert_eq!(r.title, "Budget Variance");
    let heads: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        heads,
        ["Type of Budget", "Budget", "Actuals", "Budget Variance"]
    );
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].label, "Rent");
    assert_eq!(r.rows[0].key, Some(DrillKey::Ledger(RENT)));
    assert_eq!(
        r.rows[0].cells[0],
        Cell::Text("On Nett Transactions".to_owned())
    );
    // provenance: derived (module table): 25,000 - 30,000 = -5,000, the rent is over its budget
    assert_eq!(
        figures(&r.rows[0].cells),
        (
            SignedAmount::dr(rs(25_000)),
            SignedAmount::dr(rs(30_000)),
            rs(-5_000)
        )
    );
}

#[test]
fn a_group_on_closing_balance_counts_every_ledger_under_it_with_its_opening() {
    let books = books();
    let b = budget(vec![
        line(
            BudgetTarget::Group {
                group: INDIRECT_EXPENSES,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(40_000)),
        ),
        line(
            BudgetTarget::Group {
                group: CURRENT_ASSETS,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(400_000)),
        ),
    ]);
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    assert_eq!(r.rows[0].label, "Indirect Expenses");
    assert_eq!(r.rows[0].key, Some(DrillKey::Group(INDIRECT_EXPENSES)));
    assert_eq!(
        r.rows[0].cells[0],
        Cell::Text("On Closing Balance".to_owned())
    );
    // provenance: derived (module table): 40,000 - 30,000 = 10,000 left in the budget
    assert_eq!(
        figures(&r.rows[0].cells),
        (
            SignedAmount::dr(rs(40_000)),
            SignedAmount::dr(rs(30_000)),
            rs(10_000)
        )
    );
    // provenance: derived (module table): the opening cash and bank count; 4,00,000 - 5,00,000
    assert_eq!(
        figures(&r.rows[1].cells),
        (
            SignedAmount::dr(rs(400_000)),
            SignedAmount::dr(rs(500_000)),
            rs(-100_000)
        )
    );
}

#[test]
fn an_income_budget_is_compared_on_its_credit_side() {
    let books = books();
    let b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: SALES,
            basis: BudgetBasis::NettTransactions,
        },
        SignedAmount::cr(rs(250_000)),
    )]);
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    // provenance: derived (module table): Cr 2,50,000 budget, Cr 3,00,000 actual; on the credit
    // side 2,50,000 - 3,00,000 = -50,000, the sales have exceeded the budget
    assert_eq!(
        figures(&r.rows[0].cells),
        (
            SignedAmount::cr(rs(250_000)),
            SignedAmount::cr(rs(300_000)),
            rs(-50_000)
        )
    );
}

#[test]
fn an_actual_on_the_other_side_counts_against_the_budget() {
    let books = books();
    // Customer One is Dr 1,00,000 on 30 September; a Cr 10,000 budget on it.
    let b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: CUSTOMER,
            basis: BudgetBasis::ClosingBalance,
        },
        SignedAmount::cr(rs(10_000)),
    )]);
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    // provenance: derived (module table): on the credit side the actual is -1,00,000, so
    // 10,000 - (-1,00,000) = 1,10,000
    assert_eq!(
        figures(&r.rows[0].cells),
        (
            SignedAmount::cr(rs(10_000)),
            SignedAmount::dr(rs(100_000)),
            rs(110_000)
        )
    );
}

#[test]
fn a_nett_budget_over_part_of_its_period_is_not_apportioned() {
    let books = books();
    let b = budget(vec![
        line(
            BudgetTarget::Ledger {
                ledger: RENT,
                basis: BudgetBasis::NettTransactions,
            },
            SignedAmount::dr(rs(25_000)),
        ),
        line(
            BudgetTarget::Ledger {
                ledger: CUSTOMER,
                basis: BudgetBasis::ClosingBalance,
            },
            SignedAmount::dr(rs(50_000)),
        ),
    ]);
    let june = Period::new(date!(2026 - 06 - 01), date!(2026 - 06 - 30)).unwrap();
    let p = ReportParams {
        period: june,
        as_of: june.to(),
        ..variance_params()
    };
    let r = report(budget_variance(&books, &p, &b).unwrap());
    assert_eq!(
        r.rows[0].cells[1],
        Cell::Amount(SignedAmount::dr(rs(25_000)))
    );
    assert!(matches!(r.rows[0].cells[2], Cell::Unsupported(_)));
    assert!(matches!(r.rows[0].cells[3], Cell::Unsupported(_)));
    // provenance: derived: "each month has the same budget value" on closing balance; Customer
    // One is 3,00,000 - 2,00,000 = Dr 1,00,000 on 30 June, so 50,000 - 1,00,000 = -50,000
    assert_eq!(
        figures(&r.rows[1].cells),
        (
            SignedAmount::dr(rs(50_000)),
            SignedAmount::dr(rs(100_000)),
            rs(-50_000)
        )
    );
}

#[test]
fn a_closing_balance_budget_outside_its_period_is_unsupported() {
    let books = books();
    let mut b = budget(vec![line(
        BudgetTarget::Ledger {
            ledger: CUSTOMER,
            basis: BudgetBasis::ClosingBalance,
        },
        SignedAmount::dr(rs(50_000)),
    )]);
    b.period = Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap();
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    assert!(matches!(r.rows[0].cells[2], Cell::Unsupported(_)));
    assert!(matches!(r.rows[0].cells[3], Cell::Unsupported(_)));
}

#[test]
fn a_cost_centre_budget_has_no_documented_actual() {
    let mut books = books();
    books.masters.cost_centres.insert(
        CostCentreId(1),
        CostCentre {
            id: CostCentreId(1),
            name: "Branch".to_owned(),
            category: CostCategoryId(1),
            parent: None,
        },
    );
    let b = budget(vec![line(
        BudgetTarget::CostCentre {
            centre: CostCentreId(1),
            figure: CentreFigure::Expenses,
        },
        SignedAmount::dr(rs(10_000)),
    )]);
    let r = report(budget_variance(&books, &variance_params(), &b).unwrap());
    assert_eq!(r.rows[0].label, "Branch");
    assert_eq!(r.rows[0].key, Some(DrillKey::CostCentre(CostCentreId(1))));
    assert_eq!(r.rows[0].cells[0], Cell::Text("Expenses".to_owned()));
    assert_eq!(
        r.rows[0].cells[1],
        Cell::Amount(SignedAmount::dr(rs(10_000)))
    );
    assert!(matches!(r.rows[0].cells[2], Cell::Unsupported(_)));
    assert!(matches!(r.rows[0].cells[3], Cell::Unsupported(_)));
}

#[test]
fn columns_and_another_budgets_name_are_refused() {
    let books = books();
    let b = budget(vec![]);
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..variance_params()
    };
    assert!(matches!(
        budget_variance(&books, &monthly, &b).unwrap(),
        Outcome::Unsupported(_)
    ));
    let other = params(
        ReportKind::Analysis(AnalysisKind::BudgetVariance("Other".to_owned())),
        Detail::Condensed,
    );
    assert!(budget_variance(&books, &other, &b).is_err());
}
