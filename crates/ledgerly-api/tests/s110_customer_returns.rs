//! Round s110: goods a customer returns, in every report that values stock, through the API.
//!
//! Provenance: `derived`, by hand, from the reading in `ledgerly_stock::avg` ("Goods returned by
//! customers", pages read 2026-12-21): they come back at cost, as a negative outward. The books:
//! 10 Widgets bought for 1,000.00 (100.00 each) on 10 April 2026; 5 sold for 750.00 on 10 May; 1 of
//! them back on a credit note for 150.00 on 10 June. Left: 10 - 5 + 1 = 6, all at 100.00: 600.00.
//! Gross profit: net sales 750.00 - 150.00 = 600.00, + closing 600.00 - purchases 1,000.00 =
//! 200.00, which is 4 units sold at a margin of 50.00.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Api;
use ledgerly_core::{Decimal, Outcome, Paise, Period, Qty, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario, Voucher, VoucherMode};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{KA_BUYER, PURCHASE, SALES, SUPPLIER, company_file, invoice, items, save_note};
use time::Date;
use time::macros::date;

fn params(kind: ReportKind, columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn post(
    api: &mut Api,
    id: u64,
    number: &str,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    paise: i64,
) {
    let (party, ledger) = if base == BaseVoucherKind::Purchase {
        (SUPPLIER, PURCHASE)
    } else {
        (KA_BUYER, SALES)
    };
    let draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    let _ = save_note(
        api,
        number,
        Voucher {
            id: VoucherId(id),
            date: on,
            reference: (base == BaseVoucherKind::CreditNote).then(|| "SI/0001".into()),
            inventory_lines: items(qty, paise, ledger).into(),
            ..draft
        },
    );
}

fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    post(
        &mut api,
        1,
        "P/0001",
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 10),
        10,
        100_000,
    );
    post(
        &mut api,
        2,
        "SI/0001",
        BaseVoucherKind::Sales,
        date!(2026 - 05 - 10),
        5,
        75_000,
    );
    post(
        &mut api,
        3,
        "CN/0001",
        BaseVoucherKind::CreditNote,
        date!(2026 - 06 - 10),
        1,
        15_000,
    );
    (dir, api)
}

fn shown(api: &Api, p: &ReportParams) -> Report {
    match api.report(p).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("no row {label:?}"))
        .cells
        .clone()
}

fn dr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

fn cr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::cr(Paise::new(paise)))
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

#[test]
fn the_stock_summary_takes_the_return_off_the_outwards() {
    // derived: opening nil; inwards the purchase alone, 10 for 1,000.00; outwards 5 - 1 = 4, at
    // cost 0 + 1,000.00 - 600.00 = 400.00 (4 x 100.00); closing 6 for 600.00 at 100.00.
    let (_dir, api) = books();
    let report = shown(&api, &params(ReportKind::StockSummary, ColumnSpec::Single));
    assert_eq!(
        cells(&report, "Widget"),
        vec![
            qty(0),
            dr(0),
            qty(10),
            dr(100_000),
            qty(4),
            dr(40_000),
            qty(6),
            dr(60_000),
            dr(10_000),
        ]
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("returned by customers")),
        "{:?}",
        report.notes
    );
}

#[test]
fn more_back_than_out_in_a_period_is_below_zero() {
    // derived: June alone opens with 5 for 500.00 (10 - 5 sold in May) and takes 1 back: outwards
    // -1 at 500.00 + 0 - 600.00 = -100.00, shown on the credit side; closing 6 for 600.00.
    let (_dir, api) = books();
    let mut june = params(ReportKind::StockSummary, ColumnSpec::Single);
    june.period = Period::new(date!(2026 - 06 - 01), date!(2026 - 06 - 30)).unwrap();
    let row = cells(&shown(&api, &june), "Widget");
    assert_eq!(row[0..2], [qty(5), dr(50_000)]);
    assert_eq!(row[2..4], [qty(0), dr(0)]);
    assert_eq!(row[4..6], [qty(-1), cr(10_000)]);
    assert_eq!(row[6..8], [qty(6), dr(60_000)]);
}

#[test]
fn the_godown_summary_shows_the_same_figures() {
    // derived: the Widget is in Main Location alone, so the godown's row is the item's.
    let (_dir, api) = books();
    let summary = shown(&api, &params(ReportKind::StockSummary, ColumnSpec::Single));
    let godowns = shown(&api, &params(ReportKind::GodownSummary, ColumnSpec::Single));
    assert_eq!(cells(&godowns, "Widget"), cells(&summary, "Widget"));
    assert_eq!(godowns.totals, summary.totals);
}

#[test]
fn every_method_gives_six_at_cost_on_the_profit_and_loss_and_the_balance_sheet() {
    // derived (module notes): one purchase rate, so each item's method, FIFO, average cost and
    // last purchase cost all close at 600.00 and all give a gross profit of 200.00.
    let (_dir, api) = books();
    let profit = shown(
        &api,
        &params(ReportKind::ProfitAndLoss, ColumnSpec::ValuationMethods),
    );
    assert_eq!(cells(&profit, "Closing stock"), vec![cr(60_000); 4]);
    assert_eq!(
        cells(&profit, "Gross profit"),
        vec![Cell::Signed(Paise::new(20_000)); 4]
    );
    let sheet = shown(
        &api,
        &params(ReportKind::BalanceSheet, ColumnSpec::ValuationMethods),
    );
    let stock = cells(&sheet, "Closing stock");
    for column in 0..4 {
        assert_eq!(stock[column * 2 + 1], dr(60_000), "column {column}");
        let sides: Vec<Paise> = sheet.totals[column * 2..column * 2 + 2]
            .iter()
            .map(|cell| {
                let Cell::Amount(a) = cell else {
                    panic!("not an amount: {cell:?}")
                };
                a.amount
            })
            .collect();
        assert_eq!(sides[0], sides[1], "column {column}");
    }
}
