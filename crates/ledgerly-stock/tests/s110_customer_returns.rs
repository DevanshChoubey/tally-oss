//! Round s110: goods a customer returns come back at cost, whatever the note's amount.
//!
//! Provenance: `derived`, by hand, from the reading in `ledgerly_stock::avg` ("Goods returned by
//! customers"; pages read 2026-12-21, <https://help.tallysolutions.com/costing-methods/> first): a
//! return is a negative outward, so it is no purchase. No page states the value of a return in
//! words, so nothing here is observed. Amounts are paise; every return below is at a selling price
//! that would change the figure if it were taken as a cost.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::collections::BTreeSet;

use ledgerly_core::{
    Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{StandardCost, StockItem, StockMove, ValuationMethod, VoucherStatus};
use ledgerly_stock::avg::average_cost_adjusted;
use ledgerly_stock::other_methods::value_item;
use ledgerly_stock::returns::{ItemReturns, value_with_returns};
use ledgerly_stock::{StockError, StockValuation, ValuationStatus};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);
const COSTED: [ValuationMethod; 3] = [
    ValuationMethod::AverageCost,
    ValuationMethod::Fifo,
    ValuationMethod::LastPurchaseCost,
];

fn item(method: ValuationMethod, standard: Option<i64>) -> StockItem {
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
        standard_costs: standard
            .map(|rate| StandardCost {
                from: date!(2026 - 04 - 01),
                rate: Rate(Decimal::from(rate)),
            })
            .into_iter()
            .collect(),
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

fn buy(v: u64, on: Date, qty: i64, paise: i64) -> StockMove {
    mv(v, on, qty, 0, paise)
}

fn sell(v: u64, on: Date, qty: i64) -> StockMove {
    mv(v, on, 0, qty, qty * 15_000)
}

fn back(v: u64, on: Date, qty: i64) -> StockMove {
    StockMove {
        customer_return: true,
        ..mv(v, on, qty, 0, qty * 15_000)
    }
}

fn year(from: i32) -> Period {
    Period::new(
        Date::from_calendar_date(from, time::Month::April, 1).unwrap(),
        Date::from_calendar_date(from + 1, time::Month::March, 31).unwrap(),
    )
    .unwrap()
}

fn value(
    method: ValuationMethod,
    standard: Option<i64>,
    moves: &[StockMove],
) -> Result<StockValuation, StockError> {
    value_item(&item(method, standard), moves, year(2026))
}

fn paise(method: ValuationMethod, moves: &[StockMove]) -> (Qty, i64) {
    let v = value(method, None, moves).unwrap();
    (v.qty, v.value.get())
}

#[test]
fn one_of_five_sold_comes_back_at_cost_under_every_method() {
    // derived: 10 bought at 100.00, 5 sold at 150.00, 1 back at 150.00: 10 - (5 - 1) = 6 left.
    // Every unit cost 100.00, so 6 x 100.00 = 600.00. As a receipt at 150.00 the average would be
    // 6 x 1,150 / 11 = 627.27, FIFO 5 x 100 + 1 x 150 = 650.00 and last purchase 6 x 150 = 900.00.
    let moves = [
        buy(1, date!(2026 - 04 - 10), 10, 100_000),
        sell(2, date!(2026 - 04 - 20), 5),
        back(3, date!(2026 - 04 - 25), 1),
    ];
    for method in COSTED {
        assert_eq!(
            paise(method, &moves),
            (Qty(Decimal::from(6)), 60_000),
            "{method:?}"
        );
    }
    // Standard cost: 6 x 90.00 = 540.00, as before.
    let v = value(ValuationMethod::StandardCost, Some(90), &moves).unwrap();
    assert_eq!(v.value, Paise::new(54_000));
}

#[test]
fn the_average_is_the_purchases_only() {
    // derived: 50 for 1,00,000.00 and 60 for 1,24,000.00: 110 for 2,24,000.00, rate 2,036.3636...
    // 90 sold and 2 back: 110 - 88 = 22 left. 22 x 2,24,000 / 110 = 2,24,000 / 5 = 44,800.00.
    let moves = [
        buy(1, date!(2026 - 04 - 10), 50, 10_000_000),
        buy(2, date!(2026 - 05 - 10), 60, 12_400_000),
        sell(3, date!(2026 - 06 - 10), 90),
        back(4, date!(2026 - 06 - 20), 2),
    ];
    assert_eq!(
        paise(ValuationMethod::AverageCost, &moves),
        (Qty(Decimal::from(22)), 4_480_000)
    );
}

#[test]
fn fifo_leaves_the_latest_purchases() {
    // derived: 5 at 100.00 then 5 at 120.00. 7 sold less 3 back = 4 issued, all of the first lot,
    // so 1 at 100.00 and 5 at 120.00 are left: 100.00 + 600.00 = 700.00.
    // Average: 6 x 1,100.00 / 10 = 660.00. Last purchase: 6 x 120.00 = 720.00.
    let moves = [
        buy(1, date!(2026 - 04 - 10), 5, 50_000),
        buy(2, date!(2026 - 04 - 12), 5, 60_000),
        sell(3, date!(2026 - 04 - 20), 7),
        back(4, date!(2026 - 04 - 25), 3),
    ];
    let six = Qty(Decimal::from(6));
    assert_eq!(paise(ValuationMethod::Fifo, &moves), (six, 70_000));
    assert_eq!(paise(ValuationMethod::AverageCost, &moves), (six, 66_000));
    assert_eq!(
        paise(ValuationMethod::LastPurchaseCost, &moves),
        (six, 72_000)
    );
}

#[test]
fn a_return_after_the_last_purchase_is_not_the_last_purchase() {
    // derived: the note of 25 April is the latest inward, but the latest purchase is 12 April's at
    // 120.00. 10 + 10 - 5 + 1 = 16 left: 16 x 120.00 = 1,920.00.
    let moves = [
        buy(1, date!(2026 - 04 - 10), 10, 100_000),
        buy(2, date!(2026 - 04 - 12), 10, 120_000),
        sell(3, date!(2026 - 04 - 20), 5),
        back(4, date!(2026 - 04 - 25), 1),
    ];
    let v = value(ValuationMethod::LastPurchaseCost, None, &moves).unwrap();
    assert_eq!(v.value, Paise::new(192_000));
    assert_eq!(v.rate, Some(Rate(Decimal::from(120))));
}

#[test]
fn fifo_goods_sold_last_year_come_back_at_last_years_cost() {
    // derived: FY 2025-26 buys 10 at 50.00 and 10 at 60.00 and sells 15: the first 10 and 5 of
    // the second lot; 5 at 60.00 = 300.00 close the year. FY 2026-27 buys 10 at 80.00 = 800.00
    // and takes 2 back before selling any: they are of the last units issued, at 60.00 = 120.00.
    // 5 + 10 + 2 = 17 left: 300.00 + 800.00 + 120.00 = 1,220.00.
    let mut moves = vec![
        buy(1, date!(2025 - 05 - 01), 10, 50_000),
        buy(2, date!(2025 - 06 - 01), 10, 60_000),
        sell(3, date!(2025 - 07 - 01), 15),
        buy(4, date!(2026 - 04 - 10), 10, 80_000),
        back(5, date!(2026 - 05 - 01), 2),
    ];
    assert_eq!(
        paise(ValuationMethod::Fifo, &moves),
        (Qty(Decimal::from(17)), 122_000)
    );
    // Then 3 are sold: the oldest first, 2 at 60.00 that came back and 1 at 60.00 of the opening.
    // 14 left: 4 x 60.00 + 800.00 = 1,040.00.
    moves.push(sell(6, date!(2026 - 06 - 01), 3));
    assert_eq!(
        paise(ValuationMethod::Fifo, &moves),
        (Qty(Decimal::from(14)), 104_000)
    );
}

#[test]
fn a_return_covers_a_shortfall_first() {
    // derived (FIFO): 5 at 10.00, 8 sold (3 short on 10 June), 2 back (1 short), then 10 at 20.00
    // for 200.00: 1 of them covers the last short unit (20.00). 5 - 8 + 2 + 10 = 9 left at 20.00 =
    // 180.00, provisional because stock went below zero.
    let moves = [
        buy(1, date!(2026 - 05 - 01), 5, 5_000),
        sell(2, date!(2026 - 06 - 10), 8),
        back(3, date!(2026 - 06 - 12), 2),
        buy(4, date!(2026 - 06 - 20), 10, 20_000),
    ];
    let v = value(ValuationMethod::Fifo, None, &moves).unwrap();
    assert_eq!((v.qty.0, v.value.get()), (Decimal::from(9), 18_000));
    assert!(matches!(v.status, ValuationStatus::Provisional(_)));
}

#[test]
fn a_return_larger_than_every_issue() {
    // derived: 10 bought at 100.00, none sold, 2 back (sold before the books began).
    // Average and last purchase cost are a rate times what is left: 12 x 100.00 = 1,200.00.
    let mut moves = vec![
        buy(1, date!(2026 - 04 - 10), 10, 100_000),
        back(2, date!(2026 - 04 - 20), 2),
    ];
    for method in [
        ValuationMethod::AverageCost,
        ValuationMethod::LastPurchaseCost,
    ] {
        assert_eq!(value(method, None, &moves).unwrap().value.get(), 120_000);
    }
    // FIFO has no layer the 2 can have come from: refused, naming the item and what to enter.
    let refused = value(ValuationMethod::Fifo, None, &moves).unwrap_err();
    let words = refused.to_string();
    assert!(words.contains("'Widget'"), "{words}");
    assert!(words.contains("standard cost"), "{words}");
    // With a standard cost of 90.00: 1,000.00 + 2 x 90.00 = 1,180.00.
    let v = value(ValuationMethod::Fifo, Some(90), &moves).unwrap();
    assert_eq!(v.value, Paise::new(118_000));
    // Once 2 are sold, sales equal returns: nothing was issued on balance and the 10 bought are
    // left at 100.00 = 1,000.00, with no standard cost needed.
    moves.push(sell(3, date!(2026 - 04 - 25), 2));
    assert_eq!(
        paise(ValuationMethod::Fifo, &moves),
        (Qty(Decimal::from(10)), 100_000)
    );
}

#[test]
fn returned_goods_the_books_never_bought_need_a_standard_cost() {
    // derived: 2 back and nothing else. The Stock Summary FAQ gives the standard cost as the
    // remedy: 2 x 90.00 = 180.00. Without one there is no figure, and never the note's 300.00.
    let moves = [back(1, date!(2026 - 04 - 20), 2)];
    for method in [ValuationMethod::AverageCost, ValuationMethod::Fifo] {
        assert!(value(method, None, &moves).is_err(), "{method:?}");
        let v = value(method, Some(90), &moves).unwrap();
        assert_eq!(v.value, Paise::new(18_000), "{method:?}");
    }
}

#[test]
fn a_purchase_return_beside_a_customer_return() {
    // derived: 10 bought at 100.00, 2 sold, 1 back, 4 sent back to the supplier for 400.00 (their
    // cost). 10 - 2 + 1 - 4 = 5 left, every unit at 100.00: 500.00 under both readings of the
    // purchase return (an issue; or off the purchase, 6 for 600.00). The customer's return, the
    // latest inward, is not a place the supplier's goods can have come from.
    let purchases = BTreeSet::from([VoucherId(1)]);
    let mut held = ItemReturns::new(&purchases, date!(2027 - 03 - 31));
    held.notes
        .insert(VoucherId(4), "debit note DN/1".to_owned());
    let moves = [
        buy(1, date!(2026 - 04 - 10), 10, 100_000),
        sell(2, date!(2026 - 04 - 20), 2),
        back(3, date!(2026 - 04 - 25), 1),
        mv(4, date!(2026 - 04 - 28), 0, 4, 40_000),
    ];
    for method in COSTED {
        let v = value_with_returns(&item(method, None), &moves, &held, |shown, own, extra| {
            if shown.valuation == ValuationMethod::AverageCost {
                average_cost_adjusted(shown, own, extra, year(2026))
            } else {
                value_item(shown, own, year(2026))
            }
        })
        .unwrap();
        assert_eq!(v.value, Paise::new(50_000), "{method:?}");
    }
}
