//! Round s111 review: physical counts when the vouchers of their day are altered, and the columns of the
//! Stock Valuation Methods with goods a count found.
//!
//! provenance: derived, by hand beside each case, from the rules cited in `ledgerly_store::stock_load`
//! (the date closes at the count) and `ledgerly_stock::journal` (an excess has no value at average cost
//! and FIFO). All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CommandResult};
use ledgerly_core::{
    Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Scenario, StockItem,
    ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype, widget,
};
use time::Date;
use time::macros::date;

const AUG_1: Date = date!(2026 - 08 - 01);

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

fn line(qty: i64, rupees: i64, ledger: Option<LedgerId>) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: q(qty),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: q(qty),
            amount: Paise::new(rupees * 100),
        }],
        refs: LineRefs::default(),
    }
}

/// A sale to the buyer or a purchase from the supplier.
fn trade(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
) -> Result<Outcome<CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = vec![line(qty, rupees, Some(ledger))].into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

fn inventory(id: u64, base: BaseVoucherKind, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("PS/{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: lines.into(),
        gst: None,
        tally: None,
    }
}

/// Posts a count of `n` Widgets in Main Location.
fn count(api: &mut Api, id: u64, on: Date, n: i64) -> Result<Outcome<CommandResult>, ApiError> {
    api.execute(Command::PostVoucher(inventory(
        id,
        BaseVoucherKind::PhysicalStock,
        on,
        vec![line(n, n * 100, None)],
    )))
}

fn refusal(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

/// The Widget by `method`: 60 bought at 100.00 on 1 May, 40 at 120.00 on 1 June, 30 sold on 1 July.
/// Book on 1 August: 70.
fn trading(item: StockItem) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(item)));
    let (purchase, sales) = (BaseVoucherKind::Purchase, BaseVoucherKind::Sales);
    ok(trade(
        &mut api,
        1,
        purchase,
        date!(2026 - 05 - 01),
        60,
        6_000,
    ));
    ok(trade(
        &mut api,
        2,
        purchase,
        date!(2026 - 06 - 01),
        40,
        4_800,
    ));
    ok(trade(&mut api, 3, sales, date!(2026 - 07 - 01), 30, 4_500));
    (dir, api)
}

fn by(method: ValuationMethod) -> StockItem {
    StockItem {
        valuation: method,
        ..widget()
    }
}

/// The Widget's cells on the year's stock summary.
fn summary(api: &Api) -> Vec<Cell> {
    let report = ok(api.report(&ReportParams {
        kind: ReportKind::StockSummary,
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
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap()
        .cells
        .clone()
}

/// The closing quantity and value.
fn closing(api: &Api) -> (Cell, Cell) {
    let cells = summary(api);
    (cells[6].clone(), cells[7].clone())
}

fn worth(qty: i64, rupees: i64) -> (Cell, Cell) {
    (
        Cell::Qty(q(qty)),
        Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100))),
    )
}

/// The voucher `id` as stored, dated `on`.
fn redated(api: &Api, id: u64, on: Date) -> Command {
    let mut v = ok(api.books())
        .vouchers
        .get(&VoucherId(id))
        .unwrap()
        .clone();
    v.date = on;
    Command::AlterVoucher(v)
}

#[test]
fn a_voucher_altered_into_the_day_of_a_count_leaves_the_day_at_the_count() {
    // derived: 100 bought, 30 sold on 1 July (no. 3), 65 counted on 1 August (no. 4). The sale moved to
    // 1 August was entered before the count: the book is 100 - 30 = 70 still, 5 short, and the day
    // closes at 65. 65 x 108.00 = 7,020.00.
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    ok(count(&mut api, 4, AUG_1, 65));
    let change = redated(&api, 3, AUG_1);
    ok(api.execute(change));
    assert_eq!(closing(&api), worth(65, 7_020));
    // Moved past the count it comes off it: 65 - 30 = 35 at the end, x 108.00 = 3,780.00.
    let change = redated(&api, 3, date!(2026 - 08 - 02));
    ok(api.execute(change));
    assert_eq!(closing(&api), worth(35, 3_780));
    // Deleting it leaves the count.
    ok(api.execute(Command::CancelVoucher(VoucherId(3))));
    assert_eq!(closing(&api), worth(65, 7_020));
}

#[test]
fn a_voucher_entered_after_a_count_cannot_be_moved_into_its_day() {
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    ok(count(&mut api, 4, AUG_1, 65));
    let sales = BaseVoucherKind::Sales;
    ok(trade(&mut api, 5, sales, date!(2026 - 08 - 02), 10, 1_500));
    let change = redated(&api, 5, AUG_1);
    assert!(refusal(api.execute(change)).contains("entered after it"));
    // Nor the count into the day of a later entry.
    let change = redated(&api, 4, date!(2026 - 08 - 02));
    assert!(refusal(api.execute(change)).contains("entered after it"));
    // 65 - 10 = 55; x 108.00 = 5,940.00.
    assert_eq!(closing(&api), worth(55, 5_940));
}

#[test]
fn the_method_columns_give_goods_found_no_value_at_average_cost_or_fifo() {
    // derived: 70 in the book, 75 counted, the item at last purchase cost: 75 x 120.00 = 9,000.00. No
    // page values the 5 at average cost or FIFO, so those columns have no figure for the item.
    let (_dir, mut api) = trading(by(ValuationMethod::LastPurchaseCost));
    ok(count(&mut api, 4, AUG_1, 75));
    let report = ok(api.report(&ReportParams {
        kind: ReportKind::StockSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::ValuationMethods,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    let cells = &report
        .rows
        .iter()
        .find(|r| r.label == "Widget")
        .unwrap()
        .cells;
    // The columns: 9 FIFO, 10 Average Cost, 11 Last Purchase Cost (`s106_stock_summary_methods`).
    assert!(matches!(cells[9], Cell::Unsupported(_)), "{:?}", cells[9]);
    assert!(matches!(cells[10], Cell::Unsupported(_)), "{:?}", cells[10]);
    assert_eq!(cells[11], worth(75, 9_000).1);
    assert_eq!(cells[7], worth(75, 9_000).1);
    // A total with a row that has no figure has none either.
    assert!(matches!(report.totals[9], Cell::Unsupported(_)));
}
