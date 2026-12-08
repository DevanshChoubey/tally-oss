//! Round s27: `ledgerly export stock` writes the stock summary, the godown summary and the batch
//! summary as CSV or XLSX, from the same report engine the screens use.
//!
//! Sources, read 2026-11-30: the Godown Summary
//! (<https://help.tallysolutions.com/docs/te9rel55/Reports/Display_Inventory_Reports/Location_Godown_Summary.htm>:
//! the closing quantity, rate and value of each godown, with opening, inwards and outwards on
//! request) and the Batch Summary (<https://help.tallysolutions.com/batch-summary/>: the inward
//! and outward quantities of each batch of a stock item). Expected figures are derived by hand
//! next to each one. All data is fictional.
//!
//! Seen failing (round s27): all three tests failed on the exit-code assertion, "unrecognized
//! subcommand 'stock'", before `export stock` existed. The stock summary's closing rate was first
//! expected as "100" and the run printed "100.00": the figure is the same, written with two
//! places as the export writes every rate.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::{BatchId, Decimal, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Batch, GodownAllocation, InventoryLine, LineRefs, StockItem, VoucherMode,
};
use s23_fixture::{ITEM, MAIN, PURCHASE, SUPPLIER, UNIT, company_file, invoice, ok, widget};
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn alloc(batch: Option<BatchId>, qty: i64, rupees: i64) -> GodownAllocation {
    GodownAllocation {
        godown: MAIN,
        batch,
        qty: Qty(Decimal::from(qty)),
        amount: Paise::new(rupees * 100),
    }
}

/// A company whose Widget is kept in batches W-0301 and W-0315, with 100 Widgets bought on 1 May
/// for 10,000.00: 60 (6,000.00) into W-0301 and 40 (4,000.00) into W-0315, all in Main Location.
fn company() -> (tempfile::TempDir, String) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(StockItem {
        batches_enabled: true,
        ..widget()
    })));
    for (id, name) in [(1, "W-0301"), (2, "W-0315")] {
        ok(api.execute(Command::CreateBatch(Batch {
            id: BatchId(id),
            item: ITEM,
            name: name.to_owned(),
            mfg: None,
            expiry: None,
        })));
    }
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = vec![InventoryLine {
        refs: LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::from(100)),
        unit: UNIT,
        rate: Rate(Decimal::from(100)),
        discount_percent: None,
        amount: Paise::new(1_000_000),
        ledger: Some(PURCHASE),
        godowns: vec![
            alloc(Some(BatchId(1)), 60, 6_000),
            alloc(Some(BatchId(2)), 40, 4_000),
        ],
    }]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/1".to_owned().into());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    drop(api);
    (dir, file)
}

/// Runs `export stock REPORT` for April 2026 to March 2027 and returns the CSV's records.
fn export(report: &str) -> Vec<Vec<String>> {
    let (dir, file) = company();
    let out = dir.path().join("out.csv");
    let run = ledgerly(&[
        "export",
        "stock",
        report,
        &file,
        "--from",
        "2026-04-01",
        "--to",
        "2027-03-31",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let text = std::fs::read_to_string(&out).unwrap();
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes())
        .records()
        .map(|r| r.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

/// The record whose first field is `label`.
fn row<'a>(records: &'a [Vec<String>], label: &str) -> &'a [String] {
    records
        .iter()
        .find(|r| r.first().map(String::as_str) == Some(label))
        .unwrap_or_else(|| panic!("no row {label:?} in {records:?}"))
}

#[test]
fn the_godown_summary_is_written_with_each_godown_and_its_items() {
    let records = export("godown-summary");
    assert_eq!(records[0][0], "Particulars");
    assert_eq!(records[0][7], "Closing quantity");
    // provenance: derived. All 100 Widgets went into Main Location on 1 May for 10,000.00 and
    // nothing left it: closing quantity 100, closing value 10,000.00, for the godown and the item
    // under it (indented two spaces, one level down).
    let godown = row(&records, "Main Location");
    assert_eq!(
        (godown[7].as_str(), godown[8].as_str()),
        ("100", "10000.00")
    );
    let item = row(&records, "  Widget");
    assert_eq!((item[7].as_str(), item[8].as_str()), ("100", "10000.00"));
}

#[test]
fn the_batch_summary_is_written_with_each_batch_under_its_item() {
    let records = export("batch-summary");
    // provenance: derived. The item holds 100 (10,000.00); W-0301 received 60 and W-0315 40,
    // and none went out, so the inwards and closing quantities are 60 and 40.
    let item = row(&records, "Widget");
    assert_eq!((item[7].as_str(), item[8].as_str()), ("100", "10000.00"));
    let first = row(&records, "  W-0301");
    assert_eq!((first[3].as_str(), first[7].as_str()), ("60", "60"));
    let second = row(&records, "  W-0315");
    assert_eq!((second[3].as_str(), second[7].as_str()), ("40", "40"));
}

#[test]
fn the_stock_summary_is_written_too() {
    let records = export("stock-summary");
    // provenance: derived, as above: 100 Widgets for 10,000.00 at 100.00 each.
    let item = row(&records, "Widget");
    assert_eq!(
        (item[7].as_str(), item[8].as_str(), item[9].as_str()),
        ("100", "10000.00", "100.00")
    );
}
