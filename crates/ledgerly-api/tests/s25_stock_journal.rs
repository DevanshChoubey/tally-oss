//! Round s25: the stock journal.
//!
//! The product's stock journal page (<https://help.tallysolutions.com/stock-journal/>, read
//! 2026-11-29): a stock journal moves goods between godowns; the goods leave on the Source
//! (Consumption) side and arrive on the Destination (Production) side, and it "affect[s] only your
//! inventory", not the books of accounts. Its manufacturing FAQ
//! (<https://help.tallysolutions.com/inventory-and-manufacturing-faq/>, read 2026-11-29): a
//! transfer from one godown to another is the item and source godown on the Source side and "the
//! same item, quantity, and rate" on the Destination side; a raw material on the Source side and
//! finished products on the Destination side record consumption and production. The stock items
//! FAQ (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-11-29) adds stock "with
//! Quantity and Rate on the Destination (Production) side". All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{ApiError, Command};
use ledgerly_core::{
    Decimal, GodownId, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId,
    VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Godown, GodownAllocation, InventoryLine, JournalSide, LineRefs, Scenario,
    StockItem, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype, widget,
};
use time::Date;
use time::macros::date;

const STORE: GodownId = GodownId(2);
const GADGET: StockItemId = StockItemId(2);

fn alloc(godown: GodownId, qty: i64, rupees: i64) -> GodownAllocation {
    GodownAllocation {
        godown,
        batch: None,
        qty: Qty(Decimal::from(qty)),
        amount: Paise::new(rupees * 100),
    }
}

fn line(
    item: StockItemId,
    qty: i64,
    rupees: i64,
    ledger: Option<LedgerId>,
    side: Option<JournalSide>,
    godowns: Vec<GodownAllocation>,
) -> InventoryLine {
    InventoryLine {
        item,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger,
        godowns,
        refs: LineRefs {
            side,
            tracking: None,
            ..LineRefs::default()
        },
    }
}

/// One side of a stock journal: `qty` of `item` in `godown` for `rupees`.
fn side(
    item: StockItemId,
    side: JournalSide,
    godown: GodownId,
    qty: i64,
    rupees: i64,
) -> InventoryLine {
    line(
        item,
        qty,
        rupees,
        None,
        Some(side),
        vec![alloc(godown, qty, rupees)],
    )
}

fn invoice_on(
    api: &mut ledgerly_api::Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = vec![line(
        ITEM,
        qty,
        rupees,
        Some(ledger),
        None,
        vec![alloc(MAIN, qty, rupees)],
    )]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

fn stock_journal(id: u64, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::StockJournal),
        number: Some(format!("SJ/{id}").into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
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

fn report(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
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

/// A company with a Store Room and the Widget valued by `method`, holding: purchase 60 at 100.00
/// (6,000.00) on 1 May, purchase 40 at 120.00 (4,800.00) on 1 June, sale 30 on 1 July, all in Main
/// Location.
fn trading(method: ValuationMethod) -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateGodown(Godown {
        id: STORE,
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
    })));
    ok(api.execute(Command::AlterStockItem(StockItem {
        valuation: method,
        ..widget()
    })));
    let purchase = BaseVoucherKind::Purchase;
    ok(invoice_on(
        &mut api,
        1,
        purchase,
        date!(2026 - 05 - 01),
        60,
        6_000,
    ));
    ok(invoice_on(
        &mut api,
        2,
        purchase,
        date!(2026 - 06 - 01),
        40,
        4_800,
    ));
    let sales = BaseVoucherKind::Sales;
    ok(invoice_on(
        &mut api,
        3,
        sales,
        date!(2026 - 07 - 01),
        30,
        4_500,
    ));
    (dir, api)
}

/// The transfer of 40 Widgets from Main Location to the Store Room on 1 August at 100.00 each: the
/// same item, quantity and rate on both sides.
fn transfer() -> Voucher {
    stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 40, 4_000),
            side(ITEM, JournalSide::Destination, STORE, 40, 4_000),
        ],
    )
}

fn closing_value(api: &ledgerly_api::Api) -> Option<Cell> {
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .and_then(|r| r.cells.get(7).cloned())
}

#[test]
fn a_transfer_between_godowns_moves_the_quantity_and_keeps_the_value() {
    // provenance: derived. Average cost (periodic, avg.rs): pool 60 + 40 = 100 for 6,000.00 +
    // 4,800.00 = 10,800.00, rate 108.00; closing 100 - 30 = 70 x 108.00 = 7,560.00. FIFO: the sale
    // takes 30 of the first purchase, leaving 30 x 100.00 + 40 x 120.00 = 7,800.00. Last purchase
    // cost: 70 x 120.00 (the 1 June purchase) = 8,400.00. A transfer keeps the quantity and changes
    // the location (stock journal page), so the item's closing value is the same with it.
    for (method, rupees) in [
        (ValuationMethod::AverageCost, 7_560),
        (ValuationMethod::Fifo, 7_800),
        (ValuationMethod::LastPurchaseCost, 8_400),
    ] {
        let (_dir, mut api) = trading(method);
        assert_eq!(closing_value(&api), Some(dr(rupees)), "{method:?} before");
        ok(api.execute(Command::PostVoucher(transfer())));
        assert_eq!(closing_value(&api), Some(dr(rupees)), "{method:?} after");
    }
}

#[test]
fn the_godown_summary_shows_the_transferred_stock() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(transfer())));
    // provenance: derived. Main Location: 60 + 40 in, 30 sold and 40 sent = 70 out, 30 left. Store
    // Room: 40 in, 40 left. The item: 70.
    let godowns = ok(api.report(&report(ReportKind::GodownSummary)));
    let rows: Vec<(&str, Option<&Cell>)> = godowns
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.cells.get(6)))
        .collect();
    assert!(
        rows.contains(&("Main Location", Some(&qty(30)))),
        "{rows:?}"
    );
    assert!(rows.contains(&("Store Room", Some(&qty(40)))), "{rows:?}");
}

#[test]
fn a_transfer_changes_no_account() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let before = ok(api.report(&report(ReportKind::TrialBalance)));
    ok(api.execute(Command::PostVoucher(transfer())));
    // provenance: derived. The stock journal page: a transfer affects "only your inventory and
    // [does] not affect your books of accounts", so the trial balance is unchanged.
    assert_eq!(ok(api.report(&report(ReportKind::TrialBalance))), before);
}

fn gadget() -> StockItem {
    StockItem {
        id: GADGET,
        name: "Gadget".to_owned(),
        ..widget()
    }
}

#[test]
fn consumption_and_production_value_the_finished_goods_at_their_amount() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(gadget())));
    // 20 Widgets consumed in Main Location make 5 Gadgets in the Store Room at 450.00 (2,250.00).
    ok(api.execute(Command::PostVoucher(stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 20, 2_000),
            side(GADGET, JournalSide::Destination, STORE, 5, 2_250),
        ],
    ))));
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let closing = |name: &str| {
        summary
            .rows
            .iter()
            .find(|r| r.depth == 0 && r.label == name)
            .map(|r| (r.cells.get(6).cloned(), r.cells.get(7).cloned()))
    };
    // provenance: derived. Widget: average cost pool 100 for 10,800.00 (rate 108.00); 30 sold and
    // 20 consumed leave 50 x 108.00 = 5,400.00. Gadget: the Destination line adds 5 at its amount,
    // 2,250.00, the only inward of the item (stock items FAQ: stock "with Quantity and Rate on the
    // Destination (Production) side").
    assert_eq!(closing("Widget"), Some((Some(qty(50)), Some(dr(5_400)))));
    assert_eq!(closing("Gadget"), Some((Some(qty(5)), Some(dr(2_250)))));
}

/// The reason text of a refused command.
fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn production_under_last_purchase_cost_is_refused() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(StockItem {
        valuation: ValuationMethod::LastPurchaseCost,
        ..gadget()
    })));
    // provenance: derived. No page says whether a production line sets an item's last purchase
    // cost, so the journal is refused rather than leave the closing stock without a figure.
    let reason = refusal(api.execute(Command::PostVoucher(stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 20, 2_000),
            side(GADGET, JournalSide::Destination, STORE, 5, 2_250),
        ],
    ))));
    assert!(reason.contains("Gadget"), "{reason}");
    assert!(reason.contains("last purchase cost"), "{reason}");
    // Nothing was posted: the closing value is the trading value, 7,560.00.
    assert_eq!(closing_value(&api), Some(dr(7_560)));
}

#[test]
fn an_item_produced_by_a_stock_journal_cannot_move_to_last_purchase_cost() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(gadget())));
    ok(api.execute(Command::PostVoucher(stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 20, 2_000),
            side(GADGET, JournalSide::Destination, STORE, 5, 2_250),
        ],
    ))));
    // provenance: derived. The same rule as a production journal posted under last purchase
    // cost: no page says whether production sets that cost, so the change is refused and the
    // closing stock keeps a figure.
    let reason = refusal(api.execute(Command::AlterStockItem(StockItem {
        valuation: ValuationMethod::LastPurchaseCost,
        ..gadget()
    })));
    assert!(reason.contains("Gadget"), "{reason}");
    assert!(reason.contains("last purchase cost"), "{reason}");
    assert!(reason.contains("stock journal SJ/4"), "{reason}");
    // provenance: derived, as in consumption_and_production_value_the_finished_goods_at_their_amount.
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let gadget_value = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Gadget")
        .and_then(|r| r.cells.get(7).cloned());
    assert_eq!(gadget_value, Some(dr(2_250)));
}

#[test]
fn a_transfer_that_loses_quantity_is_refused() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    // provenance: derived. 40 leave Main Location and 38 arrive: the stock journal page records
    // the difference as a stock discrepancy, and no page gives its value.
    let reason = refusal(api.execute(Command::PostVoucher(stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 40, 4_000),
            side(ITEM, JournalSide::Destination, STORE, 38, 3_800),
        ],
    ))));
    assert!(reason.contains("Widget"), "{reason}");
    assert!(reason.contains("stock discrepancy"), "{reason}");
}

#[test]
fn a_transfer_at_another_amount_or_production_at_no_value_is_refused() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(gadget())));
    // provenance: derived. 40 at 4,000.00 out and 40 at 4,400.00 in: no page says how a transfer
    // at a different rate changes the value. 5 Gadgets produced for 0.00: the stock items FAQ adds
    // stock at no value only with "Allow zero-valued transactions" on.
    let reason = refusal(api.execute(Command::PostVoucher(stock_journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 40, 4_000),
            side(ITEM, JournalSide::Destination, STORE, 40, 4_400),
        ],
    ))));
    assert!(reason.contains("different amount on each side"), "{reason}");
    let reason = refusal(api.execute(Command::PostVoucher(stock_journal(
        5,
        date!(2026 - 08 - 01),
        vec![
            side(ITEM, JournalSide::Source, MAIN, 20, 2_000),
            line(
                GADGET,
                5,
                0,
                None,
                Some(JournalSide::Destination),
                vec![alloc(STORE, 5, 0)],
            ),
        ],
    ))));
    assert!(reason.contains("no value"), "{reason}");
}

#[test]
fn every_stock_journal_line_has_a_side_and_no_other_line_does() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    // provenance: derived. Each stock journal line is on the Source or the Destination side
    // (stock journal page); a line of any other voucher has neither.
    let mut no_side = transfer();
    no_side.inventory_lines[1].refs.side = None;
    let reason = refusal(api.execute(Command::PostVoucher(no_side)));
    assert!(
        reason.contains("inventory line 2") && reason.contains("Source or the Destination side"),
        "{reason}"
    );
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = vec![line(
        ITEM,
        1,
        100,
        Some(PURCHASE),
        Some(JournalSide::Destination),
        vec![alloc(MAIN, 1, 100)],
    )]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/10".to_owned().into());
    draft.id = VoucherId(10);
    let reason = refusal(api.execute(Command::PostVoucher(draft)));
    assert!(
        reason.contains("only a stock journal line has a Source or Destination side"),
        "{reason}"
    );
}

#[test]
fn a_stock_journal_with_no_number_takes_the_next_in_its_series() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let mut journal = transfer();
    journal.number = None;
    ok(api.execute(Command::PostVoucher(journal)));
    // provenance: derived. The seeded Stock Journal type numbers automatically from 1 (the first
    // voucher of the type), as every seeded type does.
    let day_book = ok(api.report(&report(ReportKind::DayBook)));
    let row = day_book
        .rows
        .iter()
        .find(|r| r.cells.get(1) == Some(&Cell::Text("Stock Journal".to_owned())))
        .unwrap();
    assert_eq!(row.cells.get(2), Some(&Cell::Text("1".to_owned())));
}

#[test]
fn a_transfer_keeps_the_inwards_and_outwards_values_of_the_period() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(transfer())));
    // provenance: derived. Inwards: the two purchases, 6,000.00 + 4,800.00 = 10,800.00. Outwards
    // (cost consumed, stock summary docs): opening 0 + inwards 10,800.00 - closing 7,560.00 =
    // 3,240.00. The transfer is no purchase and no consumption, so it is in neither.
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let widget = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap();
    assert_eq!(widget.cells.get(3), Some(&dr(10_800)));
    assert_eq!(widget.cells.get(5), Some(&dr(3_240)));
    // provenance: derived. Item quantities: inwards 60 + 40 = 100, outwards 30 (the transfer moves
    // the item between godowns). The Store Room row shows the 40 it received, and no inwards
    // value: what it received is a transfer, not a purchase.
    assert_eq!(widget.cells.get(2), Some(&qty(100)));
    assert_eq!(widget.cells.get(4), Some(&qty(30)));
    let store = summary
        .rows
        .iter()
        .find(|r| r.depth == 1 && r.label == "Store Room")
        .unwrap();
    assert_eq!(store.cells.get(2), Some(&qty(40)));
    assert!(matches!(store.cells.get(3), Some(Cell::Unsupported(_))));
}

#[test]
fn a_batch_moved_to_another_godown_keeps_its_quantity_and_the_item_its_value() {
    use ledgerly_core::BatchId;
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::CreateStockItem(StockItem {
        batches_enabled: true,
        ..gadget()
    })));
    ok(api.execute(Command::CreateBatch(ledgerly_model::Batch {
        id: BatchId(1),
        item: GADGET,
        name: "G-0801".to_owned(),
        mfg: None,
        expiry: None,
    })));
    // 10 Gadgets of batch G-0801 come in on a purchase dated 2 August at 100.00 (1,000.00), and
    // the same 10 move from Main Location to the Store Room on 3 August.
    let batched = |godown: GodownId| GodownAllocation {
        batch: Some(BatchId(1)),
        ..alloc(godown, 10, 1_000)
    };
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = vec![line(
        GADGET,
        10,
        1_000,
        Some(PURCHASE),
        None,
        vec![batched(MAIN)],
    )]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/5".to_owned().into());
    draft.date = date!(2026 - 08 - 02);
    draft.id = VoucherId(5);
    ok(api.execute(Command::PostVoucher(draft)));
    let moved = |side: JournalSide, godown: GodownId| {
        line(GADGET, 10, 1_000, None, Some(side), vec![batched(godown)])
    };
    ok(api.execute(Command::PostVoucher(stock_journal(
        6,
        date!(2026 - 08 - 03),
        vec![
            moved(JournalSide::Source, MAIN),
            moved(JournalSide::Destination, STORE),
        ],
    ))));
    // provenance: derived. Average cost: one purchase of 10 for 1,000.00; the transfer keeps
    // both, so the Gadget closes at 10 worth 1,000.00. Its batch G-0801 holds the 10, now in the
    // Store Room: in 10 + 10, out 10, closing 10.
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let gadget_row = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Gadget")
        .unwrap();
    assert_eq!(gadget_row.cells.get(6), Some(&qty(10)));
    assert_eq!(gadget_row.cells.get(7), Some(&dr(1_000)));
    let batch_summary = ok(api.report(&report(ReportKind::BatchSummary)));
    let batch = batch_summary
        .rows
        .iter()
        .find(|r| r.label == "G-0801")
        .unwrap();
    assert_eq!(batch.cells.get(6), Some(&qty(10)));
}

#[test]
fn the_day_book_lists_the_stock_journal() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(transfer())));
    // provenance: derived. Every voucher of the period is in the Day Book; a stock journal has no
    // ledger line, so it carries no amount.
    let day_book = ok(api.report(&report(ReportKind::DayBook)));
    let row = day_book.rows.iter().find(|r| {
        r.cells
            .iter()
            .any(|c| matches!(c, Cell::Text(t) if t == "SJ/4"))
    });
    let row = row.unwrap();
    assert_eq!(
        row.cells.get(1),
        Some(&Cell::Text("Stock Journal".to_owned()))
    );
    assert!(matches!(row.cells.get(3), Some(Cell::Unsupported(_))));
}
