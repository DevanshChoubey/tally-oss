//! Round s25: price levels and price lists.
//!
//! The product's price list pages (<https://help.tallysolutions.com/price-list/> and
//! <https://help.tallysolutions.com/sales-with-price-list/>, read 2026-11-29): a price list is
//! set per price level with an Applicable From date; each item has rates and discounts by
//! quantity slab with From and Less Than, both blank meaning any quantity ("a 1% discount for
//! fewer than 10 units and 2% for 10 to 20 units"); revised prices are entered under a later
//! Applicable From date; on a sales invoice the rate comes from the list of the selected price
//! level by stock item, voucher date and quantity. The pages give no bound semantics beyond
//! "From" and "Less Than", so a slab holds `from <= qty < less_than`. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ApiError, Command, ListedPrice};
use ledgerly_core::{Decimal, Outcome, Qty, Rate};
use ledgerly_model::{PriceList, PriceSlab, StockItem};
use s23_fixture::{ITEM, company_file, ok, widget};
use time::Date;
use time::macros::date;

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

fn r(n: i64) -> Rate {
    Rate(Decimal::from(n))
}

fn slab(from: Option<i64>, less_than: Option<i64>, rate: i64, disc: Option<i64>) -> PriceSlab {
    PriceSlab {
        from: from.map(q),
        less_than: less_than.map(q),
        rate: r(rate),
        discount_percent: disc.map(r),
    }
}

fn list(level: &str, from: Date, slabs: Vec<PriceSlab>) -> PriceList {
    PriceList {
        level: level.to_owned(),
        applicable_from: from,
        slabs,
    }
}

/// The help's example: 1% below 10 units, 2% from 10 to below 20, at 100.00 a unit.
fn wholesale() -> PriceList {
    list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![
            slab(None, Some(10), 100, Some(1)),
            slab(Some(10), Some(20), 100, Some(2)),
        ],
    )
}

fn priced(prices: Vec<PriceList>) -> StockItem {
    StockItem { prices, ..widget() }
}

fn price(api: &ledgerly_api::Api, level: &str, on: Date, n: i64) -> Option<ListedPrice> {
    match api.price_for(ITEM, level, on, q(n)).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_quantity_takes_the_rate_and_discount_of_its_slab() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(priced(vec![wholesale()]))));
    // provenance: derived. The help's example: fewer than 10 units take 1%, 10 to 20 take 2%.
    // 5 units fall in the first slab; 10 is the From of the second slab and not less than its
    // first slab's Less Than, so it takes 2%; 19 is less than 20 and takes 2%.
    let five = price(&api, "Wholesale", date!(2026 - 05 - 01), 5).unwrap();
    assert_eq!((five.rate, five.discount_percent), (r(100), Some(r(1))));
    let ten = price(&api, "Wholesale", date!(2026 - 05 - 01), 10).unwrap();
    assert_eq!((ten.rate, ten.discount_percent), (r(100), Some(r(2))));
    let nineteen = price(&api, "Wholesale", date!(2026 - 05 - 01), 19).unwrap();
    assert_eq!(nineteen.discount_percent, Some(r(2)));
    assert_eq!(nineteen.applicable_from, date!(2026 - 04 - 01));
}

#[test]
fn a_quantity_outside_every_slab_has_no_listed_price() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(priced(vec![wholesale()]))));
    // provenance: derived. The last slab is "Less Than 20"; 20 units fall in no slab, so the
    // list gives no price (the help gives none, and a guessed rate would be a wrong number).
    assert_eq!(price(&api, "Wholesale", date!(2026 - 05 - 01), 20), None);
}

#[test]
fn blank_bounds_take_any_quantity() {
    let (_dir, mut api) = company_file();
    let retail = list(
        "Retail",
        date!(2026 - 04 - 01),
        vec![slab(None, None, 125, None)],
    );
    ok(api.execute(Command::AlterStockItem(priced(vec![retail]))));
    // provenance: derived. Both bounds blank: the help says the rate applies to any quantity.
    let one = price(&api, "Retail", date!(2026 - 06 - 01), 1).unwrap();
    assert_eq!((one.rate, one.discount_percent), (r(125), None));
    let many = price(&api, "Retail", date!(2026 - 06 - 01), 5000).unwrap();
    assert_eq!(many.rate, r(125));
}

#[test]
fn a_revised_list_applies_from_its_own_date() {
    let (_dir, mut api) = company_file();
    let revised = list(
        "Wholesale",
        date!(2026 - 10 - 01),
        vec![slab(None, None, 110, None)],
    );
    ok(api.execute(Command::AlterStockItem(priced(vec![wholesale(), revised]))));
    // provenance: derived. The help: revised prices are entered under a later Applicable From
    // date. The day before it the first list applies; from it the revised list does.
    let before = price(&api, "Wholesale", date!(2026 - 09 - 30), 5).unwrap();
    assert_eq!(before.rate, r(100));
    let from = price(&api, "Wholesale", date!(2026 - 10 - 01), 5).unwrap();
    assert_eq!((from.rate, from.discount_percent), (r(110), None));
    assert_eq!(from.applicable_from, date!(2026 - 10 - 01));
}

#[test]
fn before_the_first_list_or_at_another_level_there_is_no_listed_price() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(priced(vec![wholesale()]))));
    // provenance: derived. No Wholesale list applies before 1 April 2026, and no list is set at
    // the Retail level.
    assert_eq!(price(&api, "Wholesale", date!(2026 - 03 - 31), 5), None);
    assert_eq!(price(&api, "Retail", date!(2026 - 05 - 01), 5), None);
}

#[test]
fn the_price_levels_are_the_levels_named_by_the_lists() {
    let (_dir, mut api) = company_file();
    let retail = list(
        "Retail",
        date!(2026 - 04 - 01),
        vec![slab(None, None, 125, None)],
    );
    let revised = list(
        "Wholesale",
        date!(2026 - 10 - 01),
        vec![slab(None, None, 110, None)],
    );
    ok(api.execute(Command::AlterStockItem(priced(vec![
        wholesale(),
        retail,
        revised,
    ]))));
    // provenance: derived. Two levels are named, Wholesale twice; each is listed once.
    assert_eq!(
        ok(api.price_levels()),
        vec!["Retail".to_owned(), "Wholesale".to_owned()]
    );
}

#[test]
fn a_price_for_an_unknown_item_is_unsupported() {
    let (_dir, api) = company_file();
    let out = api
        .price_for(
            ledgerly_core::StockItemId(99),
            "Wholesale",
            date!(2026 - 05 - 01),
            q(1),
        )
        .unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
}

fn refused(prices: Vec<PriceList>) -> String {
    let (_dir, mut api) = company_file();
    let text = refusal(api.execute(Command::AlterStockItem(priced(prices))));
    assert!(api.books().is_ok());
    text
}

#[test]
fn overlapping_slabs_are_refused() {
    let text = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![
            slab(None, Some(10), 100, Some(1)),
            slab(Some(5), Some(20), 100, Some(2)),
        ],
    )]);
    assert!(text.contains("overlap"), "{text}");
}

#[test]
fn a_slab_whose_from_is_not_below_its_less_than_is_refused() {
    let text = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![slab(Some(10), Some(10), 100, None)],
    )]);
    assert!(text.contains("less than"), "{text}");
}

#[test]
fn a_blank_level_is_refused() {
    let text = refused(vec![list(
        "  ",
        date!(2026 - 04 - 01),
        vec![slab(None, None, 100, None)],
    )]);
    assert!(text.contains("price level"), "{text}");
}

#[test]
fn two_lists_at_one_level_and_date_are_refused() {
    let text = refused(vec![wholesale(), wholesale()]);
    assert!(text.contains("twice"), "{text}");
}

#[test]
fn a_list_with_no_slab_is_refused() {
    let text = refused(vec![list("Wholesale", date!(2026 - 04 - 01), Vec::new())]);
    assert!(text.contains("no rate"), "{text}");
}

#[test]
fn a_negative_rate_or_bound_is_refused() {
    let rate = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![slab(None, None, -1, None)],
    )]);
    assert!(rate.contains("below zero"), "{rate}");
    let bound = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![slab(Some(-5), Some(10), 100, None)],
    )]);
    assert!(bound.contains("below zero"), "{bound}");
}

#[test]
fn a_discount_outside_zero_to_a_hundred_is_refused() {
    let over = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![slab(None, None, 100, Some(101))],
    )]);
    assert!(over.contains("discount"), "{over}");
    let under = refused(vec![list(
        "Wholesale",
        date!(2026 - 04 - 01),
        vec![slab(None, None, 100, Some(-1))],
    )]);
    assert!(under.contains("discount"), "{under}");
}

#[test]
fn a_new_item_with_a_bad_list_is_refused_too() {
    let (_dir, mut api) = company_file();
    let item = StockItem {
        id: ledgerly_core::StockItemId(2),
        name: "Gadget".to_owned(),
        prices: vec![wholesale(), wholesale()],
        ..widget()
    };
    let text = refusal(api.execute(Command::CreateStockItem(item)));
    assert!(text.contains("twice"), "{text}");
}
