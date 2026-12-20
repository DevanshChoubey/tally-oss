//! Round s96: a purchase return in the books and the reports that value stock.
//!
//! Provenance: `derived`. The fixture item is valued at average cost. 10 widgets are bought for
//! 10,000.00 on 5 October 2026 (one price). Returned at that price (4 for 4,000.00) the pool is
//! 6 / 6,000.00 under either reading, so the balance sheet shows a value. Returned at another price
//! (4 for 4,500.00) reading A gives 6 x 1,000.00 = 6,000.00 and reading B 6 / 5,500.00 = 5,500.00:
//! the balance sheet refuses, naming the item and the note. The trial balance and GSTR-1 never
//! needed the stock value, so they show in both.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Api;
use ledgerly_core::{Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario, Voucher, VoucherMode};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{PURCHASE, SUPPLIER, company_file, invoice, items, save_note};
use time::macros::date;

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2026 - 12 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn post_item_voucher(
    api: &mut Api,
    base: BaseVoucherKind,
    id: u64,
    number: &str,
    back: (i64, i64),
) {
    let draft = invoice(
        base,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let draft = Voucher {
        id: VoucherId(id),
        inventory_lines: items(back.0, back.1, PURCHASE).into(),
        ..draft
    };
    let _ = save_note(api, number, draft);
}

fn books_with_return(paise: i64) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    post_item_voucher(
        &mut api,
        BaseVoucherKind::Purchase,
        1,
        "P/0001",
        (10, 1_000_000),
    );
    post_item_voucher(
        &mut api,
        BaseVoucherKind::DebitNote,
        2,
        "DN/0001",
        (4, paise),
    );
    (dir, api)
}

fn shown(api: &Api, kind: ReportKind) -> Report {
    match api.report(&params(kind)).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("refused: {u:?}"),
    }
}

/// Whether any cell of the row `label` is an amount of exactly `paise`.
fn row_has_amount(report: &Report, label: &str, paise: i64) -> bool {
    report
        .rows
        .iter()
        .filter(|row| row.label == label)
        .flat_map(|row| row.cells.iter())
        .any(|cell| matches!(cell, Cell::Amount(a) if a.amount == Paise::new(paise)))
}

// derived: 10 bought for 10,000.00 (1,000.00 each), 4 returned for 4,000.00, so 6 left at the
// pool rate: 6 x 1,000.00 = 6,000.00 = 600,000 paise, under reading A (an issue at average cost)
// and reading B (pool 6 / 6,000.00). The balance sheet's two sides are equal and carry that
// closing stock, the profit and loss carries it too, and the trial balance still runs.
#[test]
fn a_return_at_the_purchase_price_shows_the_balance_sheet() {
    let (_dir, api) = books_with_return(400_000);
    let _ = shown(&api, ReportKind::TrialBalance);
    let sheet = shown(&api, ReportKind::BalanceSheet);
    // The supplier is owed 10,000.00 - 4,000.00 = 6,000.00, and the stock is the only asset.
    let supplier_due = SignedAmount::cr(Paise::new(600_000));
    let assets = SignedAmount::dr(Paise::new(600_000));
    assert_eq!(sheet.totals[0], Cell::Amount(supplier_due));
    assert_eq!(sheet.totals[1], Cell::Amount(assets));
    assert!(
        row_has_amount(&sheet, "Closing stock", 600_000),
        "{:?}",
        sheet.rows
    );
    let profit = shown(&api, ReportKind::ProfitAndLoss);
    assert!(
        row_has_amount(&profit, "Closing stock", 600_000),
        "{:?}",
        profit.rows
    );
}

#[test]
fn a_return_at_another_price_refuses_the_balance_sheet_naming_item_and_note() {
    let (_dir, api) = books_with_return(450_000);
    match api.report(&params(ReportKind::TrialBalance)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("trial balance refused: {u:?}"),
    }
    match api.report(&params(ReportKind::BalanceSheet)).unwrap() {
        Outcome::Unsupported(u) => {
            let words = format!("{} {}", u.what, u.reason);
            assert!(words.contains("DN/0001"), "{words}");
            assert!(words.contains("Widget"), "{words}");
        }
        Outcome::Value(_) => panic!("expected a refusal"),
    }
}

// derived (round s96): the same books, the stock summary. The balance sheet refuses because it
// needs every item's value, but the stock summary shows the Widget row with its quantity (10 bought,
// 4 returned, 6 left) and says on its value and on the total, naming the note, that there is none.
#[test]
fn the_stock_summary_shows_the_quantity_and_says_why_the_value_is_missing() {
    let (_dir, api) = books_with_return(450_000);
    let summary = shown(&api, ReportKind::StockSummary);
    let widget = summary.rows.iter().find(|r| r.label == "Widget").unwrap();
    assert_eq!(
        widget.cells[6],
        Cell::Qty(ledgerly_core::Qty(ledgerly_core::Decimal::from(6)))
    );
    match &widget.cells[7] {
        Cell::Unsupported(u) => assert!(u.reason.contains("DN/0001"), "{u:?}"),
        other @ (Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. }) => panic!("expected a refusal, got {other:?}"),
    }
    assert!(matches!(summary.totals[7], Cell::Unsupported(_)));
}
