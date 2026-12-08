//! Round s27: the stock vouchers that move stock without an invoice (delivery and receipt notes,
//! the stock journal and the physical stock count) carry a batch on each allocation, as the
//! invoices do, so the screens can offer the batch.
//!
//! Sources, read 2026-11-30: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and sales with batches (<https://help.tallysolutions.com/sales-with-batches/>): an item kept in
//! batches takes its batch in Stock Item Allocations; the Stock Journal page
//! (<https://help.tallysolutions.com/docs/te9rel55/Voucher_Entry/Inventory_Vouchers/Stock_Journal_Voucher.htm>):
//! source and destination each with their godown and batch; the physical stock page
//! (<https://help.tallysolutions.com/physical-stock/>): "the item, its godown and batch and the
//! quantity counted". Expected figures are derived by hand next to each one. All data is
//! fictional.
//!
//! Seen failing (round s27): the count of two batches of one item was refused, "the count shares
//! item and godown with another movement on the same date", because the store keyed the same-day
//! check on item and godown without the batch. The note and stock journal tests passed at their
//! first run: the engine already moved stock by batch for them, and they pin it before the
//! screens send batches.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::Command;
use ledgerly_core::{
    BatchId, Decimal, LedgerId, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Batch, GodownAllocation, InventoryLine, JournalSide, LineRefs, Scenario,
    StockItem, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SUPPLIER, UNIT, company_file, invoice, ok, vtype, widget,
};
use time::Date;
use time::macros::date;

const B1: BatchId = BatchId(1);
const B2: BatchId = BatchId(2);

fn alloc(batch: BatchId, qty: i64, rupees: i64) -> GodownAllocation {
    GodownAllocation {
        godown: MAIN,
        batch: Some(batch),
        qty: Qty(Decimal::from(qty)),
        amount: Paise::new(rupees * 100),
    }
}

fn line(qty: i64, rupees: i64, refs: LineRefs, godowns: Vec<GodownAllocation>) -> InventoryLine {
    InventoryLine {
        refs,
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger: None,
        godowns,
    }
}

fn voucher(
    id: u64,
    base: BaseVoucherKind,
    party: Option<LedgerId>,
    on: Date,
    lines: Vec<InventoryLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("N/{id}").into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new(),
        inventory_lines: lines.into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// The Widget kept in batches W-0301 and W-0315, and 100 bought on 1 May for 10,000.00: 60
/// (6,000.00) into W-0301 and 40 (4,000.00) into W-0315.
fn company() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(StockItem {
        batches_enabled: true,
        ..widget()
    })));
    for (id, name) in [(B1, "W-0301"), (B2, "W-0315")] {
        ok(api.execute(Command::CreateBatch(Batch {
            id,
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
    let mut bought = line(
        100,
        10_000,
        LineRefs::default(),
        vec![alloc(B1, 60, 6_000), alloc(B2, 40, 4_000)],
    );
    bought.ledger = Some(PURCHASE);
    draft.inventory_lines = vec![bought].into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("P/1".to_owned().into());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    (dir, api)
}

/// The batch summary for the year: (label, closing quantity) per row.
fn closing_by_batch(api: &ledgerly_api::Api) -> Vec<(String, Option<Cell>)> {
    let report = ok(api.report(&ReportParams {
        kind: ReportKind::BatchSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    report
        .rows
        .iter()
        .map(|r| (r.label.clone(), r.cells.get(6).cloned()))
        .collect()
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

fn rows(expected: &[(&str, i64)]) -> Vec<(String, Option<Cell>)> {
    expected
        .iter()
        .map(|(l, n)| ((*l).to_owned(), Some(qty(*n))))
        .collect()
}

#[test]
fn a_delivery_note_takes_the_goods_out_of_the_batch_it_names() {
    let (_dir, mut api) = company();
    let refs = LineRefs {
        tracking: Some("N/2".to_owned()),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::DeliveryNote,
        Some(KA_BUYER),
        date!(2026 - 06 - 01),
        vec![line(10, 1_500, refs, vec![alloc(B1, 10, 1_500)])],
    ))));
    // provenance: derived. W-0301 60 - 10 delivered = 50; W-0315 untouched at 40; item 90.
    assert_eq!(
        closing_by_batch(&api),
        rows(&[("Widget", 90), ("W-0301", 50), ("W-0315", 40)])
    );
}

#[test]
fn a_receipt_note_brings_the_goods_into_the_batch_it_names() {
    let (_dir, mut api) = company();
    let refs = LineRefs {
        tracking: Some("N/2".to_owned()),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::ReceiptNote,
        Some(SUPPLIER),
        date!(2026 - 06 - 01),
        vec![line(5, 500, refs, vec![alloc(B2, 5, 500)])],
    ))));
    // provenance: derived. W-0315 40 + 5 received = 45; W-0301 untouched at 60; item 105.
    assert_eq!(
        closing_by_batch(&api),
        rows(&[("Widget", 105), ("W-0301", 60), ("W-0315", 45)])
    );
}

#[test]
fn a_stock_journal_moves_stock_from_one_batch_to_another() {
    let (_dir, mut api) = company();
    let source = LineRefs {
        side: Some(JournalSide::Source),
        ..LineRefs::default()
    };
    let destination = LineRefs {
        side: Some(JournalSide::Destination),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::StockJournal,
        None,
        date!(2026 - 06 - 01),
        vec![
            line(20, 2_000, source, vec![alloc(B1, 20, 2_000)]),
            line(20, 2_000, destination, vec![alloc(B2, 20, 2_000)]),
        ],
    ))));
    // provenance: derived. 20 out of W-0301 (60 - 20 = 40) into W-0315 (40 + 20 = 60); the item
    // still holds 100.
    assert_eq!(
        closing_by_batch(&api),
        rows(&[("Widget", 100), ("W-0301", 40), ("W-0315", 60)])
    );
    // provenance: derived. A transfer changes no value: 100 at 100.00 = 10,000.00.
    let summary = ok(api.report(&ReportParams {
        kind: ReportKind::StockSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    assert_eq!(
        summary.totals.get(7),
        Some(&Cell::Amount(SignedAmount::dr(Paise::new(1_000_000))))
    );
}

#[test]
fn a_count_of_two_batches_of_one_item_counts_each_batch() {
    let (_dir, mut api) = company();
    let counted = |batch: BatchId, n: i64| InventoryLine {
        rate: Rate(Decimal::ZERO),
        amount: Paise::ZERO,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: Some(batch),
            qty: Qty(Decimal::from(n)),
            amount: Paise::ZERO,
        }],
        ..line(n, 0, LineRefs::default(), Vec::new())
    };
    ok(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::PhysicalStock,
        None,
        date!(2026 - 06 - 01),
        vec![counted(B1, 55), counted(B2, 40)],
    ))));
    // provenance: derived. Book W-0301 60, counted 55: a shortage of 5 out of W-0301. Book
    // W-0315 40, counted 40: no change. The item holds 95.
    assert_eq!(
        closing_by_batch(&api),
        rows(&[("Widget", 95), ("W-0301", 55), ("W-0315", 40)])
    );
}
