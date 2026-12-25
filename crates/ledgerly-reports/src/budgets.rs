//! Budgets and their variance (round s26): a budget's lines on groups, ledgers and cost centres,
//! and the Budget Variance report that sets each line against the books.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`: a budget has a
//!   Name, Under, a Period of Budget (From, To) and budgets for groups, ledgers and cost centres;
//!   the Type of Budget of a group or ledger is On Nett Transactions or On Closing Balance; the
//!   variance shows Budget, Actuals and Budget Variance.
//! - `help.tallysolutions.com/article/te9rel62/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm`:
//!   "Corporate Budget - Actuals = Corporate Budget Variance"; a negative variance means the
//!   actual has exceeded the budget.
//! - `help.tallysolutions.com/article/te9rel53/Advanced_Features/Advanced_Accounting_Features/Budget_for_Ledger_Account.htm`:
//!   On Nett Transactions is the "debit amount for the specified period after reducing the
//!   credits", opening and closing balances excluded; On Closing Balance "the actual Opening
//!   Balance is also taken into account" and "each month has the same budget value".
//! - `help.tallysolutions.com/article/te9rel61/Advanced_Features/Advanced_Accounting_Features/Creating_Budgets_for_Cost_Centres.htm`:
//!   a cost centre's budget is entered as Expenses, Income and Closing Balance.
//!
//! Rules that are ours, each because no page states one:
//! - The pages say a Nett Transactions budget "automatically gets apportioned over the period"
//!   but not how, so the line is computed only when the report period is the budget's period;
//!   otherwise its Actuals and Variance are `Unsupported`.
//! - A Closing Balance line is computed for a report date inside the budget period, the same
//!   budget for every month; outside it the line is `Unsupported`.
//! - Budget and actual are compared on the budget's own side: a Cr budget is set against the
//!   credit balance, so that a negative variance means exceeded for income as for expenses.
//! - No page says which figure of the books a cost centre's budget is compared with, so its
//!   Actuals and Variance are `Unsupported`.
//!
//! Postings count as in the trial balance, under the scenario asked: the actuals are the balances
//! that scenario's trial balance shows, and a note names it. A filter by ledger or group keeps the
//! lines set on what it selects (a line has its own figures, and no total is drawn, so no figure
//! changes). A filter by voucher type or item, exceptions only and comparative or monthly columns
//! are `Unsupported`.

use std::collections::BTreeMap;

use ledgerly_core::{
    CostCentreId, Date, DrCr, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, Unsupported,
};
use ledgerly_model::{Books, ReservedLedger, Scenario};
use serde::{Deserialize, Serialize};

use crate::analysis::AnalysisKind;
use crate::row_filter;
use crate::scenario::Inclusion;
use crate::year_start::YearStart;
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The report's title.
pub const TITLE: &str = "Budget Variance";

/// A budget: its name, the budget it is under, its period and its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    /// The budget's name, unique among the company's budgets.
    pub name: String,
    /// The name of the budget this one is under; `None` for Primary.
    pub under: Option<String>,
    /// The Period of Budget.
    pub period: Period,
    /// The budgeted groups, ledgers and cost centres, in the order they were set.
    pub lines: Vec<BudgetLine>,
}

impl BudgetTarget {
    /// Whether `other` is on the same master (and, for a cost centre, the same figure): a budget
    /// has one line on it.
    #[must_use]
    pub fn is_on_the_master_of(&self, other: &Self) -> bool {
        match (self, other) {
            (BudgetTarget::Group { group: old, .. }, BudgetTarget::Group { group, .. }) => {
                old == group
            }
            (BudgetTarget::Ledger { ledger: old, .. }, BudgetTarget::Ledger { ledger, .. }) => {
                old == ledger
            }
            (
                BudgetTarget::CostCentre {
                    centre: old_centre,
                    figure: old_figure,
                },
                BudgetTarget::CostCentre { centre, figure },
            ) => old_centre == centre && old_figure == figure,
            (
                BudgetTarget::Group { .. }
                | BudgetTarget::Ledger { .. }
                | BudgetTarget::CostCentre { .. },
                BudgetTarget::Group { .. }
                | BudgetTarget::Ledger { .. }
                | BudgetTarget::CostCentre { .. },
            ) => false,
        }
    }
}

impl Budget {
    /// The line on the master of `target`, if the budget has one.
    #[must_use]
    pub fn line_on(&self, target: &BudgetTarget) -> Option<&BudgetLine> {
        self.lines
            .iter()
            .find(|l| l.target.is_on_the_master_of(target))
    }
}

/// One budgeted group, ledger or cost centre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLine {
    /// What is budgeted, and how.
    pub target: BudgetTarget,
    /// The budgeted amount and its side.
    pub amount: SignedAmount,
}

/// What a budget line is set on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetTarget {
    /// A group, with its Type of Budget.
    Group {
        /// The group.
        group: GroupId,
        /// The Type of Budget.
        basis: BudgetBasis,
    },
    /// A ledger, with its Type of Budget.
    Ledger {
        /// The ledger.
        ledger: LedgerId,
        /// The Type of Budget.
        basis: BudgetBasis,
    },
    /// A cost centre, with the figure budgeted.
    CostCentre {
        /// The cost centre.
        centre: CostCentreId,
        /// Expenses, Income or Closing Balance.
        figure: CentreFigure,
    },
}

/// The Type of Budget of a group or ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetBasis {
    /// On Closing Balance: the balance on the report date, the opening included.
    ClosingBalance,
    /// On Nett Transactions: the period's debits less its credits, the opening excluded.
    NettTransactions,
}

impl BudgetBasis {
    /// The label the budget master gives the type.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            BudgetBasis::ClosingBalance => "On Closing Balance",
            BudgetBasis::NettTransactions => "On Nett Transactions",
        }
    }
}

/// The figure a cost centre's budget is set on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CentreFigure {
    /// Expenses.
    Expenses,
    /// Income.
    Income,
    /// Closing Balance.
    ClosingBalance,
}

impl CentreFigure {
    /// The label the cost centre budget screen gives the figure.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            CentreFigure::Expenses => "Expenses",
            CentreFigure::Income => "Income",
            CentreFigure::ClosingBalance => "Closing Balance",
        }
    }
}

/// The Budget Variance of `budget` for `params`.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not the variance of `budget`, or a stored amount
/// is negative; [`ReportError::NotFound`] when a line or posting names a group, ledger, cost
/// centre or voucher type that does not exist; [`ReportError::Money`] on overflow.
pub fn budget_variance(
    books: &Books,
    params: &ReportParams,
    budget: &Budget,
) -> Result<Outcome<Report>, ReportError> {
    let wanted = ReportKind::Analysis(AnalysisKind::BudgetVariance(budget.name.clone()));
    if params.kind != wanted {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: format!(
                "the budget variance engine was given the budget {}",
                budget.name
            ),
        });
    }
    if let Some(refused) = refused_layout(params) {
        return Ok(refused);
    }
    if !(params.filter.voucher_types.is_empty() && params.filter.items.is_empty()) {
        return Ok(Outcome::unsupported(
            "budget variance: a filter by voucher type or item",
            "a budget is set on a group, ledger or cost centre; filter by ledger or group",
        ));
    }
    row_filter::known(books, &params.filter)?;
    let closing = match balances(books, params, None, params.as_of)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let from = Some(params.period.from());
    let nett = match balances(books, params, from, params.period.to())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut rows = Vec::with_capacity(budget.lines.len());
    for line in &budget.lines {
        if !selected(books, &line.target, &params.filter)? {
            continue;
        }
        rows.push(row(books, params, budget, line, &closing, &nett)?);
    }
    let mut notes = vec![format!(
        "{}: {} to {}. Budget Variance = Budget - Actuals, on the budget's side; a negative \
         variance means the budget is exceeded.",
        budget.name,
        budget.period.from(),
        budget.period.to()
    )];
    if params.scenario != Scenario::Actual {
        notes.push(crate::scenario::words(books, &params.scenario));
    }
    if rows.len() < budget.lines.len() {
        notes.push(format!(
            "Filtered: {} of the budget's {} lines are shown.",
            rows.len(),
            budget.lines.len()
        ));
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: ["Type of Budget", "Budget", "Actuals", "Budget Variance"]
            .into_iter()
            .map(|label| ColumnHeader {
                label: label.to_owned(),
                period: None,
            })
            .collect(),
        rows,
        // The lines sit on both sides and mix types, so they are not added up.
        totals: vec![Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty],
        notes,
    }))
}

/// The reason a report with budget columns cannot be drawn for `params`, if any: comparative or
/// monthly columns, a filter or exceptions only.
#[must_use]
pub fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    if params.filter != ReportFilter::default() {
        return Some(Outcome::unsupported(
            "budget columns: filters",
            "the budget columns are laid beside the whole report; clear the filter",
        ));
    }
    refused_layout(params)
}

/// Whether the filter keeps a budget's line on `target`. A cost centre is no ledger or group, so a
/// filter by either leaves its lines out, as a filter by ledger does a group's.
fn selected(
    books: &Books,
    target: &BudgetTarget,
    filter: &ReportFilter,
) -> Result<bool, ReportError> {
    match target {
        BudgetTarget::Group { group, .. } => Ok(filter.ledgers.is_empty()
            && row_filter::in_groups(books, Some(*group), &filter.groups)?),
        BudgetTarget::Ledger { ledger, .. } => match books.masters.ledgers.get(ledger) {
            Some(master) => row_filter::passes(books, master, filter),
            // The row names the missing ledger.
            None => Ok(true),
        },
        BudgetTarget::CostCentre { .. } => Ok(!row_filter::ledgers_only(filter)),
    }
}

/// The layouts neither the variance nor the budget columns have.
fn refused_layout(params: &ReportParams) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "budget variance: comparative or monthly columns",
                "no page says how a budget is spread over columns; run one report per period",
            ));
        }
    }
    if params.exceptions_only {
        return Some(Outcome::unsupported(
            "budget variance: exceptions only",
            "no exception rules are defined for a budget",
        ));
    }
    None
}

/// Debit-positive balance of every ledger under the scenario of `params`: when `from` is `None`, the
/// balance at the start of the year ([`crate::year_start`]) plus the counted postings since, up to
/// `to` (the closing balance; [`closing_refusal`] names the ledgers it is not right for), or the
/// counted postings dated from `from` to `to` alone.
pub(crate) fn balances(
    books: &Books,
    params: &ReportParams,
    from: Option<Date>,
    to: Date,
) -> Result<Outcome<BTreeMap<LedgerId, Paise>>, ReportError> {
    let scenario = &params.scenario;
    crate::scenario::check(books, scenario)?;
    let year = YearStart::of(books, params)?;
    let mut by_ledger: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    if from.is_none() {
        for (id, ledger) in &books.masters.ledgers {
            if let Outcome::Value(start) = year.opening(ledger)? {
                by_ledger.insert(*id, start);
            }
        }
    }
    for p in &books.postings {
        let before = match from {
            Some(first) => p.date < first,
            None => year.closed(p.ledger, p.date),
        };
        if p.date > to || before {
            continue;
        }
        match crate::scenario::posting(books, p, scenario, to)? {
            Inclusion::Include => {}
            Inclusion::Exclude => continue,
            Inclusion::Unsupported(reason) => {
                return Ok(Outcome::unsupported(
                    "budget variance: memorandum or reversing journal vouchers in a named scenario",
                    reason,
                ));
            }
        }
        let entry = by_ledger.entry(p.ledger).or_insert(Paise::ZERO);
        *entry = entry.checked_add(signed(p.amount)?)?;
    }
    Ok(Outcome::Value(by_ledger))
}

/// Why the closing balance of `target` is not one [`balances`] gives, if it is not: in a year after
/// the first, a Stock-in-Hand ledger without a value at the year start, or the Profit & Loss A/c,
/// which carries the earlier years' profit and so needs the stock's value.
fn closing_refusal(
    books: &Books,
    params: &ReportParams,
    target: &BudgetTarget,
) -> Result<Option<Unsupported>, ReportError> {
    let year = YearStart::of(books, params)?;
    if !year.is_later() {
        return Ok(None);
    }
    for (id, ledger) in &books.masters.ledgers {
        let measured = match target {
            BudgetTarget::Group { group, .. } => under_group(books, ledger.group, *group)?,
            BudgetTarget::Ledger { ledger, .. } => ledger == id,
            BudgetTarget::CostCentre { .. } => false,
        };
        if !measured {
            continue;
        }
        if ledger.reserved == Some(ReservedLedger::ProfitAndLoss) {
            return Ok(Some(Unsupported {
                what: "budget variance: the Profit & Loss A/c after the first year".to_owned(),
                reason: "it carries the profit of the earlier years, which this report does not \
                         work out; the trial balance shows it"
                    .to_owned(),
            }));
        }
        if let Outcome::Unsupported(u) = year.opening(ledger)? {
            return Ok(Some(u));
        }
    }
    Ok(None)
}

/// The actual of a line on `basis`, [`basis_actual`] checked by [`closing_refusal`].
fn line_actual(
    (books, params, budget): (&Books, &ReportParams, &Budget),
    line: &BudgetLine,
    basis: BudgetBasis,
    closing: &BTreeMap<LedgerId, Paise>,
    nett: &BTreeMap<LedgerId, Paise>,
    read: impl Fn(&BTreeMap<LedgerId, Paise>) -> Result<Paise, ReportError>,
) -> Result<Actual, ReportError> {
    let refused = match basis {
        BudgetBasis::ClosingBalance => closing_refusal(books, params, &line.target)?,
        BudgetBasis::NettTransactions => None,
    };
    match refused {
        Some(why) => Ok(Actual::Unsupported(why)),
        None => basis_actual(params, budget, basis, closing, nett, read),
    }
}

/// Debit-positive value of a stored amount, rejecting a negative one.
pub(crate) fn signed(amount: SignedAmount) -> Result<Paise, ReportError> {
    if amount.amount.is_negative() {
        return Err(ReportError::Invalid {
            field: "amount".to_owned(),
            reason: "a stored amount is negative".to_owned(),
        });
    }
    Ok(amount.to_signed()?)
}

/// The variance row of one line.
fn row(
    books: &Books,
    params: &ReportParams,
    budget: &Budget,
    line: &BudgetLine,
    closing: &BTreeMap<LedgerId, Paise>,
    nett: &BTreeMap<LedgerId, Paise>,
) -> Result<ReportRow, ReportError> {
    let of = (books, params, budget);
    let (key, label, kind, type_label, actual) = match line.target {
        BudgetTarget::Group { group, basis } => {
            let name = group_name(books, group)?;
            let actual = line_actual(of, line, basis, closing, nett, |b| {
                group_sum(books, group, b)
            })?;
            (
                DrillKey::Group(group),
                name,
                RowKind::Group,
                basis.label(),
                actual,
            )
        }
        BudgetTarget::Ledger { ledger, basis } => {
            let name = books
                .masters
                .ledgers
                .get(&ledger)
                .map(|l| l.name.clone())
                .ok_or_else(|| ReportError::NotFound {
                    what: format!("ledger {} of budget {}", ledger.0, budget.name),
                })?;
            let actual = line_actual(of, line, basis, closing, nett, |b| {
                Ok(b.get(&ledger).copied().unwrap_or(Paise::ZERO))
            })?;
            (
                DrillKey::Ledger(ledger),
                name,
                RowKind::Ledger,
                basis.label(),
                actual,
            )
        }
        BudgetTarget::CostCentre { centre, figure } => {
            let name = books
                .masters
                .cost_centres
                .get(&centre)
                .map(|c| c.name.clone())
                .ok_or_else(|| ReportError::NotFound {
                    what: format!("cost centre {} of budget {}", centre.0, budget.name),
                })?;
            let actual = Actual::Unsupported(Unsupported {
                what: "budget variance: a cost centre's actuals".to_owned(),
                reason: "no page says which figure of the books a cost centre's budget is \
                         compared with"
                    .to_owned(),
            });
            (
                DrillKey::CostCentre(centre),
                name,
                RowKind::Ledger,
                figure.label(),
                actual,
            )
        }
    };
    Ok(ReportRow {
        key: Some(key),
        label,
        depth: 0,
        kind,
        cells: cells(type_label, line.amount, actual)?,
    })
}

/// A line's actual figure, or why it cannot be had.
pub(crate) enum Actual {
    /// The debit-positive actual.
    Value(Paise),
    /// Not computed.
    Unsupported(Unsupported),
}

/// The actual of a group or ledger line, read from the balances its basis needs; `Unsupported`
/// when the report's period or date is one the basis gives no figure for.
pub(crate) fn basis_actual(
    params: &ReportParams,
    budget: &Budget,
    basis: BudgetBasis,
    closing: &BTreeMap<LedgerId, Paise>,
    nett: &BTreeMap<LedgerId, Paise>,
    read: impl Fn(&BTreeMap<LedgerId, Paise>) -> Result<Paise, ReportError>,
) -> Result<Actual, ReportError> {
    match basis {
        BudgetBasis::NettTransactions => {
            if params.period == budget.period {
                Ok(Actual::Value(read(nett)?))
            } else {
                Ok(Actual::Unsupported(Unsupported {
                    what: "budget variance: a Nett Transactions budget over another period"
                        .to_owned(),
                    reason: format!(
                        "no page says how a budget is apportioned over part of its period; run \
                         the variance for {} to {}",
                        budget.period.from(),
                        budget.period.to()
                    ),
                }))
            }
        }
        BudgetBasis::ClosingBalance => {
            if budget.period.contains(params.as_of) {
                Ok(Actual::Value(read(closing)?))
            } else {
                Ok(Actual::Unsupported(Unsupported {
                    what: "budget variance: a Closing Balance budget outside its period".to_owned(),
                    reason: format!(
                        "the budget's period, {} to {}, does not cover {}",
                        budget.period.from(),
                        budget.period.to(),
                        params.as_of
                    ),
                }))
            }
        }
    }
}

/// The name of `group`.
fn group_name(books: &Books, group: GroupId) -> Result<String, ReportError> {
    books
        .masters
        .groups
        .get(&group)
        .map(|g| g.name.clone())
        .ok_or_else(|| ReportError::NotFound {
            what: format!("group {}", group.0),
        })
}

/// The sum of the balances of every ledger under `group`, at any depth.
pub(crate) fn group_sum(
    books: &Books,
    group: GroupId,
    balances: &BTreeMap<LedgerId, Paise>,
) -> Result<Paise, ReportError> {
    let mut sum = Paise::ZERO;
    for (id, ledger) in &books.masters.ledgers {
        if under_group(books, ledger.group, group)? {
            sum = sum.checked_add(balances.get(id).copied().unwrap_or(Paise::ZERO))?;
        }
    }
    Ok(sum)
}

/// Whether `start` is `group` or sits under it.
pub(crate) fn under_group(
    books: &Books,
    start: Option<GroupId>,
    group: GroupId,
) -> Result<bool, ReportError> {
    let mut next = start;
    // The hop bound stops a cyclic chart.
    for _ in 0..=books.masters.groups.len() {
        let Some(id) = next else {
            return Ok(false);
        };
        if id == group {
            return Ok(true);
        }
        next = books
            .masters
            .groups
            .get(&id)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("group {}", id.0),
            })?
            .parent;
    }
    Err(ReportError::Invalid {
        field: "groups".to_owned(),
        reason: format!("group {} does not reach Primary", group.0),
    })
}

/// Type, Budget, Actuals and Budget Variance.
fn cells(type_label: &str, budget: SignedAmount, actual: Actual) -> Result<Vec<Cell>, ReportError> {
    let (actual_cell, variance_cell) = match actual {
        Actual::Value(debit_positive) => {
            let variance = on_side(signed(budget)?, budget.side)?
                .checked_sub(on_side(debit_positive, budget.side)?)?;
            (
                Cell::Amount(SignedAmount::from_signed(debit_positive)?),
                Cell::Signed(variance),
            )
        }
        Actual::Unsupported(u) => (Cell::Unsupported(u.clone()), Cell::Unsupported(u)),
    };
    Ok(vec![
        Cell::Text(type_label.to_owned()),
        Cell::Amount(budget),
        actual_cell,
        variance_cell,
    ])
}

/// `amount` (debit positive) as measured on `side`: itself for Dr, negated for Cr.
pub(crate) fn on_side(amount: Paise, side: DrCr) -> Result<Paise, ReportError> {
    match side {
        DrCr::Dr => Ok(amount),
        DrCr::Cr => Ok(amount.checked_neg()?),
    }
}
