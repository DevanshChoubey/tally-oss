//! Round s25: the physical stock voucher (Ctrl+F7).
//!
//! Sources, read 2026-11-29: the physical stock page (<https://help.tallysolutions.com/physical-stock/>):
//! the item, its godown and batch and the quantity counted, and "the inventory in your books is
//! adjusted to match the physical count"; the Physical Stock Register page
//! (<https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Inventory_Reports/Physical_Stock_Register.htm>):
//! "the difference in stock is automatically added as inwards or outwards as the case may be"; the
//! closing balance mismatch page
//! (<https://help.tallysolutions.com/docs/te9rel64/Creating_Masters/Inventory_Info/rectify_closing_bal_mismatch.htm>):
//! "The quantity in a physical stock voucher cannot be a negative value". No page gives the value
//! of an excess, so an excess is refused; a shortage is an outward, valued by the item's costing
//! method like any issue. All data is fictional.
//!
//! Seen failing (round s25): the posting refusals (excess, negative, backdated sale, deleted
//! purchase) failed because the voucher was stored and the books then did not load. The shortage
//! tests passed at their first run, as the store change (whose own tests were seen failing in
//! `ledgerly-store/tests/s5_stock_moves.rs`) came first.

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

fn physical(id: u64, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::PhysicalStock),
        number: Some(format!("PS/{id}").into()),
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

fn closing_value(api: &ledgerly_api::Api) -> Option<Cell> {
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .and_then(|r| r.cells.get(7).cloned())
}

/// A count of `n` Widgets in Main Location on `on`.
fn count(id: u64, on: Date, n: i64) -> Voucher {
    physical(
        id,
        on,
        vec![line(
            ITEM,
            n,
            n * 100,
            None,
            None,
            vec![alloc(MAIN, n, n * 100)],
        )],
    )
}

fn closing_qty(api: &ledgerly_api::Api) -> Option<Cell> {
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .and_then(|r| r.cells.get(6).cloned())
}

fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_count_below_the_book_takes_the_shortage_out_at_the_costing_method() {
    // provenance: derived. Book 70 (60 + 40 - 30); count 65 on 1 August: shortage 5, an outward.
    // Average cost (periodic, avg.rs): pool 100 for 10,800.00, rate 108.00; closing 65 x 108.00 =
    // 7,020.00. FIFO: the sale took 30 of the first purchase and the shortage takes 5 more, leaving
    // 25 x 100.00 + 40 x 120.00 = 7,300.00. Last purchase cost: 65 x 120.00 = 7,800.00.
    for (method, rupees) in [
        (ValuationMethod::AverageCost, 7_020),
        (ValuationMethod::Fifo, 7_300),
        (ValuationMethod::LastPurchaseCost, 7_800),
    ] {
        let (_dir, mut api) = trading(method);
        ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
        assert_eq!(closing_qty(&api), Some(qty(65)), "{method:?}");
        assert_eq!(closing_value(&api), Some(dr(rupees)), "{method:?}");
    }
}

#[test]
fn a_count_equal_to_the_book_changes_nothing() {
    // provenance: derived. Book 70, count 70: no difference; average cost closing 7,560.00 as
    // before (70 x 108.00).
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 70))));
    assert_eq!(closing_qty(&api), Some(qty(70)));
    assert_eq!(closing_value(&api), Some(dr(7_560)));
}

#[test]
fn an_excess_is_refused_at_posting_and_the_books_still_open() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let text = refusal(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 75))));
    assert!(text.contains("excess"), "{text}");
    assert!(api.books().is_ok());
    assert_eq!(closing_qty(&api), Some(qty(70)));
}

#[test]
fn a_negative_count_is_refused() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let mut v = count(4, date!(2026 - 08 - 01), 1);
    v.inventory_lines[0].qty = Qty(Decimal::from(-1));
    v.inventory_lines[0].godowns[0].qty = Qty(Decimal::from(-1));
    let text = refusal(api.execute(Command::PostVoucher(v)));
    assert!(text.contains("cannot be negative"), "{text}");
    assert!(api.books().is_ok());
}

#[test]
fn a_backdated_sale_that_would_make_a_count_an_excess_is_refused() {
    // Count 65 on 1 August (book 70, shortage 5). A sale of 10 on 15 July would make the book 60
    // at the count, and the count an excess of 5: refused, naming the count.
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
    let text = refusal(invoice_on(
        &mut api,
        5,
        BaseVoucherKind::Sales,
        date!(2026 - 07 - 15),
        10,
        1_500,
    ));
    assert!(text.contains("excess"), "{text}");
    assert!(text.contains("PS/4"), "{text}");
    assert!(api.books().is_ok());
}

#[test]
fn deleting_a_purchase_before_a_count_that_would_leave_an_excess_is_refused() {
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
    let text = refusal(api.execute(Command::DeleteVoucher(VoucherId(2))));
    assert!(text.contains("excess"), "{text}");
    assert!(api.books().is_ok());
}

#[test]
fn cancelling_a_purchase_before_a_count_that_would_leave_an_excess_is_refused() {
    // provenance: derived. s30: a change that touches no stock lines skips the count check;
    // cancelling a voucher that has them must still be checked. Cancelled, purchase 2 no longer
    // brings in its 40, so the count of 65 on 1 August is an excess over the book (60 - 30 = 30).
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
    let text = refusal(api.execute(Command::CancelVoucher(VoucherId(2))));
    assert!(text.contains("excess over the book quantity 30"), "{text}");
    assert!(api.books().is_ok());
    assert_eq!(closing_qty(&api), Some(qty(65)));
}

#[test]
fn altering_a_purchase_to_drop_its_items_before_a_count_is_refused() {
    // provenance: derived. s30: the altered voucher has no stock lines, but the saved one has, so
    // the count check runs. Without its 40 Widgets, purchase 2 leaves the book at 30 (60 - 30) on
    // 1 August, under the count of 65.
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
    let mut altered = ok(api.books()).vouchers.get(&VoucherId(2)).unwrap().clone();
    altered.inventory_lines.clear();
    let text = refusal(api.execute(Command::AlterVoucher(altered)));
    assert!(text.contains("excess over the book quantity 30"), "{text}");
    assert!(api.books().is_ok());
    assert_eq!(closing_qty(&api), Some(qty(65)));
}

#[test]
fn the_book_quantities_for_a_count_come_from_the_engine() {
    // provenance: derived. Before any count, on 1 August the Widget holds 60 + 40 - 30 = 70 in
    // Main Location and nothing in the Store Room (a held quantity of zero is not listed).
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let held = ok(api.stock_positions(date!(2026 - 08 - 01)));
    let rows: Vec<_> = held
        .iter()
        .map(|p| (p.item, p.godown, p.batch, p.qty))
        .collect();
    assert_eq!(rows, vec![(ITEM, MAIN, None, Qty(Decimal::from(70)))]);
    // provenance: derived. After a count of 65 on 1 August, the book on that day is the count.
    ok(api.execute(Command::PostVoucher(count(4, date!(2026 - 08 - 01), 65))));
    let held = ok(api.stock_positions(date!(2026 - 08 - 01)));
    let rows: Vec<_> = held.iter().map(|p| (p.item, p.godown, p.qty)).collect();
    assert_eq!(rows, vec![(ITEM, MAIN, Qty(Decimal::from(65)))]);
    // provenance: derived. The day before, the count has not happened: still 70.
    let held = ok(api.stock_positions(date!(2026 - 07 - 31)));
    assert_eq!(held[0].qty, Qty(Decimal::from(70)));
}

#[test]
fn an_unnumbered_count_s_refusal_names_the_voucher_once() {
    // A count posted as the app posts it, with no number yet: the refusal names "the physical
    // stock voucher", not "physical stock the physical stock voucher". Book 70, count 75.
    let (_dir, mut api) = trading(ValuationMethod::AverageCost);
    let mut v = count(4, date!(2026 - 08 - 01), 75);
    v.number = None;
    v.id = VoucherId(0);
    let text = refusal(api.execute(Command::PostVoucher(v)));
    assert!(
        text.contains("the physical stock voucher: the physical count 75 is an excess"),
        "{text}"
    );
    assert!(
        !text.contains("physical stock the physical stock"),
        "{text}"
    );
}
