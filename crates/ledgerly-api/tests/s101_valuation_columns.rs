//! Round s101: Auto Column, Stock Valuation Methods, on the Profit & Loss A/c and the Balance
//! Sheet, through the API. All names and figures are fictional.
//!
//! Provenance: `derived`, by hand. One item, Widget, with three purchases at different rates and
//! one sale (books begin 1 April 2026; the purchases carry no GST, and the sale carries 18 per cent,
//! the rate of the item: 3,000.00 x 18% = 540.00):
//! - 10 April 2026: 10 bought for 1,000.00 (100.00 each);
//! - 10 May 2026: 10 bought for 1,200.00 (120.00 each);
//! - 10 June 2026: 10 bought for 1,500.00 (150.00 each);
//! - 10 July 2026: 15 sold for 3,000.00.
//!
//! Left in stock: 30 - 15 = 15. Purchases 3,700.00, sales 3,000.00, no opening stock.
//! - FIFO: the 15 sold are the first 10 (1,000.00) and 5 of the second lot, so what is left is 5 at
//!   120.00 + 10 at 150.00 = 600.00 + 1,500.00 = 2,100.00.
//! - Average cost (periodic): 3,700.00 / 30 = 123.33 a unit, so 15 x 3,700.00 / 30 = 1,850.00.
//! - Last purchase cost: 15 x 150.00 = 2,250.00.
//!
//! Gross profit = sales + closing stock - opening stock - purchases = 3,000.00 + closing - 3,700.00:
//! FIFO 1,400.00, average 1,150.00, last purchase cost 1,550.00. The balance sheet has the
//! supplier 3,700.00, the tax on the sale 540.00 and the profit (closing - 700.00) on the
//! liabilities side, and the buyer 3,540.00 and the closing stock on the assets side: both
//! 3,540.00 + closing.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, ExportFormat};
use ledgerly_core::{
    Decimal, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, InventoryLine, JournalSide, LineRefs, OpeningStock, Scenario, StockItem,
    ValuationMethod, Voucher, VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, company_file, invoice, items, ok, save_note, widget,
};
use time::Date;
use time::macros::date;

fn params(kind: ReportKind, columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2026 - 12 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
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
    post(
        &mut api,
        1,
        "P/0001",
        date!(2026 - 04 - 10),
        true,
        (10, 100_000),
    );
    post(
        &mut api,
        2,
        "P/0002",
        date!(2026 - 05 - 10),
        true,
        (10, 120_000),
    );
    post(
        &mut api,
        3,
        "P/0003",
        date!(2026 - 06 - 10),
        true,
        (10, 150_000),
    );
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

/// Posts a stock journal that produces 5 Gadgets for 200.00 on 1 August 2026. No page says whether
/// production sets the last purchase cost, so that method refuses the item (round s25); average
/// cost and FIFO take it in at its amount (5 x 40.00 = 200.00).
fn make_gadgets(api: &mut Api) {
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

fn refused(api: &Api, p: &ReportParams) -> String {
    match api.report(p).unwrap() {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}

fn row_cells(report: &Report, label: &str) -> Vec<Cell> {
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

#[test]
fn the_profit_and_loss_has_a_column_for_each_method_and_the_current_one() {
    // derived: see the module notes. Items at average cost, so the first column (each item at its
    // own method) equals the average cost column.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let p = params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods);
    let report = shown(&api, &p);
    assert_eq!(
        headings(&report),
        vec![
            "Each item's method",
            "FIFO",
            "Average Cost",
            "Last Purchase Cost"
        ]
    );
    assert_eq!(
        row_cells(&report, "Gross profit"),
        vec![
            Cell::Signed(rs(1_150)),
            Cell::Signed(rs(1_400)),
            Cell::Signed(rs(1_150)),
            Cell::Signed(rs(1_550)),
        ]
    );
    assert_eq!(
        row_cells(&report, "Closing stock"),
        vec![
            Cell::Amount(SignedAmount::cr(rs(1_850))),
            Cell::Amount(SignedAmount::cr(rs(2_100))),
            Cell::Amount(SignedAmount::cr(rs(1_850))),
            Cell::Amount(SignedAmount::cr(rs(2_250))),
        ]
    );
}

#[test]
fn the_current_column_is_the_report_as_it_was() {
    // derived: the first column is the single report; its gross profit and closing stock are the
    // single report's, whatever the other columns hold.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let single = shown(&api, &params(ReportKind::ProfitAndLoss, ColumnSpec::Single));
    let columns = shown(
        &api,
        &params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods),
    );
    for label in [
        "Opening stock",
        "Closing stock",
        "Gross profit",
        "Net profit",
    ] {
        assert_eq!(
            row_cells(&columns, label).first(),
            row_cells(&single, label).first(),
            "{label}"
        );
    }
}

#[test]
fn an_item_is_valued_by_the_columns_method_not_its_own() {
    // derived: Widget is set to FIFO, so the first column is FIFO's 1,400.00; the Average Cost
    // column still values it at average cost (1,150.00) and the Last Purchase Cost column at
    // last purchase cost (1,550.00): no item stays at its own method in a method's column.
    let (_dir, api) = books(ValuationMethod::Fifo);
    let report = shown(
        &api,
        &params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods),
    );
    assert_eq!(
        row_cells(&report, "Gross profit"),
        vec![
            Cell::Signed(rs(1_400)),
            Cell::Signed(rs(1_400)),
            Cell::Signed(rs(1_150)),
            Cell::Signed(rs(1_550)),
        ]
    );
}

#[test]
fn each_balance_sheet_column_balances_with_its_own_profit() {
    // derived: liabilities and assets both total 3,540.00 (the buyer's 3,000.00 and 540.00 of GST) +
    // closing stock: FIFO 5,640.00, average 5,390.00, last purchase cost 5,790.00; the first column is average cost (the item's own).
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let report = shown(
        &api,
        &params(ReportKind::BalanceSheet, ColumnSpec::ValuationMethods),
    );
    let side = |liabilities: i64, assets: i64| {
        [
            Cell::Amount(SignedAmount::cr(rs(liabilities))),
            Cell::Amount(SignedAmount::dr(rs(assets))),
        ]
    };
    let expected: Vec<Cell> = [
        side(5_390, 5_390),
        side(5_640, 5_640),
        side(5_390, 5_390),
        side(5_790, 5_790),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_eq!(report.totals, expected);
    let stock = row_cells(&report, "Closing stock");
    for (column, closing) in [1_850, 2_100, 1_850, 2_250].into_iter().enumerate() {
        assert_eq!(
            stock.get(column * 2 + 1),
            Some(&Cell::Amount(SignedAmount::dr(rs(closing)))),
            "column {column}"
        );
    }
    assert_eq!(
        report.columns.first().map(|c| c.label.as_str()),
        Some("Each item's method Liabilities")
    );
    assert_eq!(
        report.columns.get(2).map(|c| c.label.as_str()),
        Some("FIFO Liabilities")
    );
}

#[test]
fn the_current_balance_sheet_column_is_the_single_report() {
    // derived: the first pair of totals is the single report's pair.
    let (_dir, api) = books(ValuationMethod::AverageCost);
    let single = shown(&api, &params(ReportKind::BalanceSheet, ColumnSpec::Single));
    let columns = shown(
        &api,
        &params(ReportKind::BalanceSheet, ColumnSpec::ValuationMethods),
    );
    assert_eq!(columns.totals.get(..2), single.totals.get(..2));
}

#[test]
fn a_method_that_cannot_value_an_item_refuses_the_report_naming_item_and_method() {
    // derived: 5 Gadgets come from a stock journal (`make_gadgets`), which last purchase cost
    // cannot value and average cost and FIFO can (200.00). The whole report is refused, naming the
    // item and the method, and no column shows a blank or a zero for it. (Until round s110 the
    // case was an item with opening stock alone, which last purchase cost now values.)
    let (_dir, mut api) = books(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: StockItemId(2),
        name: "Gadget".to_owned(),
        ..widget()
    })));
    make_gadgets(&mut api);
    let words = refused(
        &api,
        &params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods),
    );
    assert!(words.contains("Gadget"), "{words}");
    assert!(words.contains("Last Purchase Cost"), "{words}");
}

#[test]
fn opening_stock_alone_is_valued_in_every_column() {
    // derived: Gadget has 5 in stock from its opening balance at 40.00 and no purchase: 200.00 at
    // the start and at the end under every method. The opening stock is 200.00, the closing stock
    // Widget's 1,850.00, 2,100.00, 1,850.00 and 2,250.00 with 200.00 more, and the gross profits
    // are as without it. On the balance sheet the 200.00 has no other opening balance against it,
    // so every column has a difference of 200.00 and both sides are 200.00 more than Widget's
    // 5,390.00, 5,640.00, 5,390.00 and 5,790.00.
    let (_dir, mut api) = books(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: StockItemId(2),
        name: "Gadget".to_owned(),
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(5)),
            rate: Rate(Decimal::from(40)),
        }],
        ..widget()
    })));
    let profit = shown(
        &api,
        &params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods),
    );
    assert_eq!(
        row_cells(&profit, "Opening stock"),
        vec![Cell::Amount(SignedAmount::dr(rs(200))); 4]
    );
    assert_eq!(
        row_cells(&profit, "Closing stock"),
        [2_050, 2_300, 2_050, 2_450].map(|n| Cell::Amount(SignedAmount::cr(rs(n))))
    );
    assert_eq!(
        row_cells(&profit, "Gross profit"),
        [1_150, 1_400, 1_150, 1_550].map(|n| Cell::Signed(rs(n)))
    );
    let sheet = shown(
        &api,
        &params(ReportKind::BalanceSheet, ColumnSpec::ValuationMethods),
    );
    let sides: Vec<Cell> = [5_590, 5_840, 5_590, 5_990]
        .into_iter()
        .flat_map(|n| {
            [
                Cell::Amount(SignedAmount::cr(rs(n))),
                Cell::Amount(SignedAmount::dr(rs(n))),
            ]
        })
        .collect();
    assert_eq!(sheet.totals, sides);
    let difference = row_cells(&sheet, "Difference in opening balances");
    for column in 0..4 {
        assert_eq!(
            difference[column * 2],
            Cell::Amount(SignedAmount::cr(rs(200))),
            "column {column}"
        );
    }
}

#[test]
fn the_columns_export_with_their_headings() {
    // derived: the export is the report, so its first line holds every heading.
    let (dir, api) = books(ValuationMethod::AverageCost);
    let path = dir.path().join("methods.csv");
    let p = params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods);
    ok(api.export_report(&p, ExportFormat::Csv, &path));
    let text = std::fs::read_to_string(&path).unwrap();
    for heading in [
        "Each item's method",
        "FIFO",
        "Average Cost",
        "Last Purchase Cost",
    ] {
        assert!(text.contains(heading), "{heading} missing from {text}");
    }
}

#[test]
fn a_fifo_item_is_valued_beside_another_item_that_moves() {
    // derived: Widget at FIFO closes at 2,100.00 (module notes). Gadget, also FIFO, has 5 at 40.00
    // from its opening and no movement: 200.00 at the start and at the end. Closing stock is
    // 2,300.00, and the gross profit 3,000.00 + 2,300.00 - 200.00 - 3,700.00 = 1,400.00.
    let (_dir, mut api) = books(ValuationMethod::Fifo);
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: StockItemId(2),
        name: "Gadget".to_owned(),
        valuation: ValuationMethod::Fifo,
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(5)),
            rate: Rate(Decimal::from(40)),
        }],
        ..widget()
    })));
    let report = shown(&api, &params(ReportKind::ProfitAndLoss, ColumnSpec::Single));
    assert_eq!(
        row_cells(&report, "Closing stock"),
        vec![Cell::Amount(SignedAmount::cr(rs(2_300)))]
    );
    assert_eq!(
        row_cells(&report, "Gross profit"),
        vec![Cell::Signed(rs(1_400))]
    );
}
