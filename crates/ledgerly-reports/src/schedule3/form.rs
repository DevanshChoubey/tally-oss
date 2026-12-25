//! The lines of the two statements in the order and words of Schedule III, Division I, Parts I and
//! II (source in [`crate::schedule3`]), and the rows they are written as.

use super::column::{Column, Figure, named};
use super::heads::Head;
use crate::{Cell, Detail, ReportError, ReportParams, ReportRow, RowKind};

/// The cell of a line whose facts are not in the books.
const NOT_GIVEN: &str = "Not given";

/// A line of the Balance Sheet's form.
#[derive(Debug, Clone, Copy)]
pub(super) enum Line {
    Heading,
    Of(Head),
    Total { assets: bool },
}

/// Part I, line by line: words, indent, figure.
pub(super) const SHEET: &[(&str, u8, Line)] = &[
    ("I. EQUITY AND LIABILITIES", 0, Line::Heading),
    ("(1) Shareholders' funds", 1, Line::Heading),
    ("(a) Share capital", 2, Line::Of(Head::ShareCapital)),
    (
        "(b) Reserves and surplus",
        2,
        Line::Of(Head::ReservesAndSurplus),
    ),
    (
        "(c) Money received against share warrants",
        2,
        Line::Of(Head::ShareWarrants),
    ),
    (
        "(2) Share application money pending allotment",
        1,
        Line::Of(Head::ShareApplicationMoney),
    ),
    ("(3) Non-current liabilities", 1, Line::Heading),
    (
        "(a) Long-term borrowings",
        2,
        Line::Of(Head::LongTermBorrowings),
    ),
    (
        "(b) Deferred tax liabilities (Net)",
        2,
        Line::Of(Head::DeferredTaxLiabilities),
    ),
    (
        "(c) Other Long-term liabilities",
        2,
        Line::Of(Head::OtherLongTermLiabilities),
    ),
    (
        "(d) Long-term provisions",
        2,
        Line::Of(Head::LongTermProvisions),
    ),
    ("(4) Current liabilities", 1, Line::Heading),
    (
        "(a) Short-term borrowings",
        2,
        Line::Of(Head::ShortTermBorrowings),
    ),
    ("(b) Trade payables", 2, Line::Heading),
    (
        "(A) total outstanding dues of micro enterprises and small enterprises; and",
        3,
        Line::Of(Head::TradePayablesMse),
    ),
    (
        "(B) total outstanding dues of creditors other than micro enterprises and small enterprises.",
        3,
        Line::Of(Head::TradePayablesOthers),
    ),
    (
        "(c) Other current liabilities",
        2,
        Line::Of(Head::OtherCurrentLiabilities),
    ),
    (
        "(d) Short-term provisions",
        2,
        Line::Of(Head::ShortTermProvisions),
    ),
    ("TOTAL", 0, Line::Total { assets: false }),
    ("II. ASSETS", 0, Line::Heading),
    ("(1) Non-current assets", 1, Line::Heading),
    (
        "(a) Property, Plant and Equipment and Intangible assets",
        2,
        Line::Heading,
    ),
    (
        "(i) Property, Plant and Equipment",
        3,
        Line::Of(Head::PropertyPlantEquipment),
    ),
    (
        "(ii) Intangible assets",
        3,
        Line::Of(Head::IntangibleAssets),
    ),
    (
        "(iii) Capital work-in-progress",
        3,
        Line::Of(Head::CapitalWorkInProgress),
    ),
    (
        "(iv) Intangible assets under development",
        3,
        Line::Of(Head::IntangiblesUnderDevelopment),
    ),
    (
        "(b) Non-current investments",
        2,
        Line::Of(Head::NonCurrentInvestments),
    ),
    (
        "(c) Deferred tax assets (net)",
        2,
        Line::Of(Head::DeferredTaxAssets),
    ),
    (
        "(d) Long-term loans and advances",
        2,
        Line::Of(Head::LongTermLoansAndAdvances),
    ),
    (
        "(e) Other non-current assets",
        2,
        Line::Of(Head::OtherNonCurrentAssets),
    ),
    ("(2) Current assets", 1, Line::Heading),
    (
        "(a) Current investments",
        2,
        Line::Of(Head::CurrentInvestments),
    ),
    ("(b) Inventories", 2, Line::Of(Head::Inventories)),
    ("(c) Trade receivables", 2, Line::Of(Head::TradeReceivables)),
    (
        "(d) Cash and cash equivalents",
        2,
        Line::Of(Head::CashAndCashEquivalents),
    ),
    (
        "(e) Short-term loans and advances",
        2,
        Line::Of(Head::ShortTermLoansAndAdvances),
    ),
    (
        "(f) Other current assets",
        2,
        Line::Of(Head::OtherCurrentAssets),
    ),
    ("TOTAL", 0, Line::Total { assets: true }),
];

/// The expenses of line IV, in the Schedule's order.
pub(super) const EXPENSES: [Head; 7] = [
    Head::CostOfMaterialsConsumed,
    Head::PurchasesOfStockInTrade,
    Head::ChangesInInventories,
    Head::EmployeeBenefits,
    Head::FinanceCosts,
    Head::DepreciationAndAmortisation,
    Head::OtherExpenses,
];

/// Part II, line by line. Every figure is a credit but those the Schedule deducts, so the profit
/// after a line is the sum of the lines up to it.
pub(super) fn profit_rows(out: &mut Rows<'_>) -> Result<(), ReportError> {
    let income = |h| matches!(h, Head::RevenueFromOperations | Head::OtherIncome);
    let expense = |h| EXPENSES.contains(&h);
    let before_exceptional = move |h| income(h) || expense(h);
    let before_extraordinary = move |h| before_exceptional(h) || h == Head::ExceptionalItems;
    let before_tax = move |h| before_extraordinary(h) || h == Head::ExtraordinaryItems;
    let continuing = move |h| before_tax(h) || matches!(h, Head::CurrentTax | Head::DeferredTax);
    let discontinuing = |h| {
        matches!(
            h,
            Head::DiscontinuingOperations | Head::TaxOfDiscontinuingOperations
        )
    };
    out.head("I. Revenue from operations", 0, Head::RevenueFromOperations)?;
    out.head("II. Other income", 0, Head::OtherIncome)?;
    out.total("III. Total Income (I + II)", false, |c| c.sum(income))?;
    out.heading("IV. Expenses:", 0);
    for head in EXPENSES {
        out.head(head.label(), 1, head)?;
    }
    out.total("Total expenses", true, |c| c.sum(expense))?;
    out.total(
        "V. Profit before exceptional and extraordinary items and tax (III - IV)",
        false,
        |c| c.sum(before_exceptional),
    )?;
    out.head("VI. Exceptional items", 0, Head::ExceptionalItems)?;
    out.total(
        "VII. Profit before extraordinary items and tax (V - VI)",
        false,
        |c| c.sum(before_extraordinary),
    )?;
    out.head("VIII. Extraordinary items", 0, Head::ExtraordinaryItems)?;
    out.total("IX. Profit before tax (VII - VIII)", false, |c| {
        c.sum(before_tax)
    })?;
    out.heading("X. Tax expense:", 0);
    out.head("(1) Current tax", 1, Head::CurrentTax)?;
    out.head("(2) Deferred tax", 1, Head::DeferredTax)?;
    out.total(
        "XI. Profit (Loss) for the period from continuing operations",
        false,
        |c| c.sum(continuing),
    )?;
    out.head(
        "XII. Profit/(loss) from discontinuing operations",
        0,
        Head::DiscontinuingOperations,
    )?;
    out.head(
        "XIII. Tax expense of discontinuing operations",
        0,
        Head::TaxOfDiscontinuingOperations,
    )?;
    out.total(
        "XIV. Profit/(loss) from Discontinuing operations (after tax) (XII - XIII)",
        false,
        |c| c.sum(discontinuing),
    )?;
    out.total("XV. Profit (Loss) for the period (XI + XIV)", false, |c| {
        c.sum(|h| continuing(h) || discontinuing(h))
    })?;
    out.heading("XVI. Earnings per equity share:", 0);
    out.not_given("(1) Basic", 1);
    out.not_given("(2) Diluted", 1);
    Ok(())
}

/// The rows of a statement being built.
pub(super) struct Rows<'a> {
    columns: &'a [Column],
    detailed: bool,
    pub(super) out: Vec<ReportRow>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(params: &ReportParams, columns: &'a [Column]) -> Self {
        Rows {
            columns,
            detailed: match params.detail {
                Detail::Detailed => true,
                Detail::Condensed => false,
            },
            out: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, label: &str, depth: u8, kind: RowKind, cells: Vec<Cell>) {
        self.out.push(ReportRow {
            key: None,
            label: label.to_owned(),
            depth,
            kind,
            cells,
        });
    }

    pub(super) fn heading(&mut self, label: &str, depth: u8) {
        let cells = vec![Cell::Empty; self.columns.len()];
        self.push(label, depth, RowKind::Text, cells);
    }

    pub(super) fn not_given(&mut self, label: &str, depth: u8) {
        let cells = vec![Cell::Text(NOT_GIVEN.to_owned()); self.columns.len()];
        self.push(label, depth, RowKind::Item, cells);
    }

    pub(super) fn cells(
        &self,
        debit: bool,
        figure: impl Fn(&Column) -> Result<Figure, ReportError>,
    ) -> Result<Vec<Cell>, ReportError> {
        let columns = self.columns.iter();
        columns.map(|c| c.cell(figure(c)?, debit)).collect()
    }

    pub(super) fn total(
        &mut self,
        label: &str,
        debit: bool,
        figure: impl Fn(&Column) -> Result<Figure, ReportError>,
    ) -> Result<(), ReportError> {
        let cells = self.cells(debit, figure)?;
        self.push(label, 0, RowKind::Subtotal, cells);
        Ok(())
    }

    /// The line `head`, and when detailed the ledgers and stock it is made of.
    pub(super) fn head(&mut self, label: &str, depth: u8, head: Head) -> Result<(), ReportError> {
        let debit = head.is_debit();
        let cells = self.cells(debit, |c| c.of(head))?;
        self.push(label, depth, RowKind::Item, cells);
        if !self.detailed {
            return Ok(());
        }
        for (name, key) in named(self.columns, |i| i.to == Ok(head)) {
            let cells = self.cells(debit, |c| {
                let mut sum = Figure::default();
                for item in c.items.iter().filter(|i| i.to == Ok(head)) {
                    if item.name == name && item.key == key {
                        sum = sum.plus(Figure {
                            amount: item.amount,
                            provisional: item.provisional,
                        })?;
                    }
                }
                Ok(sum)
            })?;
            self.out.push(ReportRow {
                kind: if key.is_some() {
                    RowKind::Ledger
                } else {
                    RowKind::Item
                },
                key,
                label: name,
                depth: depth.saturating_add(1),
                cells,
            });
        }
        Ok(())
    }
}
