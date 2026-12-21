//! Round s110: a closing quantity below zero, and stock with an opening and no purchase.
//!
//! Provenance: `derived`, by hand, from `ledgerly_stock::other_methods` ("Stock below zero" and
//! "Last purchase cost"; the Stock Summary FAQ and the costing methods page, read 2026-12-21): the
//! value is the method's rate times the quantity, so it is negative, and it is provisional. Not
//! observed. Amounts are paise.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use ledgerly_core::{
    Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{OpeningStock, StockItem, StockMove, ValuationMethod, VoucherStatus};
use ledgerly_stock::other_methods::value_item;
use ledgerly_stock::{ProvisionalReason, StockError, StockValuation, ValuationStatus};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);

fn item(method: ValuationMethod, opening: &[(i64, i64)]) -> StockItem {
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
        opening: opening
            .iter()
            .map(|&(qty, rate)| OpeningStock {
                godown: GodownId(1),
                batch: None,
                qty: Qty(Decimal::from(qty)),
                rate: Rate(Decimal::from(rate)),
            })
            .collect(),
        standard_costs: vec![],
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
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
        status: VoucherStatus::Regular,
        customer_return: false,
    }
}

fn at(item: &StockItem, moves: &[StockMove], on: Date) -> Result<StockValuation, StockError> {
    value_item(item, moves, Period::new(date!(2026 - 04 - 01), on).unwrap())
}

/// Opening 10 at 10.00; 10 bought at 16.00 on 1 May; 25 sold on 1 June: 5 below zero.
fn oversold() -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 05 - 01), 10, 0, 16_000),
        mv(2, date!(2026 - 06 - 01), 0, 25, 0),
    ]
}

#[test]
fn stock_below_zero_is_worth_the_rate_times_the_quantity() {
    let end = date!(2027 - 03 - 31);
    let below = ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
        item: ITEM,
        date: date!(2026 - 06 - 01),
    });
    // derived, average cost: 100.00 + 160.00 = 260.00 for 20, 13.00 each: -5 x 13.00 = -65.00.
    let average = item(ValuationMethod::AverageCost, &[(10, 10)]);
    let v = at(&average, &oversold(), end).unwrap();
    assert_eq!((v.qty.0, v.value.get()), (Decimal::from(-5), -6_500));
    assert_eq!(v.status, below);
    // Last purchase cost: -5 x 16.00 = -80.00.
    let last = item(ValuationMethod::LastPurchaseCost, &[(10, 10)]);
    let v = at(&last, &oversold(), end).unwrap();
    assert_eq!((v.qty.0, v.value.get()), (Decimal::from(-5), -8_000));
    assert_eq!(v.status, below);
}

#[test]
fn the_next_year_keeps_the_rate_until_it_buys() {
    // derived, average cost: 5 below zero at 13.00 when the year ends. One more sold in May 2027
    // before anything is bought: -6 x 13.00 = -78.00. 10 bought at 20.00 = 200.00 in June: 6 cover
    // the shortage, 4 x 20.00 = 80.00.
    let it = item(ValuationMethod::AverageCost, &[(10, 10)]);
    let mut moves = oversold();
    moves.push(mv(3, date!(2027 - 05 - 01), 0, 1, 0));
    moves.push(mv(4, date!(2027 - 06 - 01), 10, 0, 20_000));
    let v = at(&it, &moves, date!(2027 - 05 - 31)).unwrap();
    assert_eq!((v.qty.0, v.value.get()), (Decimal::from(-6), -7_800));
    let v = at(&it, &moves, date!(2028 - 03 - 31)).unwrap();
    assert_eq!((v.qty.0, v.value.get()), (Decimal::from(4), 8_000));
}

#[test]
fn goods_sold_that_never_came_in_are_refused_by_name() {
    // derived: 5 sold with no purchase and no opening stock: no rate exists. The reason names the
    // item, how far below zero it is and what to do (the Stock Summary FAQ: "record the purchase
    // transactions" or "update the Quantity" of the opening balance). FIFO shows 0.00,
    // provisional, as before.
    let moves = [mv(1, date!(2026 - 06 - 01), 0, 5, 0)];
    let end = date!(2027 - 03 - 31);
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::LastPurchaseCost,
    ] {
        let words = at(&item(method, &[]), &moves, end).unwrap_err().to_string();
        for part in [
            "'Widget'",
            "5 below zero",
            "record the missing purchase",
            "opening quantity",
        ] {
            assert!(words.contains(part), "{method:?}: {words}");
        }
    }
    let v = at(&item(ValuationMethod::Fifo, &[]), &moves, end).unwrap();
    assert_eq!(v.value, Paise::ZERO);
    assert!(matches!(v.status, ValuationStatus::Provisional(_)));
}

#[test]
fn last_purchase_cost_takes_the_opening_rate_until_a_purchase() {
    // derived: opening 10 at 10.00 and 30 at 14.00 = 520.00 for 40, 13.00 each. 10 sold: 30 x 13.00 =
    // 390.00. Then 5 bought at 20.00: 35 x 20.00 = 700.00.
    let it = item(ValuationMethod::LastPurchaseCost, &[(10, 10), (30, 14)]);
    let moves = [
        mv(1, date!(2026 - 05 - 01), 0, 10, 0),
        mv(2, date!(2026 - 06 - 01), 5, 0, 10_000),
    ];
    let v = at(&it, &moves, date!(2026 - 05 - 31)).unwrap();
    assert_eq!(v.value, Paise::new(39_000));
    let v = at(&it, &moves, date!(2026 - 06 - 30)).unwrap();
    assert_eq!(v.value, Paise::new(70_000));
}
