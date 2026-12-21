//! Where a year's balances start (round s110): the one rule by which the trial balance, the group
//! summary, the group ledgers, the ledger reports and the Closing Balance budgets of a year after
//! the first leave out the earlier years' income and expense.
//!
//! # Sources (help.tallysolutions.com, read 2026-12-21)
//!
//! * `/ledgers-and-groups-in-tallyprime/` (updated 23 Nov 2026): the predefined Profit and Loss
//!   ledger is "for reflecting the previous year's profit or loss as the opening balance"; "The
//!   profit or loss from the previous year is carried forward as the opening balance of the ledger."
//! * `/moving-to-the-next-financial-year-india-change-current-period/` (updated 14 Dec 2026): on
//!   changing the period to the new year in the same company, "balances from the previous financial
//!   year are carried forward automatically"; no closing entry is asked for.
//! * `/tally-prime/analysis-verification/verification-charts-accounts-tally/`: an income or expense
//!   ledger with an opening balance is listed as an exception ("Revenue Ledgers having Opening
//!   Balances").
//! * `/article/te9rel62/Reports/MIS_Reports/Opening_Bal_for_RevItems.htm` (Tally.ERP 9, cost
//!   centre reports): opening balances are shown by default "for Non-Revenue Items only", where
//!   revenue items are "all Profit & loss account Items".
//! * `/trial-balance-tally/`: the trial balance does not display the closing stock.
//!
//! # The rule
//!
//! The *year start* of a report is the first day of the accounting year its period starts in. When
//! the books began before that day:
//!
//! * a ledger whose primary group is Income or Expense opens that year at nil: its stored opening
//!   balance and its postings before the year start are not its own any more;
//! * the Profit & Loss A/c opens at what they come to, with the stock those years began and ended
//!   with, on top of its own opening balance and postings:
//!   `profit = income - expense + stock at the end of last year - stock when the books began`;
//! * the stock at the end of last year is this year's opening stock;
//! * every other ledger carries its balance on.
//!
//! No page states how the accounts are closed, so this is derived: closing each year means debiting
//! income, crediting expense and taking the difference to the profit and loss account, which then
//! stands among the liabilities. It is the Balance Sheet's own profit formula split at the year
//! start, so the Profit & Loss A/c, the income and expense ledgers and the opening stock of a trial
//! balance add up to the Balance Sheet's Profit and Loss A/c less the closing stock.
//!
//! What follows for the awkward cases:
//!
//! * **A year closed by hand** (a journal that empties the income and expense ledgers into the
//!   Profit & Loss A/c or the capital account, dated in the old year) leaves nothing to carry: the
//!   ledgers sum to nil, and the profit is where the journal put it, once.
//! * **A period that starts mid-year** opens an income or expense ledger at what was posted since
//!   the year start. NOT VERIFIED: no page read shows such a screen.
//! * **A period over two years** starts where its first year does, so both years' income is in the
//!   ledgers, as it is in the Profit & Loss A/c report of the same period. NOT VERIFIED.
//! * **Books that begin mid-year**, and an opening balance on an income or expense ledger: the
//!   first year ends at the year's end like any other; until then the opening balance counts.
//!
//! The rows' wording and place ("Opening stock" on a line of its own) are ours: NOT VERIFIED.

use std::collections::BTreeSet;

use ledgerly_core::{Date, GroupId, LedgerId, Outcome, Paise, PeriodError, SignedAmount};
use ledgerly_model::{Books, Ledger, Nature, Scenario};
use ledgerly_stock::StockValuation;

use crate::balance_sheet::{stock_in_hand_opening, under_stock_in_hand};
use crate::figures::{Fig, joined};
use crate::profit_loss::stock_total;
use crate::{ReportError, ReportParams, hand_stock, scenario};
use time::Month;

/// Gives the valuation of every stock item at the end of a day.
pub type StockOn<'a> = &'a mut dyn FnMut(Date) -> Outcome<Vec<StockValuation>>;

/// Unwraps an [`Outcome`] inside a function returning `Result<Outcome<_>, _>`, passing
/// `Unsupported` straight out.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

/// A year after the first.
struct Later {
    /// Its first day.
    start: Date,
    /// The last day of the year before.
    day_before: Date,
    /// The income and expense ledgers, which open it at nil.
    revenue: BTreeSet<LedgerId>,
}

/// Where the balances of one report start (see the module documentation).
pub(crate) struct YearStart<'a> {
    books: &'a Books,
    /// `None` in the first year, where every balance runs from the books' beginning.
    later: Option<Later>,
}

/// What a later year brings forward into the Profit & Loss A/c, and the stock it opens with.
pub(crate) struct Carried {
    /// The earlier years' profit, debit positive (a profit is negative).
    pub(crate) profit: Fig,
    /// The stock items' value at the year start, a debit.
    pub(crate) stock: Fig,
    /// The stock items' value when the books began, a debit. It has no ledger, so it takes part in
    /// the difference in opening balances.
    pub(crate) first_stock: Paise,
}

/// The first day of the accounting year holding `on`, for a company whose year starts on the day
/// and month of `fy_start`.
fn year_start(fy_start: Date, on: Date) -> Result<Date, PeriodError> {
    // Only 29 February is missing from some years; such a year starts on 1 March.
    let in_year = |year: i32| {
        Date::from_calendar_date(year, fy_start.month(), fy_start.day())
            .or_else(|_| Date::from_calendar_date(year, Month::March, 1))
    };
    let this = in_year(on.year()).map_err(|_| PeriodError::OutOfRange)?;
    if this <= on {
        return Ok(this);
    }
    let last = on.year().checked_sub(1).ok_or(PeriodError::OutOfRange)?;
    in_year(last).map_err(|_| PeriodError::OutOfRange)
}

/// Whether `group` sits under a primary group of nature Income or Expense.
fn is_revenue(books: &Books, group: Option<GroupId>) -> bool {
    let mut current = group;
    // The hop bound stops a cyclic chart, which the reports refuse themselves.
    for _ in 0..=books.masters.groups.len() {
        let Some(g) = current.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if g.parent.is_none() {
            return match g.nature {
                Some(Nature::Income | Nature::Expense) => true,
                Some(Nature::Asset | Nature::Liability) | None => false,
            };
        }
        current = g.parent;
    }
    false
}

/// Debit-positive opening balance, rejecting a negative stored amount.
fn stored(opening: SignedAmount) -> Result<Paise, ReportError> {
    if opening.amount.is_negative() {
        return Err(ReportError::Invalid {
            field: "opening".to_owned(),
            reason: "a stored amount is negative".to_owned(),
        });
    }
    Ok(opening.to_signed()?)
}

/// The stock values of a caller that has none to give: asked only for books with stock items.
pub(crate) fn no_values(on: Date) -> Outcome<Vec<StockValuation>> {
    Outcome::unsupported(
        "stock at the start of the year",
        format!("the value of the stock items on {on} was not worked out for this report"),
    )
}

impl<'a> YearStart<'a> {
    /// The year start of a report with `params`: of the year its period starts in, or of the year
    /// of its as-of date when that is earlier.
    ///
    /// # Errors
    /// [`ReportError::Period`] at the edges of the calendar.
    pub(crate) fn of(books: &'a Books, params: &ReportParams) -> Result<Self, ReportError> {
        let on = params.period.from().min(params.as_of);
        let start = year_start(books.company.fy_start, on)?;
        if start <= books.company.books_begin {
            return Ok(YearStart { books, later: None });
        }
        let day_before = start.previous_day().ok_or(PeriodError::OutOfRange)?;
        let revenue = books
            .masters
            .ledgers
            .values()
            .filter(|l| is_revenue(books, l.group))
            .map(|l| l.id)
            .collect();
        Ok(YearStart {
            books,
            later: Some(Later {
                start,
                day_before,
                revenue,
            }),
        })
    }

    /// Whether the report is of a year after the first.
    pub(crate) fn is_later(&self) -> bool {
        self.later.is_some()
    }

    /// Whether a posting on `ledger` dated `date` went to the Profit & Loss A/c with its year.
    pub(crate) fn closed(&self, ledger: LedgerId, date: Date) -> bool {
        self.later
            .as_ref()
            .is_some_and(|y| date < y.start && y.revenue.contains(&ledger))
    }

    /// The day the balance of `ledger` was last taken to the Profit & Loss A/c, if it ever was.
    pub(crate) fn closed_on(&self, ledger: LedgerId) -> Option<Date> {
        self.later
            .as_ref()
            .filter(|y| y.revenue.contains(&ledger))
            .map(|y| y.day_before)
    }

    /// The balance `ledger` starts from, debit positive, to which every posting that is not
    /// [`YearStart::closed`] is added. `Unsupported` for a Stock-in-Hand ledger whose value at the
    /// year start was not entered.
    ///
    /// # Errors
    /// [`ReportError::Invalid`] for a negative stored amount; [`ReportError::Money`] on overflow.
    pub(crate) fn opening(&self, ledger: &Ledger) -> Result<Outcome<Paise>, ReportError> {
        let opening = stored(ledger.opening)?;
        let Some(year) = &self.later else {
            return Ok(Outcome::Value(opening));
        };
        if year.revenue.contains(&ledger.id) {
            return Ok(Outcome::Value(Paise::ZERO));
        }
        if under_stock_in_hand(self.books, ledger.group) {
            return hand_stock::ledger_opening(self.books, ledger, year.start, year.day_before);
        }
        Ok(Outcome::Value(opening))
    }

    /// What the year brings forward, from `closed` (the net, debit positive, of the postings that
    /// are [`YearStart::closed`]); `None` in the first year. `stock` is asked only when the books
    /// have stock items. `Unsupported` when a stock value is not known, for the reasons the
    /// Balance Sheet and the Profit & Loss A/c give.
    ///
    /// # Errors
    /// [`ReportError::Invalid`] for a wrongly dated valuation; [`ReportError::Money`] on overflow.
    pub(crate) fn carried(
        &self,
        closed: Paise,
        under: &Scenario,
        stock: StockOn<'_>,
    ) -> Result<Option<Outcome<Carried>>, ReportError> {
        match &self.later {
            Some(year) => self.bring_forward(year, closed, under, stock).map(Some),
            None => Ok(None),
        }
    }

    fn bring_forward(
        &self,
        year: &Later,
        closed: Paise,
        under: &Scenario,
        stock: StockOn<'_>,
    ) -> Result<Outcome<Carried>, ReportError> {
        let books = self.books;
        supported!(scenario::unvalued_stock(
            books,
            under,
            year.day_before,
            "profit brought forward"
        )?);
        let begin = books.company.books_begin;
        let (mut now, mut first) = (Fig::of(Paise::ZERO), Fig::of(Paise::ZERO));
        if !books.masters.stock_items.is_empty() {
            if books.stock_moves.iter().any(|m| m.date < begin) {
                return Ok(Outcome::unsupported(
                    "profit brought forward: stock moved before the books begin",
                    format!("a stock movement is dated before the books begin on {begin}"),
                ));
            }
            now = supported!(items_value(books, year.day_before, stock)?);
            if has_item_opening(books) {
                let day = begin.previous_day().ok_or(PeriodError::OutOfRange)?;
                first = supported!(items_value(books, day, stock)?);
            }
        }
        let held_now = supported!(hand_stock::opening_of(books, year.start, year.day_before)?);
        let held_first = supported!(stock_in_hand_opening(books)?);
        let mut profit = closed;
        for ledger in books.masters.ledgers.values() {
            if year.revenue.contains(&ledger.id) {
                profit = profit.checked_add(stored(ledger.opening)?)?;
            }
        }
        let profit = profit
            .checked_sub(now.value)?
            .checked_sub(held_now)?
            .checked_add(first.value)?
            .checked_add(held_first)?;
        Ok(Outcome::Value(Carried {
            profit: Fig {
                value: profit,
                provisional: joined(now.provisional.as_deref(), first.provisional.as_deref()),
            },
            stock: now,
            first_stock: first.value,
        }))
    }
}

/// Whether a stock item has a value when the books begin.
pub(crate) fn has_item_opening(books: &Books) -> bool {
    books.masters.stock_items.values().any(|item| {
        item.opening
            .iter()
            .any(|o| !o.qty.0.is_zero() && !o.rate.0.is_zero())
    })
}

/// The value of the stock items at the end of `on`.
fn items_value(books: &Books, on: Date, stock: StockOn<'_>) -> Result<Outcome<Fig>, ReportError> {
    let total = supported!(stock_total(books, &stock(on), on, "opening stock")?);
    Ok(Outcome::Value(Fig {
        value: total.value,
        provisional: total.provisional,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use time::macros::date;

    use super::year_start;

    #[test]
    fn the_year_starts_on_the_companys_own_day() {
        // derived: with a year from 1 April, 31 March 2028 is in the year begun 1 April 2027 and
        // 1 April 2028 starts the next; with one from 1 January the year is the calendar year.
        let april = date!(2026 - 04 - 01);
        for (on, start) in [
            (date!(2027 - 03 - 31), date!(2026 - 04 - 01)),
            (date!(2027 - 04 - 01), date!(2027 - 04 - 01)),
            (date!(2028 - 03 - 31), date!(2027 - 04 - 01)),
            (date!(2028 - 04 - 01), date!(2028 - 04 - 01)),
        ] {
            assert_eq!(year_start(april, on).unwrap(), start);
        }
        assert_eq!(
            year_start(date!(2026 - 01 - 01), date!(2027 - 03 - 31)).unwrap(),
            date!(2027 - 01 - 01)
        );
        // derived: 2025 has no 29 February, so that year starts on the day after the 28th.
        assert_eq!(
            year_start(date!(2024 - 02 - 29), date!(2025 - 06 - 01)).unwrap(),
            date!(2025 - 03 - 01)
        );
    }
}
