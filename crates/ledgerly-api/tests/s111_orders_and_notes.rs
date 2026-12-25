//! Round s111: an invoice line under a tracking number and an Order No., an invoice that bills part
//! of a note and more, the rate and value of pending orders, and a debit note against a receipt
//! note's tracking number.
//!
//! Sources, read 2026-12-25:
//! - the receipt note page (<https://help.tallysolutions.com/receipt-notes/>): recording an invoice
//!   against a receipt note, "the Tracking No. and Order No. will be auto-filled based on the
//!   receipt note and order number reference";
//! - the Sales Order Outstandings page (<https://help.tallysolutions.com/sales-order-outstandings/>):
//!   "The report displays quantity, rate and value of the pending orders";
//! - the average cost page
//!   (<https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>):
//!   its debit note of 11 April, 2 at 120.00 against No.1.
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

use ledgerly_api::{Api, ApiError, Command, CommandResult, OrderTerms, TrackingSide};
use ledgerly_core::{
    Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Scenario, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

/// `qty` Widgets for `paise` in all.
fn line(qty: i64, paise: i64, tracking: Option<&str>, order: Option<&str>) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: q(qty),
        unit: UNIT,
        rate: Rate(Decimal::new(paise, 2) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(paise),
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: q(qty),
            amount: Paise::new(paise),
        }],
        refs: LineRefs {
            tracking: tracking.map(str::to_owned),
            order: order.map(str::to_owned),
            ..LineRefs::default()
        },
    }
}

/// An order, a note or a rejection.
fn stock_voucher(id: u64, base: BaseVoucherKind, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    let sales = matches!(
        base,
        BaseVoucherKind::SalesOrder | BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionIn
    );
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("N/{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(if sales { KA_BUYER } else { SUPPLIER }),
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

/// Posts a sales or purchase invoice or a debit note with `lines`.
fn bill(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    lines: Vec<InventoryLine>,
) -> Result<Outcome<CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    let lines: Vec<InventoryLine> = lines
        .into_iter()
        .map(|l| InventoryLine {
            ledger: Some(ledger),
            ..l
        })
        .collect();
    draft.inventory_lines = lines.into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

/// A company with a rounding ledger that holds 100 Widgets bought on 1 May at 100.00.
fn stocked() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    rounding(&mut api);
    ok(bill(
        &mut api,
        1,
        BaseVoucherKind::Purchase,
        date!(2026 - 05 - 01),
        vec![line(100, 1_000_000, None, None)],
    ));
    (dir, api)
}

/// The ledger an invoice total's rounding to the rupee goes to.
fn rounding(api: &mut Api) {
    let mut round = s23_fixture::plain(
        LedgerId(40),
        "Round off",
        ledgerly_model::ReservedGroup::IndirectExpenses,
    );
    round.reserved = Some(ledgerly_model::ReservedLedger::InvoiceRounding);
    ok(api.execute(Command::CreateLedger(round)));
}

fn post(api: &mut Api, v: Voucher) {
    ok(api.execute(Command::PostVoucher(v)));
}

fn refusal(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

/// (Order No., ordered, done, pending) on 30 June.
fn orders(api: &Api, side: TrackingSide) -> Vec<(String, Qty, Qty, Qty)> {
    ok(api.order_outstanding(side, date!(2026 - 06 - 30)))
        .into_iter()
        .map(|r| (r.order, r.ordered, r.fulfilled, r.pending))
        .collect()
}

/// (tracking number, pending quantity) on 30 June.
fn bills_pending(api: &Api, side: TrackingSide) -> Vec<(String, Qty)> {
    ok(api.tracking_pending(side, date!(2026 - 06 - 30)))
        .into_iter()
        .map(|r| (r.tracking, r.pending))
        .collect()
}

/// The Widgets held on 30 June.
fn held(api: &Api) -> Qty {
    ok(api.stock_positions(date!(2026 - 06 - 30)))[0].qty
}

/// SO/1 for 10 Widgets at 150.00 on 1 June, and DN/1 delivering 4 of them on 5 June.
fn ordered_and_noted(api: &mut Api) {
    post(
        api,
        stock_voucher(
            2,
            BaseVoucherKind::SalesOrder,
            date!(2026 - 06 - 01),
            vec![line(10, 150_000, None, Some("SO/1"))],
        ),
    );
    post(
        api,
        stock_voucher(
            3,
            BaseVoucherKind::DeliveryNote,
            date!(2026 - 06 - 05),
            vec![line(4, 60_000, Some("DN/1"), Some("SO/1"))],
        ),
    );
}

#[test]
fn an_invoice_for_a_note_against_an_order_counts_the_goods_once() {
    let (_dir, mut api) = stocked();
    ordered_and_noted(&mut api);
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        vec![line(4, 60_000, Some("DN/1"), Some("SO/1"))],
    ));
    // provenance: derived. 10 ordered; the note delivered 4; the invoice bills those same 4 and
    // moves nothing: 4 done, 6 pending (not 8 done, 2 pending). 100 - 4 = 96 held, and nothing of
    // DN/1 is left to bill.
    assert_eq!(
        orders(&api, TrackingSide::Sales),
        vec![("SO/1".to_owned(), q(10), q(4), q(6))]
    );
    assert_eq!(held(&api), q(96));
    assert_eq!(bills_pending(&api, TrackingSide::Sales), Vec::new());
}

#[test]
fn an_invoice_may_bill_a_note_and_more_of_its_order() {
    let (_dir, mut api) = stocked();
    ordered_and_noted(&mut api);
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        vec![
            line(3, 45_000, Some("DN/1"), Some("SO/1")),
            line(2, 30_000, None, Some("SO/1")),
        ],
    ));
    // provenance: derived. Of the 5 billed, 3 are the note's and 2 move with the invoice: done
    // 4 (note) + 2 (invoice) = 6, pending 4; held 100 - 4 - 2 = 94; DN/1 has 4 - 3 = 1 to bill.
    assert_eq!(
        orders(&api, TrackingSide::Sales),
        vec![("SO/1".to_owned(), q(10), q(6), q(4))]
    );
    assert_eq!(held(&api), q(94));
    assert_eq!(
        bills_pending(&api, TrackingSide::Sales),
        vec![("DN/1".to_owned(), q(1))]
    );
}

#[test]
fn more_billed_under_both_numbers_than_the_note_moved_is_refused() {
    let (_dir, mut api) = stocked();
    ordered_and_noted(&mut api);
    // 4 delivered, 5 billed under both numbers: the fifth is neither delivered nor ordered goods
    // the note counted.
    let text = refusal(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        vec![line(5, 75_000, Some("DN/1"), Some("SO/1"))],
    ));
    assert!(text.contains("5 billed"), "{text}");
    assert!(text.contains("no tracking number"), "{text}");
}

#[test]
fn a_note_an_invoice_names_with_its_order_cannot_be_deleted() {
    let (_dir, mut api) = stocked();
    ordered_and_noted(&mut api);
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        vec![line(4, 60_000, Some("DN/1"), Some("SO/1"))],
    ));
    let text = refusal(api.execute(Command::DeleteVoucher(VoucherId(3))));
    assert!(text.contains("DN/1") && text.contains("SO/1"), "{text}");
}

#[test]
fn a_purchase_bill_for_a_receipt_note_against_an_order_counts_the_goods_once() {
    let (_dir, mut api) = stocked();
    post(
        &mut api,
        stock_voucher(
            2,
            BaseVoucherKind::PurchaseOrder,
            date!(2026 - 06 - 01),
            vec![line(20, 200_000, None, Some("PO/7"))],
        ),
    );
    post(
        &mut api,
        stock_voucher(
            3,
            BaseVoucherKind::ReceiptNote,
            date!(2026 - 06 - 03),
            vec![line(12, 120_000, Some("RN/1"), Some("PO/7"))],
        ),
    );
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 08),
        vec![line(12, 120_000, Some("RN/1"), Some("PO/7"))],
    ));
    // provenance: derived. 20 ordered, 12 received on the note and billed once: 8 pending; held
    // 100 + 12 = 112.
    assert_eq!(
        orders(&api, TrackingSide::Purchase),
        vec![("PO/7".to_owned(), q(20), q(12), q(8))]
    );
    assert_eq!(held(&api), q(112));
}

fn terms(api: &Api) -> Vec<OrderTerms> {
    ok(api.order_terms(TrackingSide::Sales, date!(2026 - 06 - 30)))
}

fn value(t: &OrderTerms) -> Result<Paise, String> {
    match &t.value {
        Outcome::Value(v) => Ok(*v),
        Outcome::Unsupported(u) => Err(u.reason.clone()),
    }
}

#[test]
fn a_pending_order_s_value_is_its_balance_at_the_order_s_rate() {
    let (_dir, mut api) = stocked();
    // provenance: derived. Order 5: 8 at 1,250.00 = 10,000.00, 3 of them delivered; order 6: 12 at
    // 640.00 = 7,680.00, none.
    for (id, number, qty, paise) in [(2, "5", 8, 1_000_000), (3, "6", 12, 768_000)] {
        post(
            &mut api,
            stock_voucher(
                id,
                BaseVoucherKind::SalesOrder,
                date!(2026 - 06 - 01),
                vec![line(qty, paise, None, Some(number))],
            ),
        );
    }
    post(
        &mut api,
        stock_voucher(
            4,
            BaseVoucherKind::DeliveryNote,
            date!(2026 - 06 - 05),
            vec![line(3, 375_000, None, Some("5"))],
        ),
    );
    let rows = terms(&api);
    let got: Vec<_> = rows
        .iter()
        .map(|t| (t.order.as_str(), t.rate, value(t)))
        .collect();
    // 5 left x 1,250.00 = 6,250.00 and 12 x 640.00 = 7,680.00.
    assert_eq!(
        got,
        vec![
            (
                "5",
                Some(Rate(Decimal::from(1_250))),
                Ok(Paise::new(625_000))
            ),
            (
                "6",
                Some(Rate(Decimal::from(640))),
                Ok(Paise::new(768_000))
            ),
        ]
    );
}

/// SO/1 for `ordered` Widgets with `delivered` of them delivered; the value of its row.
fn value_after(
    ordered: i64,
    rate: Decimal,
    discount: Option<i64>,
    amount: i64,
    delivered: i64,
) -> Result<Paise, String> {
    let (_dir, mut api) = stocked();
    let mut order = line(ordered, amount, None, Some("SO/1"));
    order.rate = Rate(rate);
    order.discount_percent = discount.map(|d| Rate(Decimal::from(d)));
    post(
        &mut api,
        stock_voucher(
            2,
            BaseVoucherKind::SalesOrder,
            date!(2026 - 06 - 01),
            vec![order],
        ),
    );
    if delivered > 0 {
        post(
            &mut api,
            stock_voucher(
                3,
                BaseVoucherKind::DeliveryNote,
                date!(2026 - 06 - 05),
                vec![line(delivered, delivered * 1_000, None, Some("SO/1"))],
            ),
        );
    }
    let rows = terms(&api);
    assert_eq!(rows.len(), 1);
    value(&rows[0])
}

#[test]
fn a_pending_value_finer_than_a_paisa_is_not_given() {
    // provenance: derived. 3 at 33.335 = 100.005, ordered as 100.01.
    let rate = Decimal::new(33_335, 3);
    // Nothing delivered: the whole order is pending, and its amount is the order's own, 100.01.
    assert_eq!(
        value_after(3, rate, None, 10_001, 0),
        Ok(Paise::new(10_001))
    );
    // 2 left: 2 x 33.335 = 66.67 exactly.
    assert_eq!(value_after(3, rate, None, 10_001, 1), Ok(Paise::new(6_667)));
    // 1 left: 33.335, half a paisa over 33.33; no page rounds it.
    let reason = value_after(3, rate, None, 10_001, 2).unwrap_err();
    assert!(reason.contains("finer than a paisa"), "{reason}");
}

#[test]
fn a_pending_value_takes_the_order_s_discount_off() {
    // provenance: derived. 10 at 20.00 less 5% = 190.00; 6 left: 6 x 20.00 x 0.95 = 114.00.
    assert_eq!(
        value_after(10, Decimal::from(20), Some(5), 19_000, 4),
        Ok(Paise::new(11_400))
    );
}

/// The Widget's closing quantity and value on the stock summary from 1 April to `to`.
fn closing_on(api: &Api, to: Date) -> (Cell, Cell) {
    let summary = ok(api.report(&ReportParams {
        kind: ReportKind::StockSummary,
        period: Period::new(date!(2026 - 04 - 01), to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    let row = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap();
    (row.cells[6].clone(), row.cells[7].clone())
}

/// The average cost page's entries but its debit note: RN/1 100 at 120.00 on 2 April; 50 billed at
/// 125.00 on 4 April; 15 sold on 5 April; 5 rejected out at 120.00 on 10 April; 47 billed at 135.00
/// on 24 April.
fn page_example(api: &mut Api) {
    rounding(api);
    post(
        api,
        stock_voucher(
            2,
            BaseVoucherKind::ReceiptNote,
            date!(2026 - 04 - 02),
            vec![line(100, 1_200_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 04),
        vec![line(50, 625_000, Some("RN/1"), None)],
    ));
    ok(bill(
        api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 04 - 05),
        vec![line(15, 225_000, None, None)],
    ));
    post(
        api,
        stock_voucher(
            5,
            BaseVoucherKind::RejectionOut,
            date!(2026 - 04 - 10),
            vec![line(5, 60_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        api,
        6,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 24),
        vec![line(47, 634_500, Some("RN/1"), None)],
    ));
}

#[test]
fn a_debit_note_against_the_tracking_number_moves_no_stock_and_settles_the_bills() {
    let (_dir, mut api) = company_file();
    page_example(&mut api);
    // provenance: derived. 100 - 5 = 95 kept, 50 + 47 = 97 billed: 2 billed beyond the goods.
    assert_eq!(
        bills_pending(&api, TrackingSide::Purchase),
        vec![("RN/1".to_owned(), q(-2))]
    );
    ok(bill(
        &mut api,
        7,
        BaseVoucherKind::DebitNote,
        date!(2026 - 04 - 11),
        vec![line(2, 24_000, Some("RN/1"), None)],
    ));
    // 97 - 2 = 95 billed: nothing pending.
    assert_eq!(bills_pending(&api, TrackingSide::Purchase), Vec::new());
    // The page's inward figures do not change on 11 April: 95 for 11,650.00, 80 left:
    // 80 x 11,650.00 / 95 = 9,810.526... = 9,810.53.
    let rupees = |paise| Cell::Amount(SignedAmount::dr(Paise::new(paise)));
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 11)),
        (Cell::Qty(q(80)), rupees(981_053))
    );
    // 24 April: 95 for 12,355.00; 80 x 12,355.00 / 95 = 10,404.210... = 10,404.21, the page's own
    // closing figure.
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 24)),
        (Cell::Qty(q(80)), rupees(1_040_421))
    );
}

#[test]
fn a_debit_note_beyond_the_page_s_example_is_refused() {
    let (_dir, mut api) = company_file();
    page_example(&mut api);
    let mut note = |qty, paise| {
        refusal(bill(
            &mut api,
            7,
            BaseVoucherKind::DebitNote,
            date!(2026 - 04 - 11),
            vec![line(qty, paise, Some("RN/1"), None)],
        ))
    };
    // 6 debited, 5 rejected out: the sixth has not gone back.
    let text = note(6, 72_000);
    assert!(text.contains("rejected out"), "{text}");
    // 130.00 where the receipt note has 120.00.
    let text = note(2, 26_000);
    assert!(text.contains("another rate"), "{text}");
}
