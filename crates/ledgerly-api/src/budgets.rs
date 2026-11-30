//! The company's budgets (round s26), read by the Budget Variance.
//!
//! A budget is a Name, the budget it is Under, a Period of Budget and budgets for groups, ledgers
//! and cost centres (`help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`,
//! read 2026-11-30). All budgets are kept as one JSON list in a `SettingChanged` event under
//! [`BUDGETS_KEY`]; the last one is in force, and each change records the list before and after
//! it.

use ledgerly_core::{Outcome, Period};
use ledgerly_model::Books;
use ledgerly_reports::budgets::{Budget, BudgetLine, BudgetTarget};
use ledgerly_store::{AuditRecord, Event};

use crate::error::ApiError;
use crate::events::read_all;
use crate::facade::Api;

/// The setting key of the budgets.
const BUDGETS_KEY: &str = "budget.masters";

/// The stored text of the last `SettingChanged` under [`BUDGETS_KEY`], if any.
fn last_text(records: &[AuditRecord]) -> Option<String> {
    records.iter().rev().find_map(|r| {
        if let Event::SettingChanged { key, after, .. } = &r.event
            && key == BUDGETS_KEY
        {
            Some(after.clone())
        } else {
            None
        }
    })
}

/// The budgets the last `SettingChanged` under [`BUDGETS_KEY`] holds; none when there is no such
/// event.
///
/// # Errors
/// [`ApiError::BadSetting`] when the stored list cannot be read.
pub(crate) fn budgets_in(records: &[AuditRecord]) -> Result<Vec<Budget>, ApiError> {
    match last_text(records) {
        None => Ok(Vec::new()),
        Some(text) if text.is_empty() => Ok(Vec::new()),
        Some(text) => serde_json::from_str(&text).map_err(|_| ApiError::BadSetting {
            key: BUDGETS_KEY.to_owned(),
            value: text,
        }),
    }
}

/// Why `line` cannot be set in `books`, if it names a master that does not exist.
fn missing_master(books: &Books, line: &BudgetLine) -> Option<String> {
    match line.target {
        BudgetTarget::Group { group, .. } => (!books.masters.groups.contains_key(&group))
            .then(|| format!("there is no group {}", group.0)),
        BudgetTarget::Ledger { ledger, .. } => (!books.masters.ledgers.contains_key(&ledger))
            .then(|| format!("there is no ledger {}", ledger.0)),
        BudgetTarget::CostCentre { centre, .. } => {
            (!books.masters.cost_centres.contains_key(&centre))
                .then(|| format!("there is no cost centre {}", centre.0))
        }
    }
}

/// Whether two lines are set on the same master (and, for a cost centre, the same figure).
fn same_target(set: &BudgetTarget, new: &BudgetTarget) -> bool {
    match (set, new) {
        (BudgetTarget::Group { group: old, .. }, BudgetTarget::Group { group, .. }) => old == group,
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

impl Api {
    /// The company's budgets, in the order they were created.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// list cannot be read.
    pub fn budgets(&self) -> Result<Vec<Budget>, ApiError> {
        budgets_in(&read_all(self.store())?)
    }

    /// Creates a budget with no lines, as an audited setting change.
    ///
    /// `Unsupported` when the name is empty or already taken (case does not matter), or `under`
    /// names no budget.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed;
    /// [`ApiError::BadSetting`] when the stored list cannot be read.
    pub fn add_budget(
        &mut self,
        name: &str,
        under: Option<&str>,
        period: Period,
    ) -> Result<Outcome<()>, ApiError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Outcome::unsupported("budget", "a budget needs a name"));
        }
        let mut budgets = self.budgets()?;
        if budgets.iter().any(|b| b.name.eq_ignore_ascii_case(name)) {
            return Ok(Outcome::unsupported(
                "budget",
                format!("a budget named {name} already exists"),
            ));
        }
        let under = match under.map(str::trim).filter(|u| !u.is_empty()) {
            None => None,
            Some(u) => match budgets.iter().find(|b| b.name.eq_ignore_ascii_case(u)) {
                Some(b) => Some(b.name.clone()),
                None => {
                    return Ok(Outcome::unsupported(
                        "budget",
                        format!("there is no budget named {u} to put it under"),
                    ));
                }
            },
        };
        budgets.push(Budget {
            name: name.to_owned(),
            under,
            period,
            lines: Vec::new(),
        });
        self.store_budgets(&budgets)
    }

    /// Sets a line of the budget `name`, replacing the line on the same master (and, for a cost
    /// centre, the same figure), as an audited setting change.
    ///
    /// `Unsupported` when no budget has that name, the line names a master that does not exist,
    /// or the amount is negative.
    ///
    /// # Errors
    /// As [`Api::add_budget`].
    pub fn set_budget_line(
        &mut self,
        name: &str,
        line: BudgetLine,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = missing_master(&books, &line) {
            return Ok(Outcome::unsupported("budget line", reason));
        }
        if line.amount.amount.is_negative() {
            return Ok(Outcome::unsupported(
                "budget line",
                "the amount is negative; give it with its Dr or Cr side",
            ));
        }
        let mut budgets = self.budgets()?;
        let Some(budget) = budgets
            .iter_mut()
            .find(|b| b.name.eq_ignore_ascii_case(name.trim()))
        else {
            return Ok(Outcome::unsupported(
                "budget line",
                format!("there is no budget named {name}"),
            ));
        };
        match budget
            .lines
            .iter_mut()
            .find(|l| same_target(&l.target, &line.target))
        {
            Some(existing) => *existing = line,
            None => budget.lines.push(line),
        }
        self.store_budgets(&budgets)
    }

    /// Removes the budget `name`, as an audited setting change.
    ///
    /// `Unsupported` when no budget has that name, or another budget is under it.
    ///
    /// # Errors
    /// As [`Api::add_budget`].
    pub fn remove_budget(&mut self, name: &str) -> Result<Outcome<()>, ApiError> {
        let mut budgets = self.budgets()?;
        let Some(found) = budgets
            .iter()
            .find(|b| b.name.eq_ignore_ascii_case(name.trim()))
            .map(|b| b.name.clone())
        else {
            return Ok(Outcome::unsupported(
                "budget",
                format!("there is no budget named {name}"),
            ));
        };
        if let Some(child) = budgets
            .iter()
            .find(|b| b.under.as_deref() == Some(found.as_str()))
        {
            return Ok(Outcome::unsupported(
                "budget",
                format!(
                    "the budget {} is under {found}; remove it first",
                    child.name
                ),
            ));
        }
        budgets.retain(|b| b.name != found);
        self.store_budgets(&budgets)
    }

    fn store_budgets(&mut self, budgets: &[Budget]) -> Result<Outcome<()>, ApiError> {
        let records = read_all(self.store())?;
        let before = last_text(&records).unwrap_or_default();
        let after = serde_json::to_string(budgets).map_err(|e| ApiError::BadSetting {
            key: BUDGETS_KEY.to_owned(),
            value: e.to_string(),
        })?;
        let event = Event::SettingChanged {
            key: BUDGETS_KEY.to_owned(),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
