//! Round s106: Auto Column, Stock Valuation Methods, on the Stock Summary, through the API. All
//! names and figures are fictional.
//!
//! Provenance: `derived`, by hand, from the same books as round s101 (books begin 1 April 2026;
//! one item, Widget, no opening stock; the purchases carry no GST):
//! - 10 April 2026: 10 bought for 1,000.00 (100.00 each);
//! - 10 May 2026: 10 bought for 1,200.00 (120.00 each);
//! - 10 June 2026: 10 bought for 1,500.00 (150.00 each);
//! - 10 July 2026: 15 sold for 3,000.00.
//!
//! Left in stock: 30 - 15 = 15.
//! - FIFO: the 15 sold are the first 10 (1,000.00) and 5 of the second lot, so what is left is 5 at
//!   120.00 + 10 at 150.00 = 600.00 + 1,500.00 = 2,100.00.
//! - Average cost (periodic): 3,700.00 / 30 = 123.33 a unit, so 15 x 3,700.00 / 30 = 1,850.00.
//! - Last purchase cost: 15 x 150.00 = 2,250.00.
//!
//! The Stock Summary page says the report "displays the value of stock as per different costing
//! methods, along with the default method" (<https://help.tallysolutions.com/stock-summary/>, read
//! 2026-12-21), so each method has one column of the closing value after the nine of the report as
//! it stands; the same three values are the closing stock of the Profit & Loss A/c and the
//! Balance Sheet under the method (round s101).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, ExportFormat};
use ledgerly_core::{Clock, Outcome, Paise, Period, SignedAmount, StockItemId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, InventoryLine, JournalSide, LineRefs, Scenario, StockItem, ValuationMethod,
    Voucher, VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    KA_BUYER, PURCHASE, SALES, SUPPLIER, company_file, invoice, items, ok, save_note, widget,
};
use time::Date;
use time::OffsetDateTime;
use time::macros::date;

/// The place of the closing value among the nine columns of the report as it stands.
const CLOSING: usize = 7;
/// The columns of the methods: FIFO, Average Cost, Last Purchase Cost.
const FIFO: usize = 9;
const AVERAGE: usize = 10;
const LAST: usize = 11;

fn params(kind: ReportKind, columns: ColumnSpec, detail: Detail) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2026 - 12 - 31),
        scenario: Scenario::Actual,
        detail,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn summary(columns: ColumnSpec, detail: Detail) -> ReportParams {
    params(ReportKind::StockSummary, columns, detail)
}

fn post(api: &mut Api, id: u64, number: &str, on: Date, buy: bool, lot: (i64, i64)) {
    let (base, party, ledger) = if buy {
        (BaseVoucherKind::Purchase, SUPPLIER, PURCHASE)
    } else {
        (BaseVoucherKind::Sales, KA_BUYER, SALES)
    };
    let draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    let draft = Voucher {
        id: VoucherId(id),
        date: on,
        inventory_lines: items(lot.0, lot.1, ledger).into(),
        ..draft
    };
    let _ = save_note(api, number, draft);
}

/// The books of the module notes, Widget valued as `own` says.
fn books(own: ValuationMethod) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(StockItem {
        valuation: own,
        ..widget()
    })));
    let lots = [
        (1, "P/0001", date!(2026 - 04 - 10), 100_000),
        (2, "P/0002", date!(2026 - 05 - 10), 120_000),
        (3, "P/0003", date!(2026 - 06 - 10), 150_000),
    ];
    for (id, number, on, amount) in lots {
        post(&mut api, id, number, on, true, (10, amount));
    }
    post(
        &mut api,
        4,
        "S/0001",
        date!(2026 - 07 - 10),
        false,
        (15, 300_000),
    );
    (dir, api)
}

/// Adds Gadget, 5 of them from a stock journal that produces them for 200.00 on 1 August 2026. No
/// page says whether production sets the last purchase cost, so that method refuses the item
/// (round s25); average cost and FIFO take it in at its amount, 200.00. (Until round s110 Gadget had
/// opening stock alone, which last purchase cost now values.)
fn add_gadget(api: &mut Api) {
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: StockItemId(2),
        name: "Gadget".to_owned(),
        ..widget()
    })));
    let line = InventoryLine {
        item: StockItemId(2),
        ledger: None,
        refs: LineRefs {
            side: Some(JournalSide::Destination),
            ..LineRefs::default()
        },
        ..items(5, 20_000, PURCHASE).remove(0)
    };
    ok(api.execute(Command::PostVoucher(Voucher {
        id: VoucherId(9),
        number: Some("SJ/0001".into()),
        date: date!(2026 - 08 - 01),
        party: None,
        inventory_lines: vec![line].into(),
        ..invoice(
            BaseVoucherKind::StockJournal,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            None,
            Vec::new(),
        )
    })));
}

fn shown(api: &Api, p: &ReportParams) -> Report {
    match api.report(p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

fn row_cells(report: &Report, label: &str, depth: u8) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|row| row.label == label && row.depth == depth)
        .unwrap_or_else(|| panic!("no row {label:?}"))
        .cells
        .clone()
}

/// The cells of the first row labelled `label`, at any depth.
fn labelled(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("no row {label:?}"))
        .cells
        .clone()
}

fn headings(report: &Report) -> Vec<String> {
    report.columns.iter().map(|c| c.label.clone()).collect()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn debit(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(rs(rupees)))
}

/// The amount of a cell that holds one, on either side.
fn amount_of(cell: &Cell) -> Paise {
    match cell {
        Cell::Amount(a) => a.amount,
        other @ (Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. }
        | Cell::Unsupported(_)) => panic!("not an amount: {other:?}"),
    }
}

#[test]
fn each_method_has_a_column_of_closing_values() {
    // derived: see the module notes. Widget is at average cost, so the column of the report as it
    // stands (the seventh, "Closing value") is 1,850.00 and the three methods give 2,100.00,
    // 1,850.00 and 2,250.00. The total of a column is its one item.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let report = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Condensed),
    );
    let names = headings(&report);
    assert_eq!(names.len(), 12);
    assert_eq!(
        names.get(CLOSING).map(String::as_str),
        Some("Closing value")
    );
    assert_eq!(
        names.get(FIFO..),
        Some(&["FIFO", "Average Cost", "Last Purchase Cost"].map(str::to_owned)[..])
    );
    let widget_row = row_cells(&report, "Widget", 0);
    assert_eq!(widget_row.len(), 12);
    assert_eq!(widget_row.get(CLOSING), Some(&debit(1_850)));
    assert_eq!(widget_row.get(FIFO), Some(&debit(2_100)));
    assert_eq!(widget_row.get(AVERAGE), Some(&debit(1_850)));
    assert_eq!(widget_row.get(LAST), Some(&debit(2_250)));
    assert_eq!(report.totals.len(), 12);
    assert_eq!(report.totals.get(FIFO), Some(&debit(2_100)));
    assert_eq!(report.totals.get(AVERAGE), Some(&debit(1_850)));
    assert_eq!(report.totals.get(LAST), Some(&debit(2_250)));
}

#[test]
fn the_nine_columns_are_the_report_as_it_was() {
    // derived: the report as it stands is the first nine columns of the report with the methods,
    // row for row and in its total, whatever the methods' columns hold.
    let (_dir, api) = books(ValuationMethod::Fifo);
    let single = shown(&api, &summary(ColumnSpec::Single, Detail::Detailed));
    let by_method = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Detailed),
    );
    assert_eq!(single.rows.len(), by_method.rows.len());
    for (one, many) in single.rows.iter().zip(&by_method.rows) {
        assert_eq!(one.label, many.label);
        assert_eq!(one.cells.as_slice(), many.cells.get(..9).unwrap());
    }
    assert_eq!(single.totals.as_slice(), by_method.totals.get(..9).unwrap());
    // derived: Widget is at FIFO, so the report as it stands has FIFO's 2,100.00.
    assert_eq!(
        row_cells(&by_method, "Widget", 0).get(CLOSING),
        Some(&debit(2_100))
    );
}

#[test]
fn an_item_is_valued_by_the_columns_method_not_its_own() {
    // derived: Widget is set to FIFO; the Average Cost column still values it at average cost
    // (1,850.00) and the Last Purchase Cost column at last purchase cost (2,250.00).
    let (_dir, api) = books(ValuationMethod::Fifo);
    let report = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Condensed),
    );
    let widget_row = row_cells(&report, "Widget", 0);
    assert_eq!(widget_row.get(FIFO), Some(&debit(2_100)));
    assert_eq!(widget_row.get(AVERAGE), Some(&debit(1_850)));
    assert_eq!(widget_row.get(LAST), Some(&debit(2_250)));
}

#[test]
fn the_totals_are_the_closing_stock_of_the_profit_and_loss_and_the_balance_sheet() {
    // derived: the closing stock under a method is the same figure on the three reports: 2,100.00
    // under FIFO, 1,850.00 under average cost and 2,250.00 under last purchase cost, at the end
    // of the same period. The Profit & Loss A/c and the Balance Sheet columns are the current
    // one (average cost, the item's own) and then FIFO, Average Cost and Last Purchase Cost.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let stock = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Condensed),
    );
    let profit = shown(
        &api,
        &params(
            ReportKind::ProfitAndLoss,
            ColumnSpec::ValuationMethods,
            Detail::Detailed,
        ),
    );
    let sheet = shown(
        &api,
        &params(
            ReportKind::BalanceSheet,
            ColumnSpec::ValuationMethods,
            Detail::Detailed,
        ),
    );
    let on_profit = labelled(&profit, "Closing stock");
    let on_sheet = labelled(&sheet, "Closing stock");
    // The stock summary's columns: the one as it stands, then each method.
    for (column, pair) in [(CLOSING, 0), (FIFO, 1), (AVERAGE, 2), (LAST, 3)] {
        let total = amount_of(stock.totals.get(column).unwrap());
        assert_eq!(
            total,
            amount_of(on_profit.get(pair).unwrap()),
            "profit {pair}"
        );
        // The balance sheet has a pair of cells for each column; its assets side is the second.
        assert_eq!(
            total,
            amount_of(on_sheet.get(pair * 2 + 1).unwrap()),
            "sheet {pair}"
        );
    }
}

#[test]
fn a_method_that_cannot_value_an_item_refuses_its_column_naming_the_item() {
    // derived: Gadget (see `add_gadget`) cannot be valued by last purchase cost. In that column
    // its cell is refused, naming Gadget, and so is the total, which would otherwise leave it
    // out: no partial total. Widget's own cell in the column keeps its figure (2,250.00, a
    // figure that is right for it). The other columns hold both items: FIFO 2,100.00 + 200.00 =
    // 2,300.00, average cost 1,850.00 + 200.00 = 2,050.00, which is also the column as it stands
    // (both items at average cost).
    let (_dir, mut api) = books(ValuationMethod::AverageCost);
    add_gadget(&mut api);
    let report = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Condensed),
    );
    assert_eq!(report.totals.get(CLOSING), Some(&debit(2_050)));
    assert_eq!(report.totals.get(FIFO), Some(&debit(2_300)));
    assert_eq!(report.totals.get(AVERAGE), Some(&debit(2_050)));
    let gadget = row_cells(&report, "Gadget", 0);
    assert_eq!(gadget.get(FIFO), Some(&debit(200)));
    assert_eq!(gadget.get(AVERAGE), Some(&debit(200)));
    for cell in [gadget.get(LAST), report.totals.get(LAST)] {
        match cell.unwrap() {
            Cell::Unsupported(u) => {
                let words = format!("{} {}", u.what, u.reason);
                assert!(words.contains("Gadget"), "{words}");
                assert!(u.reason.starts_with("Last Purchase Cost: "), "{words}");
            }
            other @ (Cell::Amount(_)
            | Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Empty
            | Cell::Provisional { .. }) => panic!("expected a refusal, got {other:?}"),
        }
    }
    assert_eq!(
        row_cells(&report, "Widget", 0).get(LAST),
        Some(&debit(2_250))
    );
}

#[test]
fn a_godown_row_below_an_item_carries_the_columns() {
    // derived: Widget is held in one godown only, so its godown row repeats the item's figures
    // (the report's rule for one godown), in the three columns of the methods too.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let report = shown(
        &api,
        &summary(ColumnSpec::ValuationMethods, Detail::Detailed),
    );
    let item = row_cells(&report, "Widget", 0);
    let godown = report
        .rows
        .iter()
        .find(|row| row.depth == 1)
        .unwrap()
        .cells
        .clone();
    assert_eq!(godown.len(), 12);
    assert_eq!(godown.get(CLOSING..), item.get(CLOSING..));
    assert_eq!(godown.get(LAST), Some(&debit(2_250)));
}

#[test]
fn the_export_carries_the_columns_and_the_print_refuses_in_words() {
    // derived: the export is the report, so it holds the three headings; the stock summary has no
    // print layout, so printing it says so and names the export to use instead, and no page is
    // made without the columns.
    let (dir, api) = books(ValuationMethod::AverageCost);
    let p = summary(ColumnSpec::ValuationMethods, Detail::Condensed);
    let path = dir.path().join("stock.csv");
    ok(api.export_report(&p, ExportFormat::Csv, &path));
    let text = std::fs::read_to_string(&path).unwrap();
    for heading in ["FIFO", "Average Cost", "Last Purchase Cost"] {
        assert!(text.contains(heading), "{heading} missing from {text}");
    }
    match api.print_report(&p).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("no print layout"), "{}", u.reason);
            assert!(u.reason.contains("export"), "{}", u.reason);
        }
        Outcome::Value(_) => panic!("expected the print to be refused"),
    }
}

#[test]
fn a_company_without_stock_items_is_refused_in_words() {
    // derived: with no stock item there is nothing to value, so the choice is refused and says so.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let api = Api::create(&path, &s23_fixture::company(), clock).unwrap();
    match api
        .report(&summary(ColumnSpec::ValuationMethods, Detail::Condensed))
        .unwrap()
    {
        Outcome::Unsupported(u) => assert!(u.reason.contains("no stock items"), "{}", u.reason),
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}

#[test]
fn the_columns_are_refused_while_only_exceptions_are_shown() {
    // derived: an item can be an exception under one method only, so a total could be of other
    // items than the rows shown; the choice is refused and says what to do.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let p = ReportParams {
        exceptions_only: true,
        ..summary(ColumnSpec::ValuationMethods, Detail::Condensed)
    };
    match api.report(&p).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("show all items"), "{}", u.reason),
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}

#[test]
fn the_godown_summary_does_not_take_the_columns() {
    // derived: only the stock summary has the choice; another stock report says it has not.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let p = params(
        ReportKind::GodownSummary,
        ColumnSpec::ValuationMethods,
        Detail::Condensed,
    );
    match api.report(&p).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.what.contains("valuation method columns"), "{}", u.what);
        }
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}
