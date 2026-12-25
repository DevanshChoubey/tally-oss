//! The Trial Balance and the Group Summary with a budget's columns (round s26): the rows of the
//! report, and for each the Budget, the Actuals and the Budget Variance of the chosen budget.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/budgets/`: "Open Trial Balance > F10 (Budget Variance)", select the
//!   budget, and "You will see the three distinct columns for the Budget, Actuals, and Budget
//!   Variance"; a negative variance means the actual has exceeded the budget. Its screenshot
//!   (`wp-content/uploads/2020/08/trial-balance-budget.gif`, seen in the built-in browser) shows
//!   the budget figure only on the budgeted row, and the Actuals column holding the trial
//!   balance's closing balance on every row.
//! - `help.tallysolutions.com/docs/te9rel61/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm`:
//!   the variance "can be viewed from the Trial Balance, Group Summary and Monthly Summary";
//!   "Corporate Budget - Actuals = Corporate Budget Variance".
//!
//! Rules that are ours, each because no page states one:
//! - Budget and Budget Variance are filled on a row whose group or ledger the budget has a line
//!   for, with that line's Type of Budget and the period rules of [`crate::budgets`]. On such a
//!   row Actuals is the figure the line is measured on: the closing balance the report shows for
//!   On Closing Balance, the period's debits less credits for On Nett Transactions.
//! - On a row without a line, Actuals is the report's own closing balance and Budget and Budget
//!   Variance are empty. A group without a line of its own but with budgeted groups or ledgers
//!   under it has its Budget and Variance `Unsupported`: no page says whether the budgets under it
//!   are added up.
//! - The screenshot shows figures in the budget columns of the Profit & Loss A/c and the
//!   difference in opening balances that no page explains, so those rows have Budget and Variance
//!   `Unsupported`.
//! - The columns are not totalled; the screenshot's totals include those unexplained figures.
//! - Over a period other than the budget's Period of Budget, a line that [`crate::budgets`]
//!   cannot measure (a Nett Transactions line over another period, a Closing Balance line read
//!   outside its period) has its Budget and Variance `Unsupported`, and Actuals the report's own
//!   figure: the screenshot shows a budget apportioned over one day, but no page gives the rule.
//! - The screenshot shows a percentage beside the actual; no page says how it is rounded, so it is
//!   not shown.

use std::collections::BTreeMap;

use ledgerly_core::{GroupId, LedgerId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_model::{Books, ReservedLedger};

use crate::analysis::AnalysisKind;
use crate::budgets::{Actual, Budget, BudgetBasis, BudgetTarget};
use crate::{
    Cell, ColumnHeader, DrillKey, Report, ReportError, ReportKind, ReportParams, ReportRow,
};
use crate::{RowKind, budgets};

/// The subject of the cells whose budget figure is not shown.
pub const UNSHOWN: &str = "budget columns";

/// The note a report with such cells carries.
const NOT_SHOWN_NOTE: &str = "Budget and Budget Variance are not shown on a group whose budgets \
     are only on the groups and ledgers under it, because no page says they are added up, nor on \
     the Profit & Loss A/c and the difference in opening balances, because no page explains the \
     product's figures there.";

/// The subject of the cells whose budget is for another period than the report's.
const OTHER_PERIOD: &str = "budget columns: a budget over another period";

/// The note a report with such cells carries.
const OTHER_PERIOD_NOTE: &str = "Budget and Budget Variance are not shown where the budget's \
     Period of Budget is not the report's period, because no page says how a budget is \
     apportioned over part of its period; set the report's period to the budget's.";

/// The title of the Trial Balance with budget columns.
pub const TRIAL_BALANCE_TITLE: &str = "Trial Balance: Budget Variance";

/// The title of the Group Summary with budget columns.
pub const GROUP_SUMMARY_TITLE: &str = "Group Summary: Budget Variance";

/// The budget a report of `kind` has the columns of, and the group when it is a Group Summary;
/// `None` for a report without budget columns.
#[must_use]
pub fn budget_of(kind: &ReportKind) -> Option<(Option<GroupId>, &str)> {
    match kind {
        ReportKind::Analysis(AnalysisKind::TrialBalanceBudget(name)) => Some((None, name)),
        ReportKind::Analysis(AnalysisKind::GroupSummaryBudget(group, name)) => {
            Some((Some(*group), name))
        }
        ReportKind::Analysis(
            AnalysisKind::RatioAnalysis
            | AnalysisKind::CashFlow
            | AnalysisKind::CashFlowSummary
            | AnalysisKind::CashFlowProjection { .. }
            | AnalysisKind::FundsFlow
            | AnalysisKind::FundsFlowSummary
            | AnalysisKind::BudgetVariance(_)
            | AnalysisKind::MsmeDues
            | AnalysisKind::MsmeYearEnd
            | AnalysisKind::CashBankBook
            | AnalysisKind::Schedule3BalanceSheet
            | AnalysisKind::Schedule3ProfitAndLoss
            | AnalysisKind::MsmeInterest
            | AnalysisKind::MsmePaidLater
            | AnalysisKind::CreditLimits
            | AnalysisKind::Interest
            | AnalysisKind::LedgerInterest(_)
            | AnalysisKind::InCurrency(..),
        )
        | ReportKind::TrialBalance
        | ReportKind::BalanceSheet
        | ReportKind::ProfitAndLoss
        | ReportKind::GroupSummary(_)
        | ReportKind::GroupLedgers(_)
        | ReportKind::LedgerVouchers(_)
        | ReportKind::DayBook
        | ReportKind::Register(_)
        | ReportKind::Outstanding { .. }
        | ReportKind::StockSummary
        | ReportKind::GodownSummary
        | ReportKind::BatchSummary
        | ReportKind::CostCategorySummary
        | ReportKind::CostCentreBreakup(_)
        | ReportKind::CostLedgerBreakup(_)
        | ReportKind::ChequeRegister
        | ReportKind::Audit(_)
        | ReportKind::Forex(_) => None,
    }
}

/// The report kind a group row of a report of `kind` drills into: the group's summary with the
/// same budget's columns when `kind` has them, its plain summary otherwise.
#[must_use]
pub fn group_drill_kind(kind: &ReportKind, group: GroupId) -> ReportKind {
    match budget_of(kind) {
        Some((_, name)) => {
            ReportKind::Analysis(AnalysisKind::GroupSummaryBudget(group, name.to_owned()))
        }
        None => ReportKind::GroupSummary(group),
    }
}

/// The report the budget columns are added to: the Trial Balance, or the Group Summary of a group,
/// with `params`'s period, date and scenario. `None` when `params.kind` has no budget columns.
#[must_use]
pub fn base_params(params: &ReportParams) -> Option<ReportParams> {
    let (group, _) = budget_of(&params.kind)?;
    let kind = match group {
        Some(group) => ReportKind::GroupSummary(group),
        None => ReportKind::TrialBalance,
    };
    Some(ReportParams {
        kind,
        ..params.clone()
    })
}

/// `base` (the Trial Balance or a Group Summary run with [`base_params`]) with the Budget, Actuals
/// and Budget Variance columns of `budget` in place of its Debit and Credit.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` does not name `budget`, `base` is not the report
/// [`base_params`] gives, a base cell is not an amount, or a stored amount is negative;
/// [`ReportError::NotFound`] when a posting names a ledger or voucher type that does not exist;
/// [`ReportError::Money`] on overflow.
pub fn budget_columns(
    books: &Books,
    params: &ReportParams,
    budget: &Budget,
    base: &Report,
) -> Result<Outcome<Report>, ReportError> {
    let of = budget_of(&params.kind);
    let named = of.is_some_and(|(_, name)| name == budget.name);
    let base_kind = base_params(params).map(|p| p.kind);
    if !named || base_kind.as_ref() != Some(&base.params.kind) {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: format!(
                "the budget columns engine was given the budget {} and the report {}",
                budget.name, base.title
            ),
        });
    }
    if let Some(refused) = budgets::refused(params) {
        return Ok(refused);
    }
    let from = Some(params.period.from());
    let nett = match budgets::balances(books, params, from, params.period.to())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let subject = of.and_then(|(group, _)| group);
    let ctx = Ctx {
        books,
        params,
        budget,
        nett: &nett,
    };
    let mut rows = Vec::with_capacity(base.rows.len());
    for row in &base.rows {
        rows.push(ctx.row(row, subject)?);
    }
    let title = match subject {
        Some(_) => format!("{}: {}", base.title, budget.name),
        None => format!("{} ({})", base.title, budget.name),
    };
    let mut notes = base.notes.clone();
    let unshown = |other: bool| {
        rows.iter().flat_map(|r| r.cells.iter()).any(|c| {
            matches!(c, Cell::Unsupported(u)
                if u.what.starts_with(UNSHOWN) && u.what.starts_with(OTHER_PERIOD) == other)
        })
    };
    if unshown(false) {
        notes.push(NOT_SHOWN_NOTE.to_owned());
    }
    if unshown(true) {
        notes.push(OTHER_PERIOD_NOTE.to_owned());
    }
    notes.push(format!(
        "{}: {} to {}. Budget Variance = Budget - Actuals, on the budget's side; a negative \
         variance means the budget is exceeded.",
        budget.name,
        budget.period.from(),
        budget.period.to()
    ));
    Ok(Outcome::Value(Report {
        title,
        params: params.clone(),
        columns: ["Budget", "Actuals", "Budget Variance"]
            .into_iter()
            .map(|label| ColumnHeader {
                label: label.to_owned(),
                period: None,
            })
            .collect(),
        rows,
        totals: vec![Cell::Empty, Cell::Empty, Cell::Empty],
        notes,
    }))
}

/// What every row reads.
struct Ctx<'a> {
    books: &'a Books,
    params: &'a ReportParams,
    budget: &'a Budget,
    nett: &'a BTreeMap<LedgerId, Paise>,
}

/// What a row stands for.
enum Target {
    Group(GroupId),
    Ledger(LedgerId),
    /// A row whose budget figure no page explains.
    Unexplained,
}

impl Ctx<'_> {
    /// The row with its three cells. `subject` is the group a Group Summary is of: its net balance
    /// row stands for that group.
    fn row(&self, row: &ReportRow, subject: Option<GroupId>) -> Result<ReportRow, ReportError> {
        if let Some(cells) = not_final(row) {
            return Ok(ReportRow {
                cells,
                ..row.clone()
            });
        }
        let closing = closing_of(row)?;
        let target = match &row.key {
            Some(DrillKey::Group(group)) => Target::Group(*group),
            Some(DrillKey::Ledger(ledger)) if self.is_profit_and_loss(*ledger) => {
                Target::Unexplained
            }
            Some(DrillKey::Ledger(ledger)) => Target::Ledger(*ledger),
            None => match (row.kind, subject) {
                (RowKind::Subtotal, Some(group)) => Target::Group(group),
                (
                    RowKind::Group
                    | RowKind::Ledger
                    | RowKind::Voucher
                    | RowKind::Item
                    | RowKind::Bill
                    | RowKind::Difference
                    | RowKind::Subtotal
                    | RowKind::Text,
                    _,
                ) => Target::Unexplained,
            },
            Some(
                DrillKey::Voucher(_)
                | DrillKey::Item(_)
                | DrillKey::Bill { .. }
                | DrillKey::CostCentre(_)
                | DrillKey::Analysis(_),
            ) => Target::Unexplained,
        };
        let cells = match target {
            Target::Group(group) => self.group_cells(group, closing)?,
            Target::Ledger(ledger) => self.ledger_cells(ledger, closing)?,
            Target::Unexplained => unexplained(closing)?,
        };
        Ok(ReportRow {
            cells,
            ..row.clone()
        })
    }

    fn is_profit_and_loss(&self, ledger: LedgerId) -> bool {
        self.books
            .masters
            .ledgers
            .get(&ledger)
            .is_some_and(|l| l.reserved == Some(ReservedLedger::ProfitAndLoss))
    }

    /// The cells of a group row.
    fn group_cells(&self, group: GroupId, closing: Paise) -> Result<Vec<Cell>, ReportError> {
        let line =
            self.budget.lines.iter().find(
                |line| matches!(line.target, BudgetTarget::Group { group: g, .. } if g == group),
            );
        if let Some(line) = line
            && let BudgetTarget::Group { basis, .. } = line.target
        {
            let nett = budgets::group_sum(self.books, group, self.nett)?;
            return self.budgeted(line.amount, basis, closing, nett);
        }
        if self.budgeted_under(group)? {
            let why = Unsupported {
                what: format!("{UNSHOWN}: the budget of a group from the budgets under it"),
                reason: "no page says whether the budgets of the groups and ledgers under a group \
                         are added up"
                    .to_owned(),
            };
            return Ok(vec![
                Cell::Unsupported(why.clone()),
                actual_cell(closing)?,
                Cell::Unsupported(why),
            ]);
        }
        unbudgeted(closing)
    }

    /// The cells of a ledger row.
    fn ledger_cells(&self, ledger: LedgerId, closing: Paise) -> Result<Vec<Cell>, ReportError> {
        let line = self.budget.lines.iter().find_map(|line| match line.target {
            BudgetTarget::Ledger { ledger: l, basis } if l == ledger => Some((line.amount, basis)),
            BudgetTarget::Ledger { .. }
            | BudgetTarget::Group { .. }
            | BudgetTarget::CostCentre { .. } => None,
        });
        match line {
            Some((amount, basis)) => {
                let nett = self.nett.get(&ledger).copied().unwrap_or(Paise::ZERO);
                self.budgeted(amount, basis, closing, nett)
            }
            None => unbudgeted(closing),
        }
    }

    /// Whether a group or ledger strictly under `group` has a line.
    fn budgeted_under(&self, group: GroupId) -> Result<bool, ReportError> {
        for line in &self.budget.lines {
            let start = match line.target {
                BudgetTarget::Group { group: g, .. } if g == group => continue,
                BudgetTarget::Group { group: g, .. } => Some(g),
                BudgetTarget::Ledger { ledger, .. } => self
                    .books
                    .masters
                    .ledgers
                    .get(&ledger)
                    .and_then(|l| l.group),
                BudgetTarget::CostCentre { .. } => continue,
            };
            if budgets::under_group(self.books, start, group)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Budget, Actuals and Variance of a budgeted row, the actual read as `basis` measures it.
    fn budgeted(
        &self,
        amount: SignedAmount,
        basis: BudgetBasis,
        closing: Paise,
        nett: Paise,
    ) -> Result<Vec<Cell>, ReportError> {
        let actual = budgets::basis_actual(
            self.params,
            self.budget,
            basis,
            &BTreeMap::new(),
            &BTreeMap::new(),
            |_| match basis {
                BudgetBasis::ClosingBalance => Ok(closing),
                BudgetBasis::NettTransactions => Ok(nett),
            },
        )?;
        match actual {
            Actual::Value(debit_positive) => {
                let variance = budgets::on_side(budgets::signed(amount)?, amount.side)?
                    .checked_sub(budgets::on_side(debit_positive, amount.side)?)?;
                Ok(vec![
                    Cell::Amount(amount),
                    actual_cell(debit_positive)?,
                    Cell::Signed(variance),
                ])
            }
            // The budget's figure for the report's period is what is not known; the actual is.
            Actual::Unsupported(why) => {
                let why = Unsupported {
                    what: format!("{OTHER_PERIOD}: {}", why.what),
                    reason: why.reason,
                };
                let actual = match basis {
                    BudgetBasis::ClosingBalance => closing,
                    BudgetBasis::NettTransactions => nett,
                };
                Ok(vec![
                    Cell::Unsupported(why.clone()),
                    actual_cell(actual)?,
                    Cell::Unsupported(why),
                ])
            }
        }
    }
}

/// The cells of a row whose balance the base report gives as not known or as provisional (in a year
/// after the first, the profit brought forward and what holds it): that balance in Actuals as the
/// base has it, and no variance from it. `None` for a row with plain amounts.
fn not_final(row: &ReportRow) -> Option<Vec<Cell>> {
    let (cell, reason) = row.cells.iter().find_map(|cell| match cell {
        Cell::Unsupported(u) => Some((cell, u.reason.clone())),
        Cell::Provisional { reason, .. } => Some((cell, reason.clone())),
        Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty => None,
    })?;
    let why = Unsupported {
        what: format!("{UNSHOWN} on this row"),
        reason,
    };
    Some(vec![
        Cell::Unsupported(why.clone()),
        cell.clone(),
        Cell::Unsupported(why),
    ])
}

/// The debit-positive closing balance a base row shows in its Debit and Credit cells.
fn closing_of(row: &ReportRow) -> Result<Paise, ReportError> {
    let mut sum = Paise::ZERO;
    for cell in &row.cells {
        match cell {
            Cell::Amount(amount) => sum = sum.checked_add(budgets::signed(*amount)?)?,
            Cell::Empty => {}
            Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Provisional { .. }
            | Cell::Unsupported(_) => {
                return Err(ReportError::Invalid {
                    field: "base".to_owned(),
                    reason: format!("the row {} is not a debit and credit balance", row.label),
                });
            }
        }
    }
    Ok(sum)
}

/// The Actuals cell of a debit-positive figure: empty when zero.
fn actual_cell(debit_positive: Paise) -> Result<Cell, ReportError> {
    if debit_positive.is_zero() {
        Ok(Cell::Empty)
    } else {
        Ok(Cell::Amount(SignedAmount::from_signed(debit_positive)?))
    }
}

/// A row without a budget: its closing balance alone.
fn unbudgeted(closing: Paise) -> Result<Vec<Cell>, ReportError> {
    Ok(vec![Cell::Empty, actual_cell(closing)?, Cell::Empty])
}

/// A row whose budget figure no page explains.
fn unexplained(closing: Paise) -> Result<Vec<Cell>, ReportError> {
    let why = Unsupported {
        what: format!("{UNSHOWN} on this row"),
        reason: "the product shows a budget figure on the Profit & Loss A/c and the difference in \
                 opening balances that no page explains"
            .to_owned(),
    };
    Ok(vec![
        Cell::Unsupported(why.clone()),
        actual_cell(closing)?,
        Cell::Unsupported(why),
    ])
}
