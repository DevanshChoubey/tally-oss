//! Round s25: `ledgerly stock held` prints the stock held per godown and batch on a date; `ledgerly
//! stock pending` prints the bills pending list of delivery and receipt
//! notes (tracking numbers not yet fully billed), from the API's `tracking_pending`.
//!
//! Sources, read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and the receipt note page (<https://help.tallysolutions.com/receipt-note/>): an invoice selects
//! the note's tracking number; a partly billed note stays pending. Expected figures are derived by
//! hand next to each one. All data is fictional.
//!
//! Seen failing (round s25): the two pending tests failed before the `stock` command existed (exit
//! 2, unknown subcommand); the held test failed before `stock held` existed (unrecognized
//! subcommand); the orders test failed before `stock orders` existed (unrecognized subcommand).
//! `stock orders` sources: the sales order page (<https://help.tallysolutions.com/sales-order-tally/>,
//! read 2026-11-29): an order stays open until its quantity is billed. `stock held` sources: the physical stock page
//! (<https://help.tallysolutions.com/physical-stock/>, read 2026-11-29): a count is entered per
//! item, godown and batch.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::collections::BTreeMap;
use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::{Decimal, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn line(qty: i64, rupees: i64, tracking: &str) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            amount: Paise::new(rupees * 100),
        }],
        refs: LineRefs {
            side: None,
            tracking: Some(tracking.to_owned()),
            ..LineRefs::default()
        },
    }
}

fn note(
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
    tracking: &str,
) -> Voucher {
    let party = if matches!(
        base,
        BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionIn
    ) {
        KA_BUYER
    } else {
        SUPPLIER
    };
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
        inventory_lines: vec![line(qty, rupees, tracking)].into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// A company with 100 Widgets bought on 1 May, 10 delivered on DN/1 (1 June) and 12 received on
/// RN/1 (2 June).
fn company() -> (tempfile::TempDir, String) {
    let (dir, mut api) = company_file();
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let mut bought = line(100, 10_000, "-");
    bought.refs.tracking = None;
    bought.ledger = Some(PURCHASE);
    draft.inventory_lines = vec![bought].into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/1".to_owned().into());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        "DN/1",
    ))));
    ok(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 02),
        12,
        1_200,
        "RN/1",
    ))));
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    drop(api);
    (dir, file)
}

#[test]
fn the_sales_side_lists_the_delivery_note_not_yet_billed() {
    let (_dir, file) = company();
    let text = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "sales",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. DN/1 delivered 10 Widgets to Ka Buyer on 1 June and nothing is
    // billed: noted 10, billed 0, pending 10.
    assert_eq!(
        text,
        "side\tsales\n\
         as on\t2026-06-30\n\
         tracking\tparty\titem\tfirst date\tnoted\tbilled\tpending\n\
         DN/1\tKa Buyer\tWidget\t2026-06-01\t10\t0\t10\n"
    );
}

#[test]
fn the_purchase_side_lists_the_receipt_note_and_the_date_limits_it() {
    let (_dir, file) = company();
    let text = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "purchase",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. RN/1 received 12 Widgets from the Supplier on 2 June, none billed.
    assert!(
        text.ends_with("RN/1\tSupplier\tWidget\t2026-06-02\t12\t0\t12\n"),
        "{text}"
    );
    let before = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "purchase",
        "--on",
        "2026-06-01",
    ]));
    // provenance: derived. On 1 June RN/1 is not yet recorded, so no row follows the header.
    assert!(
        before.ends_with("tracking\tparty\titem\tfirst date\tnoted\tbilled\tpending\n"),
        "{before}"
    );
}

#[test]
fn stock_held_lists_the_book_quantity_per_godown_for_a_count() {
    let (_dir, file) = company();
    let text = stdout(&ledgerly(&["stock", "held", &file, "--on", "2026-06-30"]));
    // provenance: derived. 100 bought on 1 May, 10 out on DN/1, 12 in on RN/1, all in Main
    // Location (MAIN): 100 - 10 + 12 = 102 held on 30 June; no batches.
    assert_eq!(
        text,
        "as on\t2026-06-30\n\
         item\tgodown\tbatch\tbook\n\
         Widget\tMain Location\t\t102\n"
    );
}

#[test]
fn stock_orders_lists_the_order_outstanding() {
    let (dir, file) = company();
    let mut api = ledgerly_api::Api::open(std::path::Path::new(&file)).unwrap();
    let mut order = note(
        4,
        BaseVoucherKind::SalesOrder,
        date!(2026 - 06 - 03),
        8,
        1_200,
        "-",
    );
    order.party = Some(KA_BUYER);
    order.inventory_lines[0].refs = LineRefs {
        order: Some("SO/1".to_owned()),
        due: Some(date!(2026 - 06 - 20)),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(order)));
    drop(api);
    let text = stdout(&ledgerly(&[
        "stock",
        "orders",
        &file,
        "--side",
        "sales",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. SO/1 to Ka Buyer on 3 June orders 8 Widgets due 20 June; nothing is
    // delivered or billed against it: 8 pending.
    assert_eq!(
        text,
        "side\tsales\n\
         as on\t2026-06-30\n\
         order\tparty\titem\tdate\tdue on\tordered\tdone\tpending\tpre-closed\treason\n\
         SO/1\tKa Buyer\tWidget\t2026-06-03\t2026-06-20\t8\t0\t8\t0\t\n"
    );
    drop(dir);
}

/// `stock preclose` sources: <https://help.tallysolutions.com/pre-close-sales-order/> (read
/// 2026-12-01): in Sales Orders (Due Only), Alt+W pre-closes the selected order with a Pre-Close
/// Quantity and a Reason for Pre-Close; "The Nett Balance column will display the balance
/// quantity". Seen failing before `stock preclose` existed (unrecognized subcommand).
#[test]
fn stock_preclose_keeps_the_quantity_and_reason_on_the_order() {
    let (dir, file) = company();
    let mut api = ledgerly_api::Api::open(std::path::Path::new(&file)).unwrap();
    let mut order = note(
        4,
        BaseVoucherKind::SalesOrder,
        date!(2026 - 06 - 03),
        8,
        1_200,
        "-",
    );
    order.party = Some(KA_BUYER);
    order.inventory_lines[0].refs = LineRefs {
        order: Some("SO/1".to_owned()),
        due: Some(date!(2026 - 06 - 20)),
        ..LineRefs::default()
    };
    ok(api.execute(Command::PostVoucher(order)));
    drop(api);
    let out = stdout(&ledgerly(&[
        "stock",
        "preclose",
        &file,
        "--side",
        "sales",
        "--order",
        "SO/1",
        "--party",
        "Ka Buyer",
        "--item",
        "Widget",
        "--qty",
        "3",
        "--reason",
        "Customer cut the order",
        "--on",
        "2026-06-10",
    ]));
    assert_eq!(out, "pre-closed\tSO/1\tWidget\t3\t2026-06-10\n");
    let text = stdout(&ledgerly(&[
        "stock",
        "orders",
        &file,
        "--side",
        "sales",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. 8 ordered, none delivered, 3 pre-closed on 10 June: 8 - 0 - 3 = 5.
    assert_eq!(
        text,
        "side\tsales\n\
         as on\t2026-06-30\n\
         order\tparty\titem\tdate\tdue on\tordered\tdone\tpending\tpre-closed\treason\n\
         SO/1\tKa Buyer\tWidget\t2026-06-03\t2026-06-20\t8\t0\t5\t3\tCustomer cut the order\n"
    );
    // A second pre-close on the same line is refused, and says why.
    let again = ledgerly(&[
        "stock",
        "preclose",
        &file,
        "--side",
        "sales",
        "--order",
        "SO/1",
        "--party",
        "Ka Buyer",
        "--item",
        "Widget",
        "--qty",
        "1",
        "--reason",
        "More",
        "--on",
        "2026-06-11",
    ]);
    assert_ne!(again.status.code(), Some(0));
    let err = String::from_utf8_lossy(&again.stderr);
    assert!(err.contains("already"), "{err}");
    drop(dir);
}

/// `stock price` sources: the price list page (<https://help.tallysolutions.com/price-list/>,
/// read 2026-11-29): rates and discounts per price level, Applicable From date and quantity
/// slab. Seen failing before `stock price` existed (unrecognized subcommand).
#[test]
fn stock_price_prints_the_listed_rate_and_discount() {
    let (dir, file) = company();
    let mut api = ledgerly_api::Api::open(std::path::Path::new(&file)).unwrap();
    let slab = |from: Option<i64>, less_than: Option<i64>, disc: i64| ledgerly_model::PriceSlab {
        from: from.map(|n| Qty(Decimal::from(n))),
        less_than: less_than.map(|n| Qty(Decimal::from(n))),
        rate: Rate(Decimal::from(100)),
        discount_percent: Some(Rate(Decimal::from(disc))),
    };
    let item = ledgerly_model::StockItem {
        prices: vec![ledgerly_model::PriceList {
            level: "Wholesale".to_owned(),
            applicable_from: date!(2026 - 04 - 01),
            slabs: vec![slab(None, Some(10), 1), slab(Some(10), Some(20), 2)],
        }],
        ..s23_fixture::widget()
    };
    ok(api.execute(Command::AlterStockItem(item)));
    drop(api);
    let run = |n: &str| {
        ledgerly(&[
            "stock",
            "price",
            &file,
            "--item",
            "Widget",
            "--level",
            "Wholesale",
            "--on",
            "2026-05-01",
            "--qty",
            n,
        ])
    };
    // provenance: derived. The help's example: fewer than 10 units take 1%, 10 to 20 take 2%, at
    // 100.00 a unit, from 1 April 2026; 12 units on 1 May take 100.00 less 2%.
    assert_eq!(
        stdout(&run("12")),
        "item\tWidget\n\
         level\tWholesale\n\
         as on\t2026-05-01\n\
         quantity\t12\n\
         rate\t100\n\
         discount %\t2\n\
         list from\t2026-04-01\n"
    );
    // provenance: derived. 20 units fall in no slab (the last is Less Than 20): no listed price,
    // said so on standard error with the could-not-run exit code.
    let none = run("20");
    assert_eq!(none.status.code(), Some(2), "{none:?}");
    assert!(
        String::from_utf8_lossy(&none.stderr).contains("no listed price"),
        "{none:?}"
    );
    drop(dir);
}

/// `stock price` without a price level gives the standard selling price (the set up standard
/// selling price page, <https://help.tallysolutions.com/set-up-standard-selling-price/>, read
/// 2026-11-29: picked up "based on the voucher date"). Written before the code but first run after
/// it; checked by mutation (printing the standard price as a list's fails it).
#[test]
fn stock_price_without_a_level_prints_the_standard_selling_price() {
    let (dir, file) = company();
    let mut api = ledgerly_api::Api::open(std::path::Path::new(&file)).unwrap();
    let item = ledgerly_model::StockItem {
        standard_prices: vec![ledgerly_model::StandardCost {
            from: date!(2026 - 04 - 01),
            rate: Rate(Decimal::from(90)),
        }],
        ..s23_fixture::widget()
    };
    ok(api.execute(Command::AlterStockItem(item)));
    drop(api);
    let out = ledgerly(&[
        "stock",
        "price",
        &file,
        "--item",
        "Widget",
        "--on",
        "2026-05-01",
        "--qty",
        "3",
    ]);
    // provenance: derived. The standard selling price from 1 April 2026 is 90.00; no discount.
    assert_eq!(
        stdout(&out),
        "item\tWidget\n\
         level\t\n\
         as on\t2026-05-01\n\
         quantity\t3\n\
         rate\t90\n\
         discount %\t\n\
         standard price from\t2026-04-01\n"
    );
    drop(dir);
}
