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
        number: Some(format!("N/{id}").into()),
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
    draft.inventory_lines = vec![line(qty, rupees, Some(ledger), refs)].into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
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

// Round s27: pre-closing a sales order. Source, read 2026-12-01: the pre-close page
// (<https://help.tallysolutions.com/pre-close-sales-order/>): a Pre-Close Quantity and a Reason
// for Pre-Close, entered on the order (a complete pre-close also asks the Closed on date), on a
// delivery note against it, or from the Sales Orders (Due Only) report; "The Nett Balance column
// will display the balance quantity". Re-opening removes the Pre-Close Quantity from the voucher
// that holds it. No page read covers a purchase order.

fn preclose(qty: i64, reason: &str, on: Option<Date>) -> ledgerly_model::Preclose {
    ledgerly_model::Preclose {
        qty: q(qty),
        reason: reason.to_owned(),
        on,
    }
}

/// SO/1 (10 Widgets) with `p` pre-closed on its line.
fn preclosed_order(id: u64, p: ledgerly_model::Preclose) -> Voucher {
    let mut v = sales_order(id);
    v.inventory_lines[0].refs.preclose = Some(p);
    v
}

/// Pending, pre-closed and the reasons of each row of the sales order outstandings.
fn balance(api: &ledgerly_api::Api, on: Date) -> Vec<(String, Qty, Qty, Qty, Vec<String>)> {
    ok(api.order_outstanding(TrackingSide::Sales, on))
        .into_iter()
        .map(|r| (r.order, r.fulfilled, r.preclosed, r.pending, r.reasons))
        .collect()
}

#[test]
fn a_quantity_preclosed_on_the_order_leaves_the_balance_pending() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, against("SO/1"))],
    ))));
    let altered = preclosed_order(
        2,
        preclose(2, "Customer reduced the order", Some(date!(2026 - 06 - 08))),
    );
    ok(api.execute(Command::AlterVoucher(altered)));
    // provenance: derived. 10 ordered, 4 delivered, 2 pre-closed on 8 June: the balance is
    // 10 - 4 - 2 = 4, with the reason.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 30)),
        vec![(
            "SO/1".to_owned(),
            q(4),
            q(2),
            q(4),
            vec!["Customer reduced the order".to_owned()]
        )]
    );
    // provenance: derived. On 7 June the pre-close (Closed on 8 June) is not yet counted:
    // 10 - 4 = 6 pending, nothing pre-closed.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 07)),
        vec![("SO/1".to_owned(), q(4), q(0), q(6), Vec::new())]
    );
    // Re-opening: the order altered back without its Pre-Close Quantity. provenance: derived.
    // 10 - 4 = 6 pending again.
    ok(api.execute(Command::AlterVoucher(sales_order(2))));
    assert_eq!(
        balance(&api, date!(2026 - 06 - 30)),
        vec![("SO/1".to_owned(), q(4), q(0), q(6), Vec::new())]
    );
}

#[test]
fn a_delivery_note_that_precloses_the_rest_clears_the_order() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    let mut refs = against("SO/1");
    refs.preclose = Some(preclose(6, "Rest not needed", None));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, refs)],
    ))));
    // provenance: derived. 4 delivered and 6 pre-closed on the note of 5 June: 10 - 4 - 6 = 0, so
    // the order leaves the list.
    assert_eq!(balance(&api, date!(2026 - 06 - 30)), Vec::new());
    // provenance: derived. On 4 June the note is not yet recorded: 10 pending.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 04)),
        vec![("SO/1".to_owned(), q(0), q(0), q(10), Vec::new())]
    );
    // The stock moved is only the 4 delivered. provenance: derived. 100 - 4 = 96.
    let held = ok(api.stock_positions(date!(2026 - 06 - 30)));
    assert_eq!(held[0].qty, q(96));
}

#[test]
fn a_preclose_above_the_pending_quantity_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, against("SO/1"))],
    ))));
    // 10 ordered, 4 delivered: 6 can be pre-closed, not 7.
    let text = refusal(api.execute(Command::AlterVoucher(preclosed_order(
        2,
        preclose(7, "Too many", Some(date!(2026 - 06 - 08))),
    ))));
    assert!(text.contains("pre-close"), "{text}");
    // With 6 pre-closed, a later delivery of 1 more would leave a negative balance.
    ok(api.execute(Command::AlterVoucher(preclosed_order(
        2,
        preclose(6, "Rest cancelled", Some(date!(2026 - 06 - 08))),
    ))));
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        4,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 10),
        vec![line(1, 150, None, against("SO/1"))],
    ))));
    assert!(text.contains("pre-close"), "{text}");
}

#[test]
fn a_preclose_needs_its_reason_quantity_and_closed_on_date() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(sales_order(2))));
    let cases = [
        (preclose(2, "  ", Some(date!(2026 - 06 - 08))), "reason"),
        (preclose(0, "Cut", Some(date!(2026 - 06 - 08))), "quantity"),
        (preclose(2, "Cut", None), "Closed on"),
        (preclose(2, "Cut", Some(date!(2026 - 05 - 31))), "Closed on"),
    ];
    for (p, word) in cases {
        let text = refusal(api.execute(Command::AlterVoucher(preclosed_order(2, p))));
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn a_purchase_order_line_takes_a_preclose() {
    // provenance: https://help.tallysolutions.com/purchase-orders/ (read 2026-12-01), section on
    // pre-closing: from the Purchase Order voucher, Pre-Close Quantity and Reason for Pre-Close in
    // Item Allocations, or Alt+W with Reason and Closed on.
    let (_dir, mut api) = stocked();
    let refs = LineRefs {
        order: Some("PO/7".to_owned()),
        preclose: Some(preclose(
            5,
            "Supplier out of stock",
            Some(date!(2026 - 06 - 04)),
        )),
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
    // provenance: derived. 20 ordered, 12 received, 5 pre-closed on 4 June: 20 - 12 - 5 = 3.
    let row = ok(api.order_outstanding(TrackingSide::Purchase, date!(2026 - 06 - 30)));
    let got: Vec<_> = row
        .into_iter()
        .map(|r| (r.order, r.fulfilled, r.preclosed, r.pending, r.reasons))
        .collect();
    assert_eq!(
        got,
        vec![(
            "PO/7".to_owned(),
            q(12),
            q(5),
            q(3),
            vec!["Supplier out of stock".to_owned()]
        )]
    );
    // 20 - 12 = 8 open, so a receipt of 4 more would leave 20 - 16 - 5 < 0: refused.
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        4,
        BaseVoucherKind::ReceiptNote,
        SUPPLIER,
        date!(2026 - 06 - 10),
        vec![line(4, 400, None, against("PO/7"))],
    ))));
    assert!(text.contains("pre-close"), "{text}");
}

#[test]
fn only_an_order_or_a_delivery_note_against_one_is_preclosed() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(stock_voucher(
        2,
        BaseVoucherKind::PurchaseOrder,
        SUPPLIER,
        date!(2026 - 06 - 01),
        vec![line(
            20,
            2_000,
            Some(PURCHASE),
            LineRefs {
                order: Some("PO/7".to_owned()),
                ..LineRefs::default()
            },
        )],
    ))));
    // A receipt note against the purchase order: the receipt note page
    // (https://help.tallysolutions.com/receipt-notes/, read 2026-12-01) and the purchase orders
    // page show no pre-close on it.
    let mut refs = against("PO/7");
    refs.preclose = Some(preclose(1, "Cut", None));
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::ReceiptNote,
        SUPPLIER,
        date!(2026 - 06 - 03),
        vec![line(12, 1_200, None, refs)],
    ))));
    assert!(text.contains("pre-close"), "{text}");
    // A delivery note line not against an order has nothing to pre-close.
    let refs = LineRefs {
        preclose: Some(preclose(1, "Cut", None)),
        ..LineRefs::default()
    };
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        4,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(1, 150, None, refs)],
    ))));
    assert!(text.contains("pre-close"), "{text}");
    // A rejection in: no order role at all.
    let refs = LineRefs {
        preclose: Some(preclose(1, "Cut", None)),
        ..LineRefs::default()
    };
    let text = refusal(api.execute(Command::PostVoucher(stock_voucher(
        5,
        BaseVoucherKind::RejectionIn,
        KA_BUYER,
        date!(2026 - 06 - 06),
        vec![line(1, 150, None, refs)],
    ))));
    assert!(text.contains("pre-close"), "{text}");
    // A sales invoice against the order: the page names only the order and the delivery note.
    ok(api.execute(Command::PostVoucher(sales_order(6))));
    let mut refs = against("SO/1");
    refs.preclose = Some(preclose(1, "Cut", None));
    let text = refusal(bill(
        &mut api,
        7,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 10),
        2,
        300,
        refs,
    ));
    assert!(text.contains("pre-close"), "{text}");
}

/// SO/1 as `sales_order`, with a second line of 3 more Widgets on Order No. SO/2.
fn two_line_order(id: u64) -> Voucher {
    let mut v = sales_order(id);
    let refs = LineRefs {
        order: Some("SO/2".to_owned()),
        due: Some(date!(2026 - 06 - 20)),
        ..LineRefs::default()
    };
    v.inventory_lines.push(line(3, 450, Some(SALES), refs));
    v
}

fn pick(order: &str, qty: i64, reason: &str) -> ledgerly_api::PrecloseRequest {
    ledgerly_api::PrecloseRequest {
        order: order.to_owned(),
        party: KA_BUYER,
        item: ITEM,
        qty: q(qty),
        reason: reason.to_owned(),
    }
}

#[test]
fn rows_preclosed_from_the_outstandings_are_kept_on_their_order() {
    // provenance: https://help.tallysolutions.com/pre-close-sales-order/ (read 2026-12-01): in
    // Sales Orders (Due Only), select orders with Space, Alt+W (Preclose Orders), enter the
    // Pre-Close Quantity and Reason for Pre-Close; "The Nett Balance column will display the
    // balance quantity". The report asks no date: the report's date is the Closed on date.
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(two_line_order(2))));
    let on = date!(2026 - 06 - 09);
    let done = ok(api.preclose_orders(
        TrackingSide::Sales,
        &[
            pick("SO/1", 4, "Season over"),
            pick("SO/2", 3, "Item withdrawn"),
        ],
        on,
    ));
    // Both rows are on one order voucher: one alteration.
    assert_eq!(done.len(), 1);
    // provenance: derived. SO/1: 10 - 0 - 4 = 6 left; SO/2: 3 - 0 - 3 = 0, so it leaves the list.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 30)),
        vec![(
            "SO/1".to_owned(),
            q(0),
            q(4),
            q(6),
            vec!["Season over".to_owned()]
        )]
    );
    // provenance: derived. On 8 June, before the Closed on date, nothing is pre-closed yet.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 08)),
        vec![
            ("SO/1".to_owned(), q(0), q(0), q(10), Vec::new()),
            ("SO/2".to_owned(), q(0), q(0), q(3), Vec::new()),
        ]
    );
    let stored = ok(api.books());
    let line = &stored.vouchers.get(&VoucherId(2)).unwrap().inventory_lines[0];
    assert_eq!(
        line.refs.preclose,
        Some(preclose(4, "Season over", Some(on)))
    );
}

#[test]
fn a_line_already_preclosed_or_an_unknown_row_is_refused_from_the_outstandings() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(two_line_order(2))));
    ok(api.preclose_orders(
        TrackingSide::Sales,
        &[pick("SO/1", 4, "Season over")],
        date!(2026 - 06 - 09),
    ));
    // A second pre-close on the same line would re-date the first: alter the order instead.
    let text = refusal_of(api.preclose_orders(
        TrackingSide::Sales,
        &[pick("SO/1", 1, "More")],
        date!(2026 - 06 - 10),
    ));
    assert!(text.contains("already"), "{text}");
    // No such order.
    let text = refusal_of(api.preclose_orders(
        TrackingSide::Sales,
        &[pick("SO/9", 1, "Cut")],
        date!(2026 - 06 - 10),
    ));
    assert!(text.contains("SO/9"), "{text}");
    // More than is pending: nothing of the request is saved, SO/2 included.
    let text = refusal_of(api.preclose_orders(
        TrackingSide::Sales,
        &[pick("SO/2", 1, "Cut"), pick("SO/2", 0, "Cut")],
        date!(2026 - 06 - 10),
    ));
    assert!(text.contains("pre-close"), "{text}");
    // provenance: derived. Unchanged: SO/1 10 - 4 = 6, SO/2 3.
    assert_eq!(
        balance(&api, date!(2026 - 06 - 30)),
        vec![
            (
                "SO/1".to_owned(),
                q(0),
                q(4),
                q(6),
                vec!["Season over".to_owned()]
            ),
            ("SO/2".to_owned(), q(0), q(0), q(3), Vec::new()),
        ]
    );
}

fn refusal_of<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn alt_w_on_the_order_precloses_every_line_s_balance() {
    // provenance: https://help.tallysolutions.com/pre-close-sales-order/ (read 2026-12-01): to
    // pre-close the order completely, open it, press Alt+W, enter the Reason and the Closed on
    // date.
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(two_line_order(2))));
    ok(api.execute(Command::PostVoucher(stock_voucher(
        3,
        BaseVoucherKind::DeliveryNote,
        KA_BUYER,
        date!(2026 - 06 - 05),
        vec![line(4, 600, None, against("SO/1"))],
    ))));
    ok(api.preclose_order_completely(VoucherId(2), "Customer closed", date!(2026 - 06 - 12)));
    // provenance: derived. SO/1: 10 - 4 = 6 pre-closed; SO/2: 3 pre-closed; both leave the list.
    assert_eq!(balance(&api, date!(2026 - 06 - 30)), Vec::new());
    let stored = ok(api.books());
    let lines = &stored.vouchers.get(&VoucherId(2)).unwrap().inventory_lines;
    assert_eq!(
        lines[0].refs.preclose,
        Some(preclose(6, "Customer closed", Some(date!(2026 - 06 - 12))))
    );
    assert_eq!(
        lines[1].refs.preclose,
        Some(preclose(3, "Customer closed", Some(date!(2026 - 06 - 12))))
    );
    // Nothing is left to pre-close now.
    let text =
        refusal_of(api.preclose_order_completely(VoucherId(2), "Again", date!(2026 - 06 - 13)));
    assert!(text.contains("nothing"), "{text}");
    // An invoice is not an order.
    let text =
        refusal_of(api.preclose_order_completely(VoucherId(1), "Cut", date!(2026 - 06 - 13)));
    assert!(text.contains("order"), "{text}");
}
