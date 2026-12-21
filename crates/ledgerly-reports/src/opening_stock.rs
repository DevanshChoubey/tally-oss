//! The opening stock of the stock items, as the Trial Balance, the Balance Sheet and the Funds
//! Flow take it (round
//! s110).
//!
//! The opening quantity and rate of a stock item is stock on hand when the books begin, entered on
//! the item and on no ledger. The Profit & Loss A/c takes it as the opening stock of a period that
//! starts with the books: the item's valuation on the day before they begin. The Balance Sheet
//! must deduct the same figure from the profit, or the whole closing stock would show as profit;
//! so the figure is worked out by the same code and is the same to the paisa.
//!
//! It is an opening balance on the asset side like any other. The Accounting FAQ
//! (<https://help.tallysolutions.com/accounting-faq/>, read 2026-12-21): "While providing the opening
//! balance in ledgers, an equivalent contrary balance will appear as Difference in opening
//! balances ... in the reports such as Balance Sheet". No page works that out for a stock item; the
//! accounting identity does. With opening ledgers that sum to `L` (debit positive), opening stock
//! `S`, closing stock `C` and income and expense `E` (debit positive) the two sides agree only when
//! the difference is `L + S`: a company that brought in its capital of 1,000.00 and stock of
//! 1,000.00 has no difference, and one that entered the stock alone has one of 1,000.00 on the
//! liabilities side.
//!
//! The value is by the item's own method: at the entered rate for average cost, FIFO and last
//! purchase cost, at the standard cost in force when the books begin for standard cost. An item with an opening quantity its
//! method cannot value makes the report `Unsupported`, naming it.

use ledgerly_core::{Outcome, Paise, PeriodError};
use ledgerly_model::{Books, StockItem};
use ledgerly_stock::other_methods::opening_valuation;

use crate::ReportError;

/// The items with an opening quantity.
fn holding(books: &Books) -> impl Iterator<Item = &StockItem> {
    books
        .masters
        .stock_items
        .values()
        .filter(|item| item.opening.iter().any(|o| !o.qty.0.is_zero()))
}

/// The first item with an opening quantity at a rate, if any.
pub(crate) fn first_valued(books: &Books) -> Option<&StockItem> {
    holding(books).find(|item| {
        item.opening
            .iter()
            .any(|o| !o.qty.0.is_zero() && !o.rate.0.is_zero())
    })
}

/// The value of the items' opening stock (module docs), nil when no item has any.
///
/// # Errors
/// [`ReportError::Period`] when the books begin on the first day of the calendar;
/// [`ReportError::Money`] on overflow.
pub(crate) fn items(books: &Books) -> Result<Outcome<Paise>, ReportError> {
    let before = books
        .company
        .books_begin
        .previous_day()
        .ok_or(PeriodError::OutOfRange)?;
    let mut total = Paise::ZERO;
    for item in holding(books) {
        match opening_valuation(item, before, books.company.books_begin) {
            Ok(valued) => total = total.checked_add(valued.value)?,
            Err(why) => {
                return Ok(Outcome::unsupported(
                    format!("opening stock of '{}'", item.name),
                    why.to_string(),
                ));
            }
        }
    }
    Ok(Outcome::Value(total))
}
