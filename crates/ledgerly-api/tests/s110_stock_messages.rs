//! Round s110: a refusal about stock names the item, the voucher or the order, once, and none of
//! the program's own names (`inventory_lines: inventory_lines: ...`, `StockItemId(1)`).
//!
//! Provenance: the messages are this app's own words; no figure is worked out here.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Command;
use ledgerly_core::{Decimal, Paise, Qty, Rate, UnitId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode,
};
use ledgerly_stock::StockError;
use ledgerly_stock::units::to_base_units;
use s23_fixture::{ITEM, KA_BUYER, MAIN, UNIT, company_file, invoice, ok, widget};

fn delivery(refs: LineRefs) -> Voucher {
    let base = BaseVoucherKind::DeliveryNote;
    let mut v = invoice(base, VoucherMode::ItemInvoice, KA_BUYER, None, Vec::new());
    v.id = VoucherId(1);
    let (qty, amount) = (Qty(Decimal::ONE), Paise::new(10_000));
    v.inventory_lines = vec![InventoryLine {
        refs,
        item: ITEM,
        qty,
        unit: UNIT,
        rate: Rate(Decimal::from(100)),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty,
            amount,
        }],
    }]
    .into();
    v
}

#[test]
fn a_refused_order_number_is_named_once() {
    let (_dir, mut api) = company_file();
    let v = delivery(LineRefs {
        order: Some("SO/9".to_owned()),
        ..LineRefs::default()
    });
    let why = api
        .execute(Command::PostVoucher(v))
        .unwrap_err()
        .to_string();
    assert!(why.contains("SO/9"), "{why}");
    assert_eq!(why.matches("inventory line 1").count(), 1, "{why}");
    assert!(!why.contains("inventory_lines"), "{why}");
}

#[test]
fn an_inner_field_is_left_out_and_a_place_the_user_knows_is_kept() {
    let said = |field: &str| {
        StockError::Invalid {
            field: field.to_owned(),
            reason: "the tracking number is empty".to_owned(),
        }
        .to_string()
    };
    assert_eq!(said("inventory_lines"), "the tracking number is empty");
    assert_eq!(
        said("inventory line 2"),
        "inventory line 2: the tracking number is empty"
    );
}

#[test]
fn a_unit_the_item_has_no_conversion_for_is_named_with_the_item() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::CreateUnit(ledgerly_model::Unit {
        id: UnitId(7),
        symbol: "box".to_owned(),
        formal_name: "Boxes".to_owned(),
        decimals: 0,
        kind: ledgerly_model::UnitKind::Simple,
        uqc: None,
        tally: None,
    })));
    let books = ok(api.books());
    let why = to_base_units(Qty(Decimal::ONE), UnitId(7), &widget(), &books.masters)
        .unwrap_err()
        .to_string();
    for part in ["box", "pcs", "Widget"] {
        assert!(why.contains(part), "{part} is not in: {why}");
    }
    assert!(!why.contains("Id("), "{why}");
}
