//! Round s111: a physical count on a date with other movements of the item, and a count above the
//! book quantity.
//!
//! Sources, read 2026-12-25:
//! - the Physical Stock Voucher page
//!   (<https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Inventory_Vouchers/PSV.htm>):
//!   "all transactions subsequent to the physical stock voucher will use the balance as mentioned
//!   in that voucher"; the count "will be displayed as Actual Stock in the Stock Summary from the
//!   date of entry of the Physical Stock";
//! - the Physical Stock Register page
//!   (<https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Inventory_Reports/Physical_Stock_Register.htm>):
//!   "the difference in stock is automatically added as inwards or outwards as the case may be";
//! - the stock valuation FAQ (<https://help.tallysolutions.com/stock-valuation-faq/>): "If only
//!   Quantity has to be updated in the books, record Physical Stock voucher", so a count sets no
//!   rate.
//!
//! Expected figures are derived by hand next to each one. All data is fictional.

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
    BaseVoucherKind, GodownAllocation, InventoryLine, JournalSide, LineRefs, OpeningStock,
    Scenario, StandardCost, StockItem, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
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

#[test]
fn a_count_after_the_day_s_sales_starts_from_the_book_with_them() {
    // provenance: derived. Book 70 at the start of 1 August; 10 sold that day before the count, so
    // the book is 60; 58 counted: a shortage of 2, and the day closes at 58.
    // Average cost: pool 100 for 10,800.00, 108.00 each; 58 x 108.00 = 6,264.00.
    // FIFO: 30 + 10 + 2 = 42 left the first 60, so 18 x 100.00 + 40 x 120.00 = 6,600.00.
    for (method, rupees) in [
        (ValuationMethod::AverageCost, 6_264),
        (ValuationMethod::Fifo, 6_600),
    ] {
        let (_dir, mut api) = trading(by(method));
        ok(trade(&mut api, 4, BaseVoucherKind::Sales, AUG_1, 10, 1_500));
        ok(count(&mut api, 5, AUG_1, 58));
        assert_eq!(closing(&api), worth(58, rupees), "{method:?}");
        assert_eq!(ok(api.stock_positions(AUG_1))[0].qty, q(58));
        // Altering the count compares it with the book without it: 60.
        let book = ok(api.book_for_count(AUG_1, Some(VoucherId(5))));
        assert_eq!(book[0].qty, q(60));
    }
}

#[test]
fn a_movement_the_next_day_comes_off_the_count() {
    // provenance: derived. As above, then 8 sold on 2 August: 58 - 8 = 50; 50 x 108.00 = 5,400.00.
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    ok(trade(&mut api, 4, BaseVoucherKind::Sales, AUG_1, 10, 1_500));
    ok(count(&mut api, 5, AUG_1, 58));
    ok(trade(
        &mut api,
        6,
        BaseVoucherKind::Sales,
        date!(2026 - 08 - 02),
        8,
        1_200,
    ));
    assert_eq!(closing(&api), worth(50, 5_400));
    // A second count a day later starts from 50: 49 counted is a shortage of 1.
    ok(count(&mut api, 7, date!(2026 - 08 - 03), 49));
    assert_eq!(closing(&api), worth(49, 5_292));
}

#[test]
fn a_count_posted_without_an_id_comes_after_the_day_s_entries() {
    // The app posts with id 0 and the engine gives the next one, so the sale of 10 is before it.
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    ok(trade(&mut api, 4, BaseVoucherKind::Sales, AUG_1, 10, 1_500));
    ok(count(&mut api, 0, AUG_1, 58));
    assert_eq!(closing(&api), worth(58, 6_264));
}

#[test]
fn a_movement_entered_after_the_count_on_its_date_is_refused() {
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    ok(count(&mut api, 4, AUG_1, 65));
    let text = refusal(trade(&mut api, 5, BaseVoucherKind::Sales, AUG_1, 10, 1_500));
    assert!(text.contains("PS/4"), "{text}");
    assert!(text.contains("entered after it"), "{text}");
    let text = refusal(count(&mut api, 5, AUG_1, 64));
    assert!(text.contains("another count"), "{text}");
    // 65 x 108.00 = 7,020.00, as the count left it.
    assert_eq!(closing(&api), worth(65, 7_020));
}

#[test]
fn an_excess_adds_goods_at_the_rate_last_purchase_cost_and_standard_cost_already_have() {
    // provenance: derived. Book 70, 75 counted: 5 more. Last purchase cost: 75 x 120.00 = 9,000.00.
    // Standard cost 110.00 from 1 April: 75 x 110.00 = 8,250.00.
    let standard = StockItem {
        standard_costs: vec![StandardCost {
            from: date!(2026 - 04 - 01),
            rate: Rate(Decimal::from(110)),
        }],
        ..by(ValuationMethod::StandardCost)
    };
    for (item, rupees) in [
        (by(ValuationMethod::LastPurchaseCost), 9_000),
        (standard, 8_250),
    ] {
        let (_dir, mut api) = trading(item);
        ok(count(&mut api, 4, AUG_1, 75));
        assert_eq!(closing(&api), worth(75, rupees));
        // Inwards 60 + 40 + 5 = 105, with no value: no page values the 5.
        let cells = summary(&api);
        assert_eq!(cells[2], Cell::Qty(q(105)));
        assert!(matches!(cells[3], Cell::Unsupported(_)), "{:?}", cells[3]);
    }
}

#[test]
fn the_goods_found_are_no_purchase() {
    // provenance: derived. After the count of 75, 10 bought at 130.00 on 1 September:
    // 85 x 130.00 = 11,050.00. Then 86 counted on 2 September: 86 x 130.00 = 11,180.00, since the
    // count, the later receipt, sets no rate.
    let (_dir, mut api) = trading(by(ValuationMethod::LastPurchaseCost));
    ok(count(&mut api, 4, AUG_1, 75));
    let purchase = BaseVoucherKind::Purchase;
    ok(trade(
        &mut api,
        5,
        purchase,
        date!(2026 - 09 - 01),
        10,
        1_300,
    ));
    assert_eq!(closing(&api), worth(85, 11_050));
    ok(count(&mut api, 6, date!(2026 - 09 - 02), 86));
    assert_eq!(closing(&api), worth(86, 11_180));
}

#[test]
fn an_excess_at_last_purchase_cost_needs_a_cost_in_the_books() {
    // provenance: derived. Opening 5 at 40.00, 7 counted: no purchase, so the opening stock's rate
    // holds: 7 x 40.00 = 280.00.
    let opened = StockItem {
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: q(5),
            rate: Rate(Decimal::from(40)),
        }],
        ..by(ValuationMethod::LastPurchaseCost)
    };
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(opened)));
    ok(count(&mut api, 1, AUG_1, 7));
    assert_eq!(closing(&api), worth(7, 280));
    // With neither, the 3 found have no rate at all.
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(by(
        ValuationMethod::LastPurchaseCost,
    ))));
    let text = refusal(count(&mut api, 1, AUG_1, 3));
    assert!(text.contains("nothing was purchased"), "{text}");
}

#[test]
fn an_item_with_goods_found_cannot_move_to_average_cost() {
    let (_dir, mut api) = trading(by(ValuationMethod::LastPurchaseCost));
    ok(count(&mut api, 4, AUG_1, 75));
    let text = refusal(api.execute(Command::AlterStockItem(by(ValuationMethod::AverageCost))));
    assert!(text.contains("excess over the book quantity 70"), "{text}");
}

#[test]
fn at_average_cost_the_goods_found_go_in_by_a_stock_journal_and_the_count_agrees() {
    // The refusal says how: a stock journal with a rate, then the count, on the same date.
    let (_dir, mut api) = trading(by(ValuationMethod::AverageCost));
    let text = refusal(count(&mut api, 4, AUG_1, 75));
    assert!(text.contains("stock journal"), "{text}");
    let mut found = line(5, 540, None);
    found.refs.side = Some(JournalSide::Destination);
    ok(api.execute(Command::PostVoucher(inventory(
        4,
        BaseVoucherKind::StockJournal,
        AUG_1,
        vec![found],
    ))));
    ok(count(&mut api, 5, AUG_1, 75));
    // provenance: derived. 5 at 108.00 = 540.00: pool 105 for 11,340.00, 108.00 each; book 75 = the
    // count; 75 x 108.00 = 8,100.00.
    assert_eq!(closing(&api), worth(75, 8_100));
}
