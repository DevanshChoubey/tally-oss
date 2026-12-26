//! Round s96 tests: purchase returns and price cuts in a closing value.
//!
//! Provenance: `derived`, by hand from the definitions in `ledgerly_stock::returns`. No page read
//! says how a return is valued, so these pin the two readings (A: the return is an issue at the
//! method's cost; B: the quantity and the note's amount come off the purchase) and that a value
//! is shown only when they agree to the paisa. Amounts are paise; the period is April 2026.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::collections::BTreeSet;

use ledgerly_core::{
    Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{OpeningStock, StandardCost, StockItem, StockMove, ValuationMethod};
use ledgerly_stock::StockError;
use ledgerly_stock::avg::average_cost_adjusted;
use ledgerly_stock::other_methods::value_item;
use ledgerly_stock::returns::{ItemReturns, PriceCut, value_with_returns};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);

fn item(method: ValuationMethod) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: ITEM,
        name: "Widget".to_owned(),
        aliases: vec![],
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: None,
        gst_history: vec![],
        valuation: method,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: vec![],
        standard_costs: vec![StandardCost {
            from: date!(2026 - 04 - 01),
            rate: Rate(Decimal::from(90)),
        }],
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn opening(qty: i64, rate: i64) -> OpeningStock {
    OpeningStock {
        godown: GodownId(1),
        batch: None,
        qty: Qty(Decimal::from(qty)),
        rate: Rate(Decimal::from(rate)),
    }
}

fn mv(v: u64, on: Date, qty_in: i64, qty_out: i64, paise: i64) -> StockMove {
    StockMove {
        voucher: VoucherId(v),
        date: on,
        item: ITEM,
        godown: GodownId(1),
        batch: None,
        qty_in: Qty(Decimal::from(qty_in)),
        qty_out: Qty(Decimal::from(qty_out)),
        value: Paise::new(paise),
        status: ledgerly_model::VoucherStatus::Regular,
        customer_return: false,
    }
}

fn period() -> Period {
    Period::new(date!(2026 - 04 - 01), date!(2026 - 04 - 30)).unwrap()
}

/// Vouchers 1 and 2 are purchases.
fn purchases() -> BTreeSet<VoucherId> {
    BTreeSet::from([VoucherId(1), VoucherId(2)])
}

fn returns(set: &BTreeSet<VoucherId>) -> ItemReturns<'_> {
    let mut held = ItemReturns::new(set, date!(2026 - 04 - 30));
    held.notes
        .insert(VoucherId(3), "debit note DN/1".to_owned());
    held
}

fn run(it: &StockItem, moves: &[StockMove], held: &ItemReturns<'_>) -> Result<Paise, StockError> {
    value_with_returns(it, moves, held, |shown, own, extra| match shown.valuation {
        ValuationMethod::AverageCost => average_cost_adjusted(shown, own, extra, period()),
        ValuationMethod::Fifo
        | ValuationMethod::LastPurchaseCost
        | ValuationMethod::StandardCost => value_item(shown, own, period()),
    })
    .map(|v| v.value)
}

fn valued(
    method: ValuationMethod,
    moves: &[StockMove],
    held: &ItemReturns<'_>,
) -> Result<Paise, StockError> {
    run(&item(method), moves, held)
}

/// One purchase: 10 at 100.00 = 100,000 paise on 5 Apr, then 4 returned on 20 Apr for 400.00.
fn one_price(back_qty: i64, back_paise: i64) -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 04 - 05), 10, 0, 100_000),
        mv(3, date!(2026 - 04 - 20), 0, back_qty, back_paise),
    ]
}

/// Two purchases: 10 at 100.00 on 5 Apr and 10 at 120.00 on 10 Apr, then `back_qty` returned.
fn two_prices(back_qty: i64, back_paise: i64) -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 04 - 05), 10, 0, 100_000),
        mv(2, date!(2026 - 04 - 10), 10, 0, 120_000),
        mv(3, date!(2026 - 04 - 20), 0, back_qty, back_paise),
    ]
}

#[test]
fn one_price_and_a_return_shows_the_value_under_every_method() {
    let set = purchases();
    // derived: 10 bought at 100.00, 4 returned at 100.00, 6 left.
    // Average A: pool 10 / 1,000.00, closing 6 x 100.00 = 600.00; B: pool 6 / 600.00, closing 600.00.
    // FIFO A: the layer gives up 4, 6 x 100.00; B: the layer is 6 / 600.00. Last purchase: rate 100.00
    // either way, 600.00. Standard 90.00: 6 x 90.00 = 540.00 whatever the purchase.
    let moves = one_price(4, 40_000);
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::Fifo,
        ValuationMethod::LastPurchaseCost,
    ] {
        assert_eq!(
            valued(method, &moves, &returns(&set)).unwrap(),
            Paise::new(60_000)
        );
    }
    let standard = valued(ValuationMethod::StandardCost, &moves, &returns(&set)).unwrap();
    assert_eq!(standard, Paise::new(54_000));
}

#[test]
fn average_cost_with_two_prices_refuses_a_return_at_the_dearer_price() {
    let set = purchases();
    // derived: 10 x 100.00 and 10 x 120.00, 5 returned for 600.00. A: pool 20 / 2,200.00, closing
    // 15 x 110.00 = 1,650.00. B off the first purchase: pool 15 / (400.00 + 1,200.00), 1,600.00.
    // 50.00 apart, so no value, and the reason names the note.
    let err = valued(
        ValuationMethod::AverageCost,
        &two_prices(5, 60_000),
        &returns(&set),
    )
    .unwrap_err();
    let text = err.to_string();
    assert!(text.contains("debit note DN/1"), "{text}");
    assert!(text.contains("rate other than their cost"), "{text}");
}

#[test]
fn fifo_with_two_prices_refuses_a_return_at_the_dearer_price_but_not_at_the_oldest() {
    let set = purchases();
    // derived: 5 returned for 600.00. A: the oldest layer gives up 5, 5 x 100.00 + 10 x 120.00 =
    // 1,700.00. B off the first purchase: 5 / 400.00 + 10 / 1,200.00 = 1,600.00. Refused.
    let err = valued(
        ValuationMethod::Fifo,
        &two_prices(5, 60_000),
        &returns(&set),
    )
    .unwrap_err();
    assert!(err.to_string().contains("debit note DN/1"), "{err}");
    // derived: 5 returned for 500.00 (the oldest price). A: 1,700.00. B off the first purchase:
    // 5 / 500.00 + 10 / 1,200.00 = 1,700.00. B off the second: 10 / 1,000.00 + 5 / 700.00 =
    // 1,700.00. Every reading agrees, so the value is shown.
    let shown = valued(
        ValuationMethod::Fifo,
        &two_prices(5, 50_000),
        &returns(&set),
    )
    .unwrap();
    assert_eq!(shown, Paise::new(170_000));
}

#[test]
fn last_purchase_cost_follows_the_latest_receipt() {
    let set = purchases();
    // derived: 5 returned for 600.00. The latest receipt is 10 / 1,200.00 at 120.00. A: 15 x 120.00 =
    // 1,800.00. B off the first purchase leaves that receipt alone: 1,800.00; B off the second:
    // 5 / 600.00 at 120.00: 1,800.00. All agree.
    let shown = valued(
        ValuationMethod::LastPurchaseCost,
        &two_prices(5, 60_000),
        &returns(&set),
    )
    .unwrap();
    assert_eq!(shown, Paise::new(180_000));
    // derived: 5 returned for 500.00. B off the second purchase: 5 / 700.00 = 140.00 each, so
    // 15 x 140.00 = 2,100.00, against 1,800.00 for A. Refused.
    let err = valued(
        ValuationMethod::LastPurchaseCost,
        &two_prices(5, 50_000),
        &returns(&set),
    )
    .unwrap_err();
    assert!(err.to_string().contains("debit note DN/1"), "{err}");
}

#[test]
fn standard_cost_ignores_the_price_of_the_return() {
    let set = purchases();
    // derived: 15 left x 90.00 = 1,350.00 = 135,000 paise, whatever the note's amount.
    let shown = valued(
        ValuationMethod::StandardCost,
        &two_prices(5, 60_000),
        &returns(&set),
    )
    .unwrap();
    assert_eq!(shown, Paise::new(135_000));
}

#[test]
fn a_return_that_empties_the_stock_is_worth_nothing_under_every_method() {
    let set = purchases();
    // derived: 10 bought, 10 returned for 1,000.00: nothing left, so no value under any reading.
    let moves = one_price(10, 100_000);
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::Fifo,
        ValuationMethod::LastPurchaseCost,
        ValuationMethod::StandardCost,
    ] {
        assert_eq!(
            valued(method, &moves, &returns(&set)).unwrap(),
            Paise::new(0)
        );
    }
}

#[test]
fn a_return_with_no_purchase_to_come_from_is_refused() {
    // derived: a return of 4 with no purchase at all: no lot can have held the goods.
    let set = purchases();
    let moves = vec![mv(3, date!(2026 - 04 - 20), 0, 4, 40_000)];
    let err = valued(ValuationMethod::AverageCost, &moves, &returns(&set));
    assert!(err.is_err(), "{err:?}");
}

#[test]
fn a_price_cut_comes_off_the_first_purchase_under_average_cost() {
    // derived (Stock Items FAQ: "the value will get adjusted with first purchase"): 10 bought for
    // 1,000.00, a cut of 150.00: pool 10 / 850.00, closing 10 x 85.00 = 850.00 = 85,000 paise.
    let set = purchases();
    let mut held = returns(&set);
    held.cuts.push(PriceCut {
        name: "debit note DN/2".to_owned(),
        amount: Paise::new(15_000),
        on: None,
    });
    let moves = vec![mv(1, date!(2026 - 04 - 05), 10, 0, 100_000)];
    assert_eq!(
        valued(ValuationMethod::AverageCost, &moves, &held).unwrap(),
        Paise::new(85_000)
    );
    // derived: standard cost does not depend on the purchase: 10 x 90.00 = 900.00.
    assert_eq!(
        valued(ValuationMethod::StandardCost, &moves, &held).unwrap(),
        Paise::new(90_000)
    );
    // FIFO and last purchase cost: refused, naming the note.
    for method in [ValuationMethod::Fifo, ValuationMethod::LastPurchaseCost] {
        let err = valued(method, &moves, &held).unwrap_err();
        assert!(err.to_string().contains("debit note DN/2"), "{err}");
    }
}

#[test]
fn standard_cost_with_no_purchase_in_the_books_shows_the_value() {
    // derived: opening 10 at 100.00, 4 returned, no purchase at all. Standard cost never depends
    // on a purchase: 6 left x 90.00 = 540.00 = 54,000 paise.
    let set = BTreeSet::new();
    let mut it = item(ValuationMethod::StandardCost);
    it.opening = vec![opening(10, 100)];
    let moves = vec![mv(3, date!(2026 - 04 - 20), 0, 4, 40_000)];
    assert_eq!(
        run(&it, &moves, &returns(&set)).unwrap(),
        Paise::new(54_000)
    );
}

#[test]
fn nothing_left_is_worth_nothing_even_when_the_return_is_dearer_than_the_purchase() {
    // derived: 10 bought for 1,000.00 and all 10 returned for 1,100.00. The closing quantity is
    // zero, so the value is zero under every method, whatever the note's amount.
    let set = purchases();
    let moves = one_price(10, 110_000);
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::Fifo,
        ValuationMethod::LastPurchaseCost,
        ValuationMethod::StandardCost,
    ] {
        assert_eq!(
            valued(method, &moves, &returns(&set)).unwrap(),
            Paise::new(0)
        );
    }
}

#[test]
fn a_place_that_holds_the_quantity_but_not_the_amount_refuses_the_item() {
    // derived: 10 at 100.00 (1,000.00) and 10 at 120.00 (1,200.00), 10 returned for 1,000.00.
    // The first purchase would be left with nothing. The second would be left with 0 pcs and
    // 200.00: an amount with no quantity, so that reading cannot be worked out and the item is
    // refused, though the first purchase alone would agree.
    let set = purchases();
    for method in [ValuationMethod::Fifo, ValuationMethod::LastPurchaseCost] {
        let err = valued(method, &two_prices(10, 100_000), &returns(&set)).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("debit note DN/1"), "{text}");
        assert!(text.contains("cannot come off"), "{text}");
    }
}

#[test]
fn opening_stock_is_a_place_the_goods_can_have_come_from() {
    // derived: opening 10 at 100.00, a purchase of 5 for 500.00, 4 returned for 400.00 (100.00 each).
    // FIFO A: the opening layer gives up 4: 6 x 100.00 + 5 x 100.00 = 1,100.00. B off the opening
    // row: 6 at 600.00 (rate 100.00, exact) + the purchase = 1,100.00. B off the purchase: 1 / 100.00
    // + 10 x 100.00 = 1,100.00. All agree: 110,000 paise.
    let set = purchases();
    let mut it = item(ValuationMethod::Fifo);
    it.opening = vec![opening(10, 100)];
    let moves = vec![
        mv(1, date!(2026 - 04 - 05), 5, 0, 50_000),
        mv(3, date!(2026 - 04 - 20), 0, 4, 40_000),
    ];
    assert_eq!(
        run(&it, &moves, &returns(&set)).unwrap(),
        Paise::new(110_000)
    );
}

#[test]
fn an_opening_row_with_no_exact_rate_after_the_return_refuses() {
    // derived: opening 4 at 100.00 (400.00), 1 returned for 100.01. A: 3 x 100.00 = 300.00. B: 3
    // pcs worth 400.00 - 100.01 = 299.99. One paisa apart, so the item is refused and not rounded.
    // (Until round s111 it was refused before the two were compared, because 299.99 / 3 is no exact
    // rate; the value left needs none.)
    let set = BTreeSet::new();
    let mut it = item(ValuationMethod::Fifo);
    it.opening = vec![opening(4, 100)];
    let moves = vec![mv(3, date!(2026 - 04 - 20), 0, 1, 10_001)];
    let err = run(&it, &moves, &returns(&set)).unwrap_err();
    for part in ["debit note DN/1", "300.00", "299.99", "0.01 apart"] {
        assert!(err.to_string().contains(part), "{part}: {err}");
    }
}

#[test]
fn two_thousand_purchases_and_one_return_work() {
    // derived: 2,000 purchases of 1 pc for 100.00 each (vouchers 1 to 2,000, one price), one pc
    // returned for 100.00. Every reading leaves 1,999 pcs at 100.00 = 199,900.00 = 19,990,000
    // paise, under every method.
    let set: BTreeSet<VoucherId> = (1..=2_000).map(VoucherId).collect();
    let mut moves: Vec<StockMove> = (1..=2_000)
        .map(|v| mv(v, date!(2026 - 04 - 05), 1, 0, 10_000))
        .collect();
    moves.push(mv(5_000, date!(2026 - 04 - 20), 0, 1, 10_000));
    let mut held = ItemReturns::new(&set, date!(2026 - 04 - 30));
    held.notes
        .insert(VoucherId(5_000), "debit note DN/1".to_owned());
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::Fifo,
        ValuationMethod::LastPurchaseCost,
    ] {
        assert_eq!(
            valued(method, &moves, &held).unwrap(),
            Paise::new(19_990_000)
        );
    }
}

#[test]
fn a_return_larger_than_every_purchase_is_valued_when_everything_has_one_price() {
    // derived: 10 at 100.00 twice, 15 returned for 1,500.00. No single purchase holds 15, though
    // together they do. However the 15 divide between the two, each purchase keeps goods at 100.00:
    // 5 x 100.00 = 500.00 under FIFO, last purchase cost and average cost. (Refused under FIFO until
    // round s111; `s111_return_values.rs` has the refusal, at two prices.)
    let set = purchases();
    let moves = vec![
        mv(1, date!(2026 - 04 - 05), 10, 0, 100_000),
        mv(2, date!(2026 - 04 - 10), 10, 0, 100_000),
        mv(3, date!(2026 - 04 - 20), 0, 15, 150_000),
    ];
    for method in [
        ValuationMethod::Fifo,
        ValuationMethod::LastPurchaseCost,
        ValuationMethod::AverageCost,
    ] {
        assert_eq!(
            valued(method, &moves, &returns(&set)).unwrap(),
            Paise::new(50_000)
        );
    }
}

#[test]
fn a_price_cut_never_comes_off_a_purchase_after_the_date_valued() {
    // derived: the valuation moves are not limited to the date (the stock journal step keeps every
    // move of the books), so the first purchase on or before 30 Apr is taken, not the one on 5 May.
    // 10 for 1,000.00 on 5 Apr, 10 for 2,000.00 on 5 May, a cut of 150.00: closing 10 x 85.00 = 850.00.
    let set = purchases();
    let mut held = returns(&set);
    held.notes.clear();
    held.cuts.push(PriceCut {
        name: "debit note DN/2".to_owned(),
        amount: Paise::new(15_000),
        on: None,
    });
    let moves = vec![
        mv(1, date!(2026 - 04 - 05), 10, 0, 100_000),
        mv(2, date!(2026 - 05 - 05), 10, 0, 200_000),
    ];
    assert_eq!(
        valued(ValuationMethod::AverageCost, &moves, &held).unwrap(),
        Paise::new(85_000)
    );
    // derived: with the only purchase on 5 May there is none to take it off by 30 Apr: refused.
    let later = vec![mv(2, date!(2026 - 05 - 05), 10, 0, 200_000)];
    let err = valued(ValuationMethod::AverageCost, &later, &held).unwrap_err();
    assert!(
        err.to_string().contains("no purchase on or before"),
        "{err}"
    );
}
