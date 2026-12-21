//! Round s110: FIFO over a first year with no movement, and free goods at last purchase cost.
//! Every expected value is `derived` by hand, shown in place.
#![allow(
    clippy::unwrap_used,
    reason = "integration tests may unwrap (engineering rules B2)"
)]

use ledgerly_core::{Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId};
use ledgerly_model::{
    OpeningStock, StandardCost, StockItem, StockMove, ValuationMethod, VoucherStatus,
};
use ledgerly_stock::StockError;
use ledgerly_stock::fifo::fifo;
use ledgerly_stock::other_methods::{last_purchase_cost, nothing_held, opening_valuation};
use time::Date;
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);

fn item(valuation: ValuationMethod, opening: &[(i64, i64)]) -> StockItem {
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
        valuation,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: opening
            .iter()
            .map(|(qty, rate)| OpeningStock {
                godown: GodownId(1),
                batch: None,
                qty: Qty(Decimal::from(*qty)),
                rate: Rate(Decimal::from(*rate)),
            })
            .collect(),
        standard_costs: vec![],
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn moved(voucher: u64, on: Date, qty_in: i64, qty_out: i64, rupees: i64) -> StockMove {
    StockMove {
        voucher: VoucherId(voucher),
        date: on,
        item: ITEM,
        godown: GodownId(1),
        batch: None,
        qty_in: Qty(Decimal::from(qty_in)),
        qty_out: Qty(Decimal::from(qty_out)),
        value: Paise::new(rupees * 100),
        status: VoucherStatus::Regular,
        customer_return: false,
    }
}

fn period(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

#[test]
fn fifo_closes_a_first_year_with_no_movement() {
    // derived, from the year-end rule in `ledgerly_stock::fifo` (year 1 closing with 10 @ 50 and
    // 10 @ 60 opens year 2 as 20 @ 55). The two opening lots are the opening of 2026-27, when the
    // books begin, and nothing moves in it: 10 x 50 + 10 x 60 = 1,100.00 for 20. 2027-28 opens
    // at 55.00, so a sale of 10 takes 550.00 and 10 stay for 550.00. Without the year end the
    // sale would take the first lot, 500.00, and leave 600.00.
    let it = item(ValuationMethod::Fifo, &[(10, 50), (10, 60)]);
    let sale = [moved(1, date!(2027 - 05 - 01), 0, 10, 0)];
    let v = fifo(
        &it,
        &sale,
        period(date!(2026 - 04 - 01), date!(2028 - 03 - 31)),
    )
    .unwrap();
    assert_eq!(v.qty, Qty(Decimal::from(10)));
    assert_eq!(v.value, Paise::new(55_000));
}

#[test]
fn free_goods_do_not_set_the_last_purchase_cost() {
    // derived: the costing methods page (https://help.tallysolutions.com/costing-methods/) values
    // at "the rate at which you made the last purchase". The bill of 1 June has 10 at 100.00 and
    // 2 free; the sample of 5 June is free. The last purchase is the 10 at 100.00, so the 13 held
    // are worth 1,300.00, not nothing.
    let it = item(ValuationMethod::LastPurchaseCost, &[]);
    let moves = [
        moved(1, date!(2026 - 06 - 01), 10, 0, 1_000),
        moved(1, date!(2026 - 06 - 01), 2, 0, 0),
        moved(2, date!(2026 - 06 - 05), 1, 0, 0),
    ];
    let june = period(date!(2026 - 04 - 01), date!(2026 - 06 - 30));
    let v = last_purchase_cost(&it, &moves, june).unwrap();
    assert_eq!(v.qty, Qty(Decimal::from(13)));
    assert_eq!(v.value, Paise::new(130_000));
    // Goods that were all free cost nothing.
    let v = last_purchase_cost(&it, &moves[2..], june).unwrap();
    assert_eq!(v.value, Paise::ZERO);
}

#[test]
fn opening_stock_takes_the_standard_cost_of_the_books_first_day() {
    // derived: 10 held when the books begin on 1 April 2026 and a standard cost of 50.00 from
    // that day: 500.00. A cost dated before the books is in force already and is used: 40.00
    // gives 400.00. A cost only from May says nothing about April, so it is refused.
    let begin = date!(2026 - 04 - 01);
    let before = date!(2026 - 03 - 31);
    let with = |costs: &[(Date, i64)], opening: &[(i64, i64)]| StockItem {
        standard_costs: costs
            .iter()
            .map(|(from, rate)| StandardCost {
                from: *from,
                rate: Rate(Decimal::from(*rate)),
            })
            .collect(),
        ..item(ValuationMethod::StandardCost, opening)
    };
    let held = [(10, 45)];
    let v = opening_valuation(&with(&[(begin, 50)], &held), before, begin).unwrap();
    assert_eq!((v.as_of, v.value), (before, Paise::new(50_000)));
    let older = with(&[(date!(2025 - 04 - 01), 40), (begin, 50)], &held);
    let v = opening_valuation(&older, before, begin).unwrap();
    assert_eq!(v.value, Paise::new(40_000));
    let late = with(&[(date!(2026 - 05 - 01), 50)], &held);
    assert!(matches!(
        opening_valuation(&late, before, begin),
        Err(StockError::NoStandardCost { .. })
    ));
    // Nothing held is worth nothing, with no cost at all.
    let none = with(&[], &[]);
    let v = opening_valuation(&none, before, begin).unwrap();
    assert_eq!(v.value, Paise::ZERO);
    let v = nothing_held(&none, &[], begin).unwrap().unwrap();
    assert_eq!(v.value, Paise::ZERO);
}
