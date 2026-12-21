//! Round s110: average cost over more than one financial year.
//!
//! Provenance: `derived`, by hand, from the definition in `ledgerly_stock::avg` ("Year ends"; the
//! average cost page of te9rel63 gives the rate as "{Annual}" and the costing methods page carries
//! the calculated closing value into the new year, both read 2026-12-21). Each year's pool opens
//! with the last year's closing quantity and value. Not observed. Amounts are paise.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use ledgerly_core::{
    Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{OpeningStock, StockItem, StockMove, ValuationMethod, VoucherStatus};
use ledgerly_stock::avg::{
    PoolAdjustment, average_consumption, average_cost, average_cost_adjusted,
};
use ledgerly_stock::{ProvisionalReason, StockValuation, ValuationStatus};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);

fn item(opening: &[(i64, i64)]) -> StockItem {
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
        valuation: ValuationMethod::AverageCost,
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

/// The period from the first day of the books, 1 April 2026.
fn to(on: Date) -> Period {
    Period::new(date!(2026 - 04 - 01), on).unwrap()
}

fn shown(v: &StockValuation) -> (Decimal, i64) {
    (v.qty.0, v.value.get())
}

/// Opening 100 at 10.00; FY 2026-27 buys 50 at 12.00 and 80 at 15.00 and sells 120 and 40; FY
/// 2027-28 buys 30 at 20.00 and sells 60; FY 2028-29 buys 20 at 18.00 and sells 10; FY 2030-31
/// buys 10 at 20.00.
fn five_years() -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 05 - 01), 50, 0, 60_000),
        mv(2, date!(2026 - 06 - 01), 0, 120, 0),
        mv(3, date!(2026 - 07 - 01), 80, 0, 120_000),
        mv(4, date!(2026 - 08 - 01), 0, 40, 0),
        mv(5, date!(2027 - 05 - 01), 30, 0, 60_000),
        mv(6, date!(2027 - 06 - 01), 0, 60, 0),
        mv(7, date!(2028 - 05 - 01), 20, 0, 36_000),
        mv(8, date!(2028 - 06 - 01), 0, 10, 0),
        mv(9, date!(2030 - 05 - 01), 10, 0, 20_000),
    ]
}

#[test]
fn each_year_opens_with_the_last_years_closing_value() {
    let it = item(&[(100, 10)]);
    let at = |on: Date| shown(&average_cost(&it, &five_years(), to(on)).unwrap());
    // derived, FY 2026-27: 1,000.00 + 600.00 + 1,200.00 = 2,800.00 for 230; 230 - 160 = 70 left:
    // 70 x 2,800 / 230 = 852.1739 -> 852.17.
    assert_eq!(at(date!(2027 - 03 - 31)), (Decimal::from(70), 85_217));
    // FY 2027-28: 852.17 + 600.00 = 1,452.17 for 100 (one pool since the books began would give
    // 100 x 3,400 / 260 = 1,307.69).
    assert_eq!(at(date!(2027 - 05 - 31)), (Decimal::from(100), 145_217));
    // 60 sold: 40 x 1,452.17 / 100 = 580.868 -> 580.87 (one pool: 523.08).
    assert_eq!(at(date!(2028 - 03 - 31)), (Decimal::from(40), 58_087));
    // FY 2028-29: 580.87 + 360.00 = 940.87 for 60; 50 left: 50 x 940.87 / 60 = 784.0583 -> 784.06.
    assert_eq!(at(date!(2029 - 03 - 31)), (Decimal::from(50), 78_406));
    // FY 2029-30 has no movement: the value stands.
    assert_eq!(at(date!(2030 - 03 - 31)), (Decimal::from(50), 78_406));
    // FY 2030-31: 784.06 + 200.00 = 984.06 for 60.
    assert_eq!(at(date!(2031 - 03 - 31)), (Decimal::from(60), 98_406));
}

#[test]
fn consumption_over_the_years_is_everything_bought_less_what_is_left() {
    // derived: 1,000.00 + 600.00 + 1,200.00 + 600.00 + 360.00 = 3,760.00 in to March 2029, less
    // the 784.06 left = 2,975.94.
    let c = average_consumption(
        &item(&[(100, 10)]),
        &five_years(),
        to(date!(2029 - 03 - 31)),
    )
    .unwrap();
    assert_eq!(c, Paise::new(297_594));
}

#[test]
fn goods_sold_last_year_come_back_at_last_years_rate() {
    // derived: FY 2026-27 buys 10 at 100.00 and sells all 10, so the year closes with nothing.
    // 2 come back in April 2027 at 150.00 each: they cost 100.00 each, 200.00.
    let mut moves = vec![
        mv(1, date!(2026 - 05 - 01), 10, 0, 100_000),
        mv(2, date!(2026 - 06 - 01), 0, 10, 150_000),
        StockMove {
            customer_return: true,
            ..mv(3, date!(2027 - 04 - 10), 2, 0, 30_000)
        },
        mv(4, date!(2027 - 05 - 10), 10, 0, 130_000),
    ];
    let it = item(&[]);
    let v = average_cost(&it, &moves, to(date!(2027 - 04 - 30))).unwrap();
    assert_eq!(shown(&v), (Decimal::from(2), 20_000));
    // 10 more at 130.00 = 1,300.00 do not change what those 2 cost: 1,300.00 + 200.00 = 1,500.00.
    let v = average_cost(&it, &moves, to(date!(2028 - 03 - 31))).unwrap();
    assert_eq!(shown(&v), (Decimal::from(12), 150_000));
    // Once 3 are sold in the year its returns are within its sales: 3 - 2 = 1 issued of the 10
    // bought, 9 left at 130.00 = 1,170.00.
    moves.push(mv(5, date!(2027 - 06 - 10), 0, 3, 45_000));
    let v = average_cost(&it, &moves, to(date!(2028 - 03 - 31))).unwrap();
    assert_eq!(shown(&v), (Decimal::from(9), 117_000));
}

#[test]
fn a_year_that_closes_below_zero_is_covered_by_the_next_purchases() {
    // derived: FY 2026-27 buys 5 at 10.00 and sells 8 (3 short from 10 June). FY 2027-28 buys 10 at
    // 20.00 = 200.00: 3 cover the shortage and 7 are left at 20.00 = 140.00, provisional from the
    // first day below zero. FIFO gives the same (`t4_fifo`).
    let moves = [
        mv(1, date!(2026 - 05 - 01), 5, 0, 5_000),
        mv(2, date!(2026 - 06 - 10), 0, 8, 0),
        mv(3, date!(2027 - 05 - 01), 10, 0, 20_000),
    ];
    let v = average_cost(&item(&[]), &moves, to(date!(2028 - 03 - 31))).unwrap();
    assert_eq!(shown(&v), (Decimal::from(7), 14_000));
    assert_eq!(
        v.status,
        ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
            item: ITEM,
            date: date!(2026 - 06 - 10),
        })
    );
}

#[test]
fn a_bill_difference_of_a_later_year_goes_to_that_years_pool() {
    // derived: 100 received at 120.00 = 12,000.00 in March 2027, 60 delivered: 40 left for
    // 4,800.00 at the year end. The bill of April 2027 is 200.00 more: 5,000.00 for 40.
    let bill = [PoolAdjustment {
        date: date!(2027 - 04 - 10),
        qty_off: Qty::ZERO,
        value: Paise::new(20_000),
    }];
    let mut moves = vec![
        mv(1, date!(2027 - 03 - 01), 100, 0, 1_200_000),
        mv(2, date!(2027 - 03 - 05), 0, 60, 0),
    ];
    let it = item(&[]);
    let at = |moves: &[StockMove], on: Date| {
        shown(&average_cost_adjusted(&it, moves, &bill, to(on)).unwrap())
    };
    assert_eq!(
        at(&moves, date!(2027 - 03 - 31)),
        (Decimal::from(40), 480_000)
    );
    assert_eq!(
        at(&moves, date!(2027 - 04 - 30)),
        (Decimal::from(40), 500_000)
    );
    // With all 100 delivered in March there is no stock for the difference: nil, and the 5 bought
    // later at 130.00 are 650.00.
    moves.push(mv(3, date!(2027 - 03 - 06), 0, 40, 0));
    moves.push(mv(4, date!(2027 - 05 - 01), 5, 0, 65_000));
    assert_eq!(at(&moves, date!(2027 - 04 - 30)), (Decimal::ZERO, 0));
    assert_eq!(
        at(&moves, date!(2027 - 05 - 31)),
        (Decimal::from(5), 65_000)
    );
}
