//! Auto Column, Stock Valuation Methods (round s101): the Profit & Loss A/c or the Balance Sheet
//! with one column for each stock valuation method, beside the column as it stands.
//!
//! Sources, read 2026-12-20:
//! - the Balance Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>): "Select
//!   Stock Valuation Methods in the Auto Column field", then "Press the right arrow key to view
//!   all the valuation methods"; the methods it names are FIFO, LIFO, Average Cost and Average
//!   Price;
//! - the Profit & Loss page (<https://help.tallysolutions.com/profit-and-loss-statement-tally/>):
//!   "if you want to view the Profit & Loss A/c for two or more valuation methods ... you can
//!   easily view them in separate columns";
//! - the Stock Valuation FAQ (<https://help.tallysolutions.com/stock-valuation-faq/>): the Stock
//!   Summary's Auto Column shows "values under each costing method alongside the default", so the
//!   column as it stands stays;
//! - the valuation methods page (<https://help.tallysolutions.com/stock-valuation-methods-tally/>):
//!   an item may have "a different costing method" of its own; it says nothing on opening stock
//!   or on the order of the methods.
//!
//! Ours, because the pages are silent or name methods this program does not have:
//! - the first column is the report exactly as it is without Auto Column (each item at its own
//!   method), headed [`CURRENT_LABEL`]; then one column per method of [`METHODS`], in that order;
//! - the methods are the ones the program values stock by: FIFO, Average Cost and Last Purchase
//!   Cost. LIFO is not offered (the design leaves it out), the page's Average Price is not a
//!   method of this program, and Standard Cost needs a cost entered on every item, so none of
//!   them has a column. A column never stands for a method the figures do not use;
//! - in a method's column every item is valued by that method, whatever its own method is, and
//!   the opening stock of a period is the stock of the day before it valued by the same method (the
//!   pages do not say how an opening stock is valued, and a period's opening stock is the closing
//!   stock of the day before). The valuation is the program's own (`ledgerly_stock`), run over
//!   books whose items all carry the method, so stock journals, tracking numbers and returns follow
//!   that method too;
//! - the profit of a Balance Sheet column comes from the same stock as its stock row, so each
//!   column balances;
//! - a column whose method cannot value an item refuses the whole report, naming the column and
//!   the item; no column shows a blank or a zero in its place;
//! - a company that enters its closing stock by hand, or has no stock items, is refused;
//! - the choice stands alone: it is one choice of Auto Column and the pages give no way to
//!   combine it with the months or quarters.

use ledgerly_core::{Date, Outcome, Period};
use ledgerly_model::{Books, ValuationMethod};
use ledgerly_stock::StockValuation;

use crate::columns::{SheetRun, StockPair, merge_balance_sheets, merge_columns};
use crate::hand_stock::without_items_to_value;
use crate::profit_loss::profit_loss;
use crate::{ColumnHeader, ColumnSpec, Report, ReportError, ReportParams};

/// The methods with a column, in the order the columns follow the current one.
pub const METHODS: [ValuationMethod; 3] = [
    ValuationMethod::Fifo,
    ValuationMethod::AverageCost,
    ValuationMethod::LastPurchaseCost,
];

/// The heading of the first column, the report as it stands.
pub const CURRENT_LABEL: &str = "Each item's method";

/// The heading of the column of `method`.
#[must_use]
pub fn method_label(method: ValuationMethod) -> &'static str {
    match method {
        ValuationMethod::AverageCost => "Average Cost",
        ValuationMethod::Fifo => "FIFO",
        ValuationMethod::LastPurchaseCost => "Last Purchase Cost",
        ValuationMethod::StandardCost => "Standard Cost",
    }
}

/// The columns, as the choices to value stock by: `None` for the report as it stands, then each
/// method of [`METHODS`].
#[must_use]
pub fn choices() -> Vec<Option<ValuationMethod>> {
    std::iter::once(None)
        .chain(METHODS.into_iter().map(Some))
        .collect()
}

/// The headings of the columns, each over `period`.
#[must_use]
pub fn headers(period: Period) -> Vec<ColumnHeader> {
    choices()
        .into_iter()
        .map(|choice| ColumnHeader {
            label: choice.map_or(CURRENT_LABEL, method_label).to_owned(),
            period: Some(period),
        })
        .collect()
}

/// Whether the Stock Valuation Methods columns can be had for `books`: false for a company that
/// enters its closing stock by hand or has no stock items, which [`profit_loss_by_method`] and
/// [`balance_sheet_by_method`] refuse.
#[must_use]
pub fn offered(books: &Books) -> bool {
    without_items_to_value::<Report>(books).is_none()
}

/// The refusal of a report that has no columns of valuation methods but was asked for them.
pub(crate) fn not_here<T>() -> Outcome<T> {
    Outcome::unsupported(
        "stock valuation method columns",
        "only the profit and loss and the balance sheet have columns by stock valuation method",
    )
}

/// The parameters of one column: the report's own, with a single column.
fn single(params: &ReportParams) -> Result<ReportParams, ReportError> {
    if params.columns != ColumnSpec::ValuationMethods {
        return Err(ReportError::Invalid {
            field: "columns".to_owned(),
            reason: "the columns of valuation methods need `ColumnSpec::ValuationMethods`"
                .to_owned(),
        });
    }
    Ok(ReportParams {
        columns: ColumnSpec::Single,
        ..params.clone()
    })
}

/// The profit and loss with a column for each valuation method. `stock` gives the opening and
/// closing valuations of the report's period for a choice (`None`: each item at its own method;
/// `Some`: every item at that method).
///
/// # Errors
/// [`ReportError::Invalid`] when `params.columns` is not [`ColumnSpec::ValuationMethods`], and the
/// errors of the profit and loss.
pub fn profit_loss_by_method<F>(
    books: &Books,
    params: &ReportParams,
    mut stock: F,
) -> Result<Outcome<Report>, ReportError>
where
    F: FnMut(Option<ValuationMethod>, Period) -> StockPair,
{
    let one = single(params)?;
    if let Some(refused) = without_items_to_value(books) {
        return Ok(refused);
    }
    let mut parts = Vec::new();
    for choice in choices() {
        let (opening, closing) = stock(choice, params.period);
        parts.push(profit_loss(books, &one, &opening, &closing)?);
    }
    merge_columns(params, headers(params.period), parts)
}

/// The balance sheet with a column for each valuation method. `stock` gives the closing valuation
/// at the report's date for a choice, as [`profit_loss_by_method`] does.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.columns` is not [`ColumnSpec::ValuationMethods`], and the
/// errors of the balance sheet.
pub fn balance_sheet_by_method<F>(
    books: &Books,
    params: &ReportParams,
    mut stock: F,
) -> Result<Outcome<Report>, ReportError>
where
    F: FnMut(Option<ValuationMethod>, Date) -> Outcome<Vec<StockValuation>>,
{
    let one = single(params)?;
    if let Some(refused) = without_items_to_value(books) {
        return Ok(refused);
    }
    let runs: Vec<SheetRun> = choices()
        .into_iter()
        .map(|choice| (one.clone(), stock(choice, params.as_of)))
        .collect();
    merge_balance_sheets(books, params, &headers(params.period), &runs)
}
