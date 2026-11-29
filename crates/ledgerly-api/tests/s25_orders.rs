//! Round s25: sales and purchase orders, the order outstandings, and notes and invoices against
//! an order.
//!
//! Sources, read 2026-11-29:
//! - the sales order page (<https://help.tallysolutions.com/sales-order-tally/>): the party, the
//!   Order No. (one per voucher, or one per stock item), each item with its Due on date, quantity
//!   and rate; "The Sales Order remains partially open until the remaining quantity is billed or
//!   otherwise closed".
//! - the delivery note page (<https://help.tallysolutions.com/delivery-note/>): a delivery note may
//!   be recorded against a sales order, selected under Order No(s); the line's Order No. is then
//!   prefilled, or set to Not Applicable.
//! - the Sales Order Outstandings page (<https://help.tallysolutions.com/sales-order-outstandings/>):
//!   it tracks the orders that are pending, cleared or due.
//!
//! An order moves no stock and no account (`stock_load`, `Effect::NoMovement`). The outstanding
//! is per order number, party and item: ordered less what notes and invoices against the order
//! moved. Expected figures are derived by hand next to each one. All data is fictional.
//!
//! Seen failing (round s25): every test failed to compile before `LineRefs::order`,
//! `Api::order_outstanding` and the checks existed. Then, by mutation, removing the posting and
//! deleting checks failed the six refusal tests.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{ApiError, Command, TrackingSide};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn line(qty: i64, rupees: i64, ledger: Option<LedgerId>, refs: LineRefs) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            amount: Paise::new(rupees * 100),
        }],
        refs,
    }
}

fn against(order: &str) -> LineRefs {
    LineRefs {
        order: Some(order.to_owned()),
        ..LineRefs::default()
    }
}

fn stock_voucher(
    id: u64,
    base: BaseVoucherKind,
    party: LedgerId,
    on: Date,
    lines: Vec<InventoryLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("N/{id}")),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: String::new(),
        ledger_lines: Vec::new(),
        inventory_lines: lines,
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
        price_level: None,
        forex: Vec::new(),
        additional_costs: Vec::new(),
    }
}

/// A sales order SO/1 to the Karnataka buyer on 1 June: 10 Widgets at 150.00, due 15 June.
fn sales_order(id: u64) -> Voucher {
    let refs = LineRefs {
        order: Some("SO/1".to_owned()),
        due: Some(date!(2026 - 06 - 15)),
        ..LineRefs::default()
    };
    stock_voucher(
        id,
        BaseVoucherKind::SalesOrder,
        KA_BUYER,
        date!(2026 - 06 - 01),
        vec![line(10, 1_500, Some(SALES), refs)],
    )
}

fn bill(
    api: &mut ledgerly_api::Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
    refs: LineRefs,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = vec![line(qty, rupees, Some(ledger), refs)];
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(built.stored);
    draft.number = Some(format!("V/{id}"));
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

/// A company with 100 Widgets bought on 1 May (no order).
fn stocked() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(bill(
        &mut api,
        1,
        BaseVoucherKind::Purchase,
        date!(2026 - 05 - 01),
        100,
        10_000,
        LineRefs::default(),
    ));
    (dir, api)
}

fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

fn rows(
    api: &ledgerly_api::Api,
    side: TrackingSide,
    on: Date,
) -> Vec<(String, LedgerId, Option<Date>, Qty, Qty, Qty)> {
    ok(api.order_outstanding(side, on))
        .into_iter()
        .map(|r| (r.order, r.party, r.due, r.ordered, r.fulfilled, r.pending))
        .collect()
}

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

#[test]
fn a_sales_order_is_outstanding_and_moves_no_stock() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    // provenance: derived. SO/1 ordered 10, nothing delivered or billed: 10 pending, due 15 June.
    assert_eq!(
        rows(&api, TrackingSide::Sales, date!(2026 - 06 - 30)),
        vec![(
            "SO/1".to_owned(),
            KA_BUYER,
            Some(date!(2026 - 06 - 15)),
            q(10),
            q(0),
            q(10)
        )]
    );
    // provenance: derived. Before the order's date it is not listed; the purchase side has none.
    assert_eq!(
        rows(&api, TrackingSide::Sales, date!(2026 - 05 - 31)),
        Vec::new()
    );
    assert_eq!(
        rows(&api, TrackingSide::Purchase, date!(2026 - 06 - 30)),
        Vec::new()
    );
    // provenance: derived. Stock held is still the 100 bought: the order moved nothing.
    let held = ok(api.stock_positions(date!(2026 - 06 - 30)));
    assert_eq!(held[0].qty, q(100));
}

#[test]
fn a_delivery_note_and_an_invoice_against_the_order_reduce_it() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, against("SO/1"))],
    ))));
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        3,
        450,
        against("SO/1"),
    ));
    // provenance: derived. 10 ordered; 4 delivered on N/3 and 3 billed on V/4 (an invoice with no
    // tracking number moves its own stock): 7 fulfilled, 3 pending.
    assert_eq!(
        rows(&api, TrackingSide::Sales, date!(2026 - 06 - 30)),
        vec![(
            "SO/1".to_owned(),
            KA_BUYER,
            Some(date!(2026 - 06 - 15)),
            q(10),
            q(7),
            q(3)
        )]
    );
    // provenance: derived. On 7 June only the delivery note is recorded: 4 fulfilled, 6 pending.
    let early = rows(&api, TrackingSide::Sales, date!(2026 - 06 - 07));
    assert_eq!((early[0].4, early[0].5), (q(4), q(6)));
}

#[test]
fn a_fully_delivered_order_leaves_the_list() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    ok(bill(
        &mut api,
        3,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        10,
        1_500,
        against("SO/1"),
    ));
    // provenance: derived. 10 ordered and 10 billed: nothing pending, so no row.
    assert_eq!(
        rows(&api, TrackingSide::Sales, date!(2026 - 06 - 30)),
        Vec::new()
    );
}

#[test]
fn a_purchase_order_and_a_receipt_note_against_it() {
    let (_dir, mut api) = stocked();
    let refs = LineRefs {
        order: Some("PO/7".to_owned()),
        due: None,
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(stock_voucher(
        2,
        BaseVoucherKind::PurchaseOrder,
        SUPPLIER,
        date!(2026 - 06 - 01),
        vec![line(20, 2_000, Some(PURCHASE), refs)],
    ))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::ReceiptNote,
        SUPPLIER,
        date!(2026 - 06 - 03),
        vec![line(12, 1_200, None, against("PO/7"))],
    ))));
    // provenance: derived. 20 ordered, 12 received: 8 pending; no Due on was given.
    assert_eq!(
        rows(&api, TrackingSide::Purchase, date!(2026 - 06 - 30)),
        vec![("PO/7".to_owned(), SUPPLIER, None, q(20), q(12), q(8))]
    );
}

#[test]
fn an_order_line_without_an_order_number_is_refused() {
    let (_dir, mut api) = stocked();
    let mut v = sales_order(2);
    v.inventory_lines[0].refs.order = None;
    let text = refusal(api.execute(Command::PostVoucher(v)));
    assert!(text.contains("Order No."), "{text}");
}

#[test]
fn an_order_number_used_by_another_order_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    let text = refusal(api.execute(Command::PostVoucher(sales_order(3))));
    assert!(text.contains("SO/1"), "{text}");
}

#[test]
fn a_note_against_an_unknown_order_or_another_party_s_order_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    let unknown = stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(1, 150, None, against("SO/9"))],
    );
    let text = refusal(api.execute(Command::PostVoucher(unknown)));
    assert!(text.contains("SO/9"), "{text}");
    let other = stock_voucher(
        3,
        BaseVoucherKind::ReceiptNote,
        SUPPLIER,
        date!(2026 - 06 - 05),
        vec![line(1, 150, None, against("SO/1"))],
    );
    let text = refusal(api.execute(Command::PostVoucher(other)));
    assert!(text.contains("SO/1"), "{text}");
}

#[test]
fn deleting_an_order_with_a_note_against_it_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, against("SO/1"))],
    ))));
    let text = refusal(api.execute(Command::DeleteVoucher(VoucherId(2))));
    assert!(text.contains("SO/1"), "{text}");
    assert!(api.books().is_ok());
}

#[test]
fn an_invoice_against_both_a_tracking_number_and_an_order_is_refused() {
    // The note under the tracking number moved the goods; whether the invoice's order number
    // counts them again is not on any page read.
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    let refs = LineRefs {
        tracking: Some("DN/1".to_owned()),
        order: Some("SO/1".to_owned()),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(
            4,
            600,
            None,
            LineRefs {
                tracking: Some("DN/1".to_owned()),
                ..LineRefs::default()
            },
        )],
    ))));
    let text = refusal(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        4,
        600,
        refs,
    ));
    assert!(text.contains("tracking number"), "{text}");
}

#[test]
fn a_due_date_on_a_line_that_is_not_an_order_is_refused() {
    let (_dir, mut api) = stocked();
    let refs = LineRefs {
        due: Some(date!(2026 - 06 - 15)),
        ..LineRefs::default()
    };
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        2,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(1, 150, None, refs)],
    ))));
    assert!(text.contains("Due on"), "{text}");
}
