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
//!
//! The Stock Summary (round s106) has the same choice. Sources, read 2026-12-21: the Stock
//! Valuation FAQ (<https://help.tallysolutions.com/stock-valuation-faq/>) and the product's Stock
//! Summary page (<https://help.tallysolutions.com/stock-summary/>) say to press Alt+N, select
//! "Stock Valuation Methods" in the Auto Repeat Columns screen, and that the report then "displays
//! the value of stock as per different costing methods, along with the default method"; the
//! valuation methods page (<https://help.tallysolutions.com/stock-valuation-methods-tally/>) says
//! only that Auto Column applies to the report. None of them lists the columns, says whether a
//! quantity or a rate is repeated, or says which rows carry them. So, ours:
//! - the report stays as it is, each item at its own method (the default), and one column of the
//!   closing value follows for each method of [`METHODS`], headed by the method's name: the pages
//!   speak of the value of stock alone, so no quantity or rate is repeated;
//! - every row has them, items, the godown rows below an item (each carries what the same row of
//!   the summary under that method shows) and the total: the figures are the ones the report
//!   shows when the item is valued by that method, from the same code ([`crate::stock_summary::stock_summary_by_item`] run once
//!   for each method over books whose items all carry it), so the total of a column is the
//!   closing stock the Profit & Loss A/c and the Balance Sheet show under that method;
//! - an item that a method cannot value has no figure in that method's column, and the column's
//!   total is `Unsupported` naming the item; no total leaves the item out;
//! - the report has no stock groups, so there is no group row to carry the columns.

use ledgerly_core::{Date, Outcome, Period, Unsupported};
use ledgerly_model::{Books, ValuationMethod};
use ledgerly_stock::StockValuation;

use crate::columns::{SheetRun, StockPair, merge_balance_sheets, merge_columns};
use crate::hand_stock::without_items_to_value;
use crate::profit_loss::profit_loss;
use crate::stock_summary::{CLOSING_VALUE, RefusedValuation, UNSHOWN, stock_summary_by_item};
use crate::{Cell, ColumnHeader, ColumnSpec, Report, ReportError, ReportParams, ReportRow};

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

/// The books with every stock item carrying `method`, for a column of the Stock Valuation Methods
/// choice (round s101). The valuation code then runs unchanged, so stock journals, tracking
/// numbers and returns follow the method too. The vouchers and stock movements are shared, not
/// copied.
#[must_use]
pub fn books_valued_by(books: &Books, method: ValuationMethod) -> Books {
    let mut masters = books.masters.clone();
    for item in masters.stock_items.values_mut() {
        item.valuation = method;
    }
    Books {
        masters,
        ..books.clone()
    }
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
    let valued: Vec<(Option<ValuationMethod>, Books)> = choices()
        .into_iter()
        .map(|choice| {
            let own = choice.map_or_else(|| books.clone(), |m| books_valued_by(books, m));
            (choice, own)
        })
        .collect();
    let runs: Vec<SheetRun<'_>> = valued
        .iter()
        .map(|(choice, own)| SheetRun {
            books: own,
            params: one.clone(),
            closing: stock(*choice, params.as_of),
        })
        .collect();
    merge_balance_sheets(books, params, &headers(params.period), &runs)
}

/// Whether the Stock Valuation Methods columns can be had on the Stock Summary of `books`: a
/// company with stock items to value. Unlike the Profit & Loss A/c and the Balance Sheet, the
/// summary has no closing stock entered by hand to refuse.
#[must_use]
pub fn stock_summary_offered(books: &Books) -> bool {
    !books.masters.stock_items.is_empty()
}

/// The Stock Summary with a column of closing values for each valuation method (module docs).
/// `stock` gives the opening and closing valuations of the report's period for a choice (`None`:
/// each item at its own method; `Some`: every item at that method), and the items with none.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.columns` is not [`ColumnSpec::ValuationMethods`], and the
/// errors of the stock summary.
pub fn stock_summary_by_method<F>(
    books: &Books,
    params: &ReportParams,
    mut stock: F,
) -> Result<Outcome<Report>, ReportError>
where
    F: FnMut(
        Option<ValuationMethod>,
        Period,
    ) -> (Outcome<Vec<StockValuation>>, Vec<RefusedValuation>),
{
    let one = single(params)?;
    if !stock_summary_offered(books) {
        return Ok(Outcome::unsupported(
            "stock valuation method columns",
            "the company has no stock items to value",
        ));
    }
    if params.exceptions_only {
        // An item can be an exception under one method and not under another, so a column's total
        // could be of other items than the rows shown.
        return Ok(Outcome::unsupported(
            "stock valuation method columns",
            "the methods cannot be compared while only exceptions are shown; show all items",
        ));
    }
    let (valued, refused) = stock(None, params.period);
    let mut report = match stock_summary_by_item(books, &one, &valued, &refused)? {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    for method in METHODS {
        let (valued, refused) = stock(Some(method), params.period);
        let part = stock_summary_by_item(books, &one, &valued, &refused)?;
        add_method_column(&mut report, method, &part);
    }
    report.params.clone_from(params);
    Ok(Outcome::Value(report))
}

/// Appends the column of `method` to `report`: for each row and for the total, the closing value
/// the summary under that method gives (`part`), or a refusal naming the item.
fn add_method_column(report: &mut Report, method: ValuationMethod, part: &Outcome<Report>) {
    let label = method_label(method);
    let at = match part {
        Outcome::Value(under) => under.columns.iter().position(|c| c.label == CLOSING_VALUE),
        Outcome::Unsupported(_) => None,
    };
    for (place, row) in report.rows.iter_mut().enumerate() {
        let cell = method_cell(part, at, label, (place, row));
        row.cells.push(cell);
    }
    let total = match part {
        Outcome::Value(under) => at.and_then(|i| under.totals.get(i)),
        Outcome::Unsupported(_) => None,
    };
    let total = total.map_or_else(|| no_cell(part, label, "total"), |cell| tagged(cell, label));
    report.totals.push(total);
    report.columns.push(ColumnHeader {
        label: label.to_owned(),
        period: None,
    });
    if let Outcome::Value(under) = part {
        for note in &under.notes {
            if !report.notes.contains(note) {
                report.notes.push(format!("{label}: {note}"));
            }
        }
    }
}

/// The cell of `method`'s column for `row`: the one the summary under that method gives for the
/// same row, or a refusal when it has none. The row is looked for at its own `place` first.
fn method_cell(
    part: &Outcome<Report>,
    at: Option<usize>,
    label: &str,
    (place, row): (usize, &ReportRow),
) -> Cell {
    let same = |r: &&ReportRow| r.key == row.key && r.depth == row.depth && r.label == row.label;
    let found = match part {
        Outcome::Value(under) => at.and_then(|i| {
            under
                .rows
                .get(place)
                .filter(same)
                .or_else(|| under.rows.iter().find(same))
                .and_then(|r| r.cells.get(i))
        }),
        Outcome::Unsupported(_) => None,
    };
    found.map_or_else(
        || no_cell(part, label, &row.label),
        |cell| tagged(cell, label),
    )
}

/// `cell`, with the method named in the reason when it is a refusal.
fn tagged(cell: &Cell, label: &str) -> Cell {
    match cell {
        Cell::Unsupported(u) => Cell::Unsupported(Unsupported {
            what: u.what.clone(),
            reason: format!("{label}: {}", u.reason),
        }),
        Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. } => cell.clone(),
    }
}

/// The refusal in a method's column for `name` (an item, or the total) when the summary under the
/// method does not give a figure for it.
fn no_cell(part: &Outcome<Report>, label: &str, name: &str) -> Cell {
    let reason = match part {
        Outcome::Unsupported(u) => format!("{label}: {} ({})", u.reason, u.what),
        Outcome::Value(_) => {
            format!("{label}: the summary under this method has no figure for {name}")
        }
    };
    Cell::Unsupported(Unsupported {
        what: format!("{UNSHOWN}closing value of {name}"),
        reason,
    })
}
