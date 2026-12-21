//! Reading the budgets for the budgets screen and parsing what its forms give.

use std::str::FromStr;

use ledgerly_api::{Api, Budget, BudgetBasis, BudgetLine, BudgetTarget, CentreFigure};
use ledgerly_core::{Decimal, RoundingRule, round_rupees_to_paise};
use ledgerly_core::{DrCr, Outcome, Paise, Period, SignedAmount};
use ledgerly_model::Books;

use crate::i18n::{t, tf};
use crate::shell::submit::save_opened;

use super::{BudgetRow, LineForm, LineRow};

/// Reads the budgets, each with its masters' names.
pub(super) fn read_all(api: &mut Api) -> Result<Vec<(BudgetRow, Budget)>, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let budgets = api.budgets().map_err(|e| e.to_string())?;
    Ok(budgets
        .into_iter()
        .map(|b| (budget_row(&books, &b), b))
        .collect())
}

/// One budget as the screen shows it.
fn budget_row(books: &Books, b: &Budget) -> BudgetRow {
    let lines =
        b.lines
            .iter()
            .map(|l| {
                let (master, how) = match l.target {
                    BudgetTarget::Group { group, basis } => (
                        books
                            .masters
                            .groups
                            .get(&group)
                            .map_or_else(|| format!("group {}", group.0), |g| g.name.clone()),
                        basis.label(),
                    ),
                    BudgetTarget::Ledger { ledger, basis } => (
                        books
                            .masters
                            .ledgers
                            .get(&ledger)
                            .map_or_else(|| format!("ledger {}", ledger.0), |x| x.name.clone()),
                        basis.label(),
                    ),
                    BudgetTarget::CostCentre { centre, figure } => (
                        books.masters.cost_centres.get(&centre).map_or_else(
                            || format!("cost centre {}", centre.0),
                            |c| c.name.clone(),
                        ),
                        figure.label(),
                    ),
                };
                LineRow {
                    master,
                    how: crate::i18n::lit(how),
                    amount: l.amount,
                }
            })
            .collect();
    BudgetRow {
        name: b.name.clone(),
        under: b.under.clone(),
        period: b.period,
        lines,
    }
}

/// The API's answer to a change: `Err` with its reason when it was refused or failed.
pub(super) fn refusal(answer: Result<Outcome<()>, String>) -> Result<(), String> {
    match answer {
        Ok(Outcome::Value(())) => Ok(()),
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => Err(e),
    }
}

/// A DD-MM-YYYY date.
fn parse_date(text: &str) -> Result<ledgerly_core::Date, String> {
    let format = time::macros::format_description!("[day]-[month]-[year]");
    ledgerly_core::Date::parse(text.trim(), &format)
        .map_err(|_| tf("budgets.err.date", &[("text", text.trim())]))
}

/// The Period of Budget the form gives.
///
/// # Errors
/// The reason when a date is not DD-MM-YYYY or the first is after the last.
pub fn parse_period(from: &str, to: &str) -> Result<Period, String> {
    Period::new(parse_date(from)?, parse_date(to)?).map_err(|_| t("budgets.err.period"))
}

/// Rupees with at most two places, as paise.
///
/// # Errors
/// The reason when the text is not such an amount or is negative.
pub fn parse_rupees(text: &str) -> Result<Paise, String> {
    let bad = || tf("budgets.err.amount", &[("text", text.trim())]);
    let value = Decimal::from_str(text.trim().replace(',', "").as_str()).map_err(|_| bad())?;
    if value.is_sign_negative() || value.round_dp(2) != value {
        return Err(bad());
    }
    round_rupees_to_paise(value, RoundingRule::Truncate).map_err(|_| bad())
}

/// The line the form gives, its master found by name in `books`.
///
/// # Errors
/// The reason when the master names nothing or more than one thing, the type or side is not one
/// of the choices, or the amount is not an amount.
pub fn line_of(books: &Books, f: &LineForm) -> Result<BudgetLine, String> {
    let name = f.master.trim();
    let groups: Vec<_> = books
        .masters
        .groups
        .values()
        .filter(|g| g.name.eq_ignore_ascii_case(name))
        .map(|g| g.id)
        .collect();
    let ledgers: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name.eq_ignore_ascii_case(name))
        .map(|l| l.id)
        .collect();
    let centres: Vec<_> = books
        .masters
        .cost_centres
        .values()
        .filter(|c| c.name.eq_ignore_ascii_case(name))
        .map(|c| c.id)
        .collect();
    let how = f.how.trim().to_lowercase();
    let basis = || match how.as_str() {
        "closing balance" => Ok(BudgetBasis::ClosingBalance),
        "nett transactions" => Ok(BudgetBasis::NettTransactions),
        _ => Err(t("budgets.err.basis")),
    };
    let target = match (groups.as_slice(), ledgers.as_slice(), centres.as_slice()) {
        ([group], [], []) => BudgetTarget::Group {
            group: *group,
            basis: basis()?,
        },
        ([], [ledger], []) => BudgetTarget::Ledger {
            ledger: *ledger,
            basis: basis()?,
        },
        ([], [], [centre]) => BudgetTarget::CostCentre {
            centre: *centre,
            figure: match how.as_str() {
                "expenses" => CentreFigure::Expenses,
                "income" => CentreFigure::Income,
                "closing balance" => CentreFigure::ClosingBalance,
                _ => return Err(t("budgets.err.figure")),
            },
        },
        ([], [], []) => return Err(tf("budgets.err.no_master", &[("name", name)])),
        _ => return Err(tf("budgets.err.many_masters", &[("name", name)])),
    };
    let amount = parse_rupees(&f.amount)?;
    let amount = match f.side.trim().to_lowercase().as_str() {
        "dr" => SignedAmount::dr(amount),
        "cr" => SignedAmount::cr(amount),
        _ => return Err(t("budgets.err.side")),
    };
    Ok(BudgetLine { target, amount })
}

/// Sets the line the form gives: only while the budget has on that master what `opened`, the
/// budgets listed when the form opened, showed.
pub(super) fn set_line(api: &mut Api, opened: &[Budget], f: &LineForm) -> Result<(), String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let line = line_of(&books, f)?;
    let name = f.budget.trim();
    let held = |budgets: &[Budget]| {
        budgets
            .iter()
            .find(|b| b.name.eq_ignore_ascii_case(name))
            .and_then(|b| b.line_on(&line.target))
            .cloned()
    };
    refusal(save_opened(
        api,
        "budgets.title",
        &held(opened),
        |api| Ok(held(&api.budgets()?)),
        |api| api.set_budget_line(name, line.clone()),
    ))
}

/// An amount with its side, Indian grouping ("25,000.00 Dr").
pub(super) fn amount_text(a: SignedAmount) -> String {
    let side = match a.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    format!("{} {side}", crate::ui::format::amount(a.amount))
}
