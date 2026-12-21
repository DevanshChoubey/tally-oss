//! The stock figure of a company that keeps its closing stock by hand (round s100): the one place
//! the Profit & Loss A/c, the Balance Sheet and, through them, Ratio Analysis, Funds Flow and Auto
//! Column take the value of the stock entered on Stock-in-Hand ledgers.
//!
//! Source: "Stock Items - FAQ" (<https://help.tallysolutions.com/stock-items-faq/>) and "Stock
//! Valuation - FAQ" (<https://help.tallysolutions.com/stock-valuation-faq/>), both read 2026-12-20.
//! With Integrate Accounts with Inventory off, the ledger's opening balance is the stock "as on the
//! Books beginning date", and its closing stock is entered with "the closing date and amount",
//! "different dates and their closing stock values"; the reports show the amounts "exactly as
//! entered". The pages do not say what a report shows for a date between two entries, before the
//! first or after the last, nor what the opening stock of a later period is. So:
//!
//! * the closing stock on a date is the value entered for that date, and a date with no value is
//!   `Unsupported`, naming the ledger and the date to enter;
//! * the opening stock of a period starting on or before the day the books begin is the ledger's
//!   opening balance; of a later period it is the value entered for the day before it starts, and with
//!   none the period is `Unsupported`, as it was before values could be entered;
//! * a ledger with no closing value adds nothing to a closing stock, as before this round;
//! * a company that values its stock items has no use for hand-entered values (the items' value
//!   would be counted a second time), so values found beside valued items are `Unsupported`.

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_model::{Books, Ledger};

use crate::ReportError;
use crate::balance_sheet::{stock_in_hand_opening, under_stock_in_hand};

/// Ledgers under Stock-in-Hand, in ledger order.
fn stock_ledgers(books: &Books) -> impl Iterator<Item = &Ledger> {
    books
        .masters
        .ledgers
        .values()
        .filter(|l| under_stock_in_hand(books, l.group))
}

/// Whether any ledger holds a closing value.
fn any_values(books: &Books) -> bool {
    books
        .masters
        .ledgers
        .values()
        .any(|l| !l.closing_values.is_empty())
}

/// The refusal that applies to every date when the company values its stock items.
fn items_valued<T>(books: &Books) -> Option<Outcome<T>> {
    let holder = books
        .masters
        .ledgers
        .values()
        .find(|l| !l.closing_values.is_empty())?;
    if books.company.features.inventory || !books.masters.stock_items.is_empty() {
        return Some(Outcome::unsupported(
            "stock-in-hand closing values beside stock items",
            format!(
                "ledger '{}' holds closing stock values, but the company values its stock items, so the stock would be counted twice; remove the values from the ledger",
                holder.name
            ),
        ));
    }
    None
}

/// The refusal for a ledger with no value on `date`.
fn no_value<T>(ledger: &Ledger, date: Date, what: &str) -> Outcome<T> {
    Outcome::unsupported(
        format!("stock-in-hand ledger without a closing value ({what})"),
        format!(
            "ledger '{}' has no closing stock value for {date}; enter one for that date on the ledger",
            ledger.name
        ),
    )
}

/// The value entered on `ledger` for `date`, if any.
fn entered(ledger: &Ledger, date: Date) -> Option<Paise> {
    ledger
        .closing_values
        .iter()
        .find(|v| v.date == date)
        .map(|v| v.amount)
}

/// The closing stock held on Stock-in-Hand ledgers at the end of `on`: the sum of the values
/// entered for that date. Nil while no ledger holds a value (the stock is then the items' value
/// alone, as before round s100).
///
/// # Errors
/// [`ReportError::Money`] on overflow.
pub(crate) fn closing_at(books: &Books, on: Date) -> Result<Outcome<Paise>, ReportError> {
    if !any_values(books) {
        return Ok(Outcome::Value(Paise::ZERO));
    }
    if let Some(refused) = items_valued(books) {
        return Ok(refused);
    }
    if let Outcome::Unsupported(u) = stock_in_hand_opening(books)? {
        return Ok(Outcome::Unsupported(u));
    }
    let mut total = Paise::ZERO;
    for ledger in stock_ledgers(books) {
        if ledger.closing_values.is_empty() {
            continue;
        }
        let Some(amount) = entered(ledger, on) else {
            return Ok(no_value(ledger, on, "closing stock"));
        };
        total = total.checked_add(amount)?;
    }
    Ok(Outcome::Value(total))
}

/// The refusal for a period after the books begin whose opening stock the ledger does not say.
fn not_stated<T>(books: &Books, from: Date) -> Outcome<T> {
    Outcome::unsupported(
        "profit and loss: opening stock after the books begin",
        format!(
            "a Stock-in-Hand ledger holds the stock on hand at {}; the opening stock of a period starting {from} is not stated by it",
            books.company.books_begin
        ),
    )
}

/// The opening stock held on Stock-in-Hand ledgers for a period starting on `from`, whose day
/// before is `day_before`: the ledgers' opening balances for a period starting when the books
/// begin or earlier, in a year they begin in (it holds nothing before them); otherwise the values
/// entered for `day_before`.
///
/// # Errors
/// [`ReportError::Money`] on overflow.
pub(crate) fn opening_of(
    books: &Books,
    from: Date,
    day_before: Date,
) -> Result<Outcome<Paise>, ReportError> {
    if let Some(refused) = items_valued(books) {
        return Ok(refused);
    }
    let held = match stock_in_hand_opening(books)? {
        Outcome::Value(held) => held,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if from <= books.company.books_begin {
        return Ok(Outcome::Value(held));
    }
    let mut total = Paise::ZERO;
    for ledger in stock_ledgers(books) {
        if ledger.closing_values.is_empty() {
            if !ledger.opening.to_signed()?.is_zero() {
                return Ok(not_stated(books, from));
            }
            continue;
        }
        let Some(amount) = entered(ledger, day_before) else {
            return Ok(no_value(ledger, day_before, "opening stock"));
        };
        total = total.checked_add(amount)?;
    }
    Ok(Outcome::Value(total))
}

/// The balance the Stock-in-Hand `ledger` opens a year starting on `from` with, a year after the
/// first (round s110): the value entered for `day_before`, the last day of the year before. A
/// ledger with neither a value nor an opening balance opens at nil; one that is posted to keeps
/// the balance the books give it.
///
/// # Errors
/// [`ReportError::Money`] on overflow.
pub(crate) fn ledger_opening(
    books: &Books,
    ledger: &Ledger,
    from: Date,
    day_before: Date,
) -> Result<Outcome<Paise>, ReportError> {
    let opening = ledger.opening.to_signed()?;
    let posted = books.postings.iter().any(|p| p.ledger == ledger.id);
    if posted || (ledger.closing_values.is_empty() && opening.is_zero()) {
        return Ok(Outcome::Value(opening));
    }
    if ledger.closing_values.is_empty() {
        return Ok(Outcome::unsupported(
            "stock-in-hand ledger in a later year",
            format!(
                "ledger '{}' holds the stock on hand at {}; the stock on hand at {from} is not stated by it, so enter its closing stock value for {day_before}",
                ledger.name, books.company.books_begin
            ),
        ));
    }
    if let Some(refused) = items_valued(books) {
        return Ok(refused);
    }
    Ok(match entered(ledger, day_before) {
        Some(amount) => Outcome::Value(amount),
        None => no_value(ledger, day_before, "opening stock"),
    })
}

/// The refusal of the Stock Valuation Methods columns for a company with nothing to value by a
/// method: one whose closing stock is entered by hand on a ledger, or one with no stock items.
/// Every column would repeat the same figure, so none is shown.
pub(crate) fn without_items_to_value<T>(books: &Books) -> Option<Outcome<T>> {
    if any_values(books) {
        return Some(Outcome::unsupported(
            "stock valuation method columns: closing stock entered by hand",
            "the closing stock of this company is entered by hand, so there are no items to value by a method; value the stock items, or run the report without these columns",
        ));
    }
    if books.masters.stock_items.is_empty() {
        return Some(Outcome::unsupported(
            "stock valuation method columns: no stock items",
            "the company has no stock items to value by a method; run the report without these columns",
        ));
    }
    None
}
