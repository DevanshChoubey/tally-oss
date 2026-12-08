//! Round s25: stock items kept in batches.
//!
//! The product's batch pages (<https://help.tallysolutions.com/batches-setup/>,
//! <https://help.tallysolutions.com/purchase-with-batches/>,
//! <https://help.tallysolutions.com/sales-with-batches/> and
//! <https://help.tallysolutions.com/batch-summary/>, read 2026-11-29): an item set to "Maintain in
//! batches" has each purchase and sales line allocated to batches, and the Batch Summary shows the
//! inward, outward and closing quantity of each batch. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ApiError, Command};
use ledgerly_core::{
    BatchId, Decimal, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId,
};
use ledgerly_model::{
    BaseVoucherKind, Batch, GodownAllocation, InventoryLine, Scenario, StockItem, VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, widget,
};
use time::macros::date;

const B1: BatchId = BatchId(1);
const B2: BatchId = BatchId(2);

/// A report row's label and depth with its inwards, outwards and closing quantity cells.
type RowCells<'a> = (
    &'a str,
    u8,
    Option<&'a Cell>,
    Option<&'a Cell>,
    Option<&'a Cell>,
);

fn batch(id: BatchId, item: StockItemId, name: &str) -> Batch {
    Batch {
        id,
        item,
        name: name.to_owned(),
        mfg: Some(date!(2026 - 03 - 01)),
        expiry: Some(date!(2028 - 02 - 29)),
    }
}

fn batched_widget() -> StockItem {
    StockItem {
        batches_enabled: true,
        track_mfg_date: true,
        use_expiry_dates: true,
        ..widget()
    }
}

fn alloc(batch: Option<BatchId>, qty: i64, rupees: i64) -> GodownAllocation {
    GodownAllocation {
        godown: MAIN,
        batch,
        qty: Qty(Decimal::from(qty)),
        amount: Paise::new(rupees * 100),
    }
}

fn line(
    qty: i64,
    rupees: i64,
    ledger: ledgerly_core::LedgerId,
    godowns: Vec<GodownAllocation>,
) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger: Some(ledger),
        godowns,
    }
}

fn save(
    api: &mut ledgerly_api::Api,
    base: BaseVoucherKind,
    party: ledgerly_core::LedgerId,
    number: &str,
    lines: Vec<InventoryLine>,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = lines.into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(number.to_owned().into());
    draft.id = ledgerly_core::VoucherId(if base == BaseVoucherKind::Sales { 2 } else { 1 });
    api.execute(Command::PostVoucher(draft))
}

fn batches_report() -> ReportParams {
    ReportParams {
        kind: ReportKind::BatchSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100)))
}

fn batched_company() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(batched_widget())));
    ok(api.execute(Command::CreateBatch(batch(B1, ITEM, "W-0301"))));
    ok(api.execute(Command::CreateBatch(batch(B2, ITEM, "W-0315"))));
    (dir, api)
}

#[test]
fn the_batch_summary_shows_each_batch_of_an_item() {
    let (_dir, mut api) = batched_company();
    // provenance: derived. Purchase of 100 Widgets at 100.00 = 10,000.00: 60 (6,000.00) in batch
    // W-0301 and 40 (4,000.00) in batch W-0315. Sale of 30 from W-0301 at 150.00 = 4,500.00.
    // Closing: W-0301 60 - 30 = 30, W-0315 40, the item 70.
    ok(save(
        &mut api,
        BaseVoucherKind::Purchase,
        SUPPLIER,
        "P/1",
        vec![line(
            100,
            10_000,
            PURCHASE,
            vec![alloc(Some(B1), 60, 6_000), alloc(Some(B2), 40, 4_000)],
        )],
    ));
    ok(save(
        &mut api,
        BaseVoucherKind::Sales,
        KA_BUYER,
        "S/1",
        vec![line(30, 4_500, SALES, vec![alloc(Some(B1), 30, 4_500)])],
    ));
    let report = ok(api.report(&batches_report()));
    let rows: Vec<RowCells<'_>> = report
        .rows
        .iter()
        .map(|r| {
            (
                r.label.as_str(),
                r.depth,
                r.cells.get(2),
                r.cells.get(4),
                r.cells.get(6),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Widget", 0, Some(&qty(100)), Some(&qty(30)), Some(&qty(70))),
            ("W-0301", 1, Some(&qty(60)), Some(&qty(30)), Some(&qty(30))),
            ("W-0315", 1, Some(&qty(40)), Some(&qty(0)), Some(&qty(40))),
        ]
    );
    // provenance: derived, average cost with one purchase: 70 left x 100.00 = 7,000.00 for the
    // item. Stock is valued per item, so a batch of an item held in two batches has no value.
    assert_eq!(report.rows[0].cells.get(7), Some(&dr(7_000)));
    assert!(matches!(
        report.rows[1].cells.get(7),
        Some(Cell::Unsupported(_))
    ));
    assert!(matches!(
        report.rows[2].cells.get(7),
        Some(Cell::Unsupported(_))
    ));
    assert_eq!(report.totals.get(7), Some(&dr(7_000)));
}

#[test]
fn a_batch_holding_all_the_stock_carries_the_item_value() {
    let (_dir, mut api) = batched_company();
    // provenance: derived. 50 Widgets at 100.00 = 5,000.00, all in W-0301: the batch holds the
    // whole item, so its closing value is the item's, 5,000.00.
    ok(save(
        &mut api,
        BaseVoucherKind::Purchase,
        SUPPLIER,
        "P/1",
        vec![line(50, 5_000, PURCHASE, vec![alloc(Some(B1), 50, 5_000)])],
    ));
    let report = ok(api.report(&batches_report()));
    let labels: Vec<&str> = report.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, vec!["Widget", "W-0301"]);
    assert_eq!(report.rows[1].cells.get(7), Some(&dr(5_000)));
}

#[test]
fn a_batch_of_another_item_is_refused() {
    let (_dir, mut api) = batched_company();
    let mut other = batched_widget();
    other.id = StockItemId(2);
    other.name = "Gadget".to_owned();
    ok(api.execute(Command::CreateStockItem(other)));
    ok(api.execute(Command::CreateBatch(batch(
        BatchId(3),
        StockItemId(2),
        "G-1",
    ))));
    let out = save(
        &mut api,
        BaseVoucherKind::Purchase,
        SUPPLIER,
        "P/1",
        vec![line(
            10,
            1_000,
            PURCHASE,
            vec![alloc(Some(BatchId(3)), 10, 1_000)],
        )],
    );
    let text = format!("{out:?}");
    assert!(!matches!(out, Ok(Outcome::Value(_))), "{text}");
    assert!(text.contains("belongs to"), "{text}");
}
