//! Round s111: closing values with goods returned to suppliers, worked by hand.
//!
//! Provenance: `derived`, by hand, from the readings in `ledgerly_stock::returns`: A, the return is
//! an issue at the method's cost; B, the quantity and the note's amount come off a purchase that can
//! have held the goods, each of them being a reading. The value is shown when all agree to the
//! paisa. FIFO takes the oldest layer first and closes each financial year into one layer
//! (`ledgerly_stock::fifo`). Amounts are paise; "10 / 1,000.00" is ten pieces for 1,000.00.
#![allow(clippy::unwrap_used, reason = "tests may unwrap")]

use std::collections::BTreeSet;

use ledgerly_core::{
    Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{OpeningStock, StockItem, StockMove, ValuationMethod, VoucherStatus};
use ledgerly_stock::StockError;
use ledgerly_stock::avg::average_cost_adjusted;
use ledgerly_stock::other_methods::value_item;
use ledgerly_stock::returns::{ItemReturns, PriceCut, value_with_returns};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);
const FIFO: ValuationMethod = ValuationMethod::Fifo;
const LAST: ValuationMethod = ValuationMethod::LastPurchaseCost;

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

/// A movement of `qty` for `rupees`, in when positive.
fn mv(v: u64, on: Date, qty: i64, rupees: i64) -> StockMove {
    StockMove {
        voucher: VoucherId(v),
        date: on,
        item: ITEM,
        godown: GodownId(1),
        batch: None,
        qty_in: Qty(Decimal::from(qty.max(0))),
        qty_out: Qty(Decimal::from((-qty).max(0))),
        value: Paise::new(rupees * 100),
        status: VoucherStatus::Regular,
        customer_return: false,
    }
}

/// The value at `as_of` of `moves`, of which the vouchers `notes` are debit notes and every other
/// receipt is a purchase.
fn value(
    it: &StockItem,
    moves: &[StockMove],
    notes: &[u64],
    cuts: Vec<PriceCut>,
    as_of: Date,
) -> Result<Paise, StockError> {
    let from = date!(2026 - 04 - 01);
    let period = Period::new(from, as_of).unwrap();
    let purchases: BTreeSet<VoucherId> = moves
        .iter()
        .filter(|m| !m.qty_in.0.is_zero())
        .map(|m| m.voucher)
        .collect();
    let mut held = ItemReturns::new(&purchases, as_of);
    held.from = Some(from);
    held.cuts = cuts;
    for note in notes {
        held.notes
            .insert(VoucherId(*note), format!("debit note DN/{note}"));
    }
    value_with_returns(it, moves, &held, |shown, own, extra| {
        match shown.valuation {
            ValuationMethod::AverageCost => average_cost_adjusted(shown, own, extra, period),
            ValuationMethod::Fifo
            | ValuationMethod::LastPurchaseCost
            | ValuationMethod::StandardCost => value_item(shown, own, period),
        }
    })
    .map(|v| v.value)
}

fn cut(rupees: i64, on: Date, voucher: u64) -> PriceCut {
    PriceCut {
        name: format!("debit note DN/{voucher}"),
        amount: Paise::new(rupees * 100),
        on: Some((on, VoucherId(voucher))),
    }
}

/// 10 / 1,000.00, 10 / 1,200.00, 5 back for 600.00, 15 sold, 8 / 1,040.00.
fn sold_out_then_bought() -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 04 - 05), 10, 1_000),
        mv(2, date!(2026 - 04 - 10), 10, 1_200),
        mv(3, date!(2026 - 04 - 12), -5, 600),
        mv(4, date!(2026 - 04 - 15), -15, 3_000),
        mv(5, date!(2026 - 04 - 20), 8, 1_040),
    ]
}

#[test]
fn a_return_whose_goods_are_all_sold_since_changes_nothing() {
    // derived: 20 bought, 5 returned, 15 sold: nothing is left on 15 Apr in any reading, so the
    // stock is the 8 bought on 20 Apr at their cost, 1,040.00, under FIFO; the last purchase is
    // the same one, 8 x 130.00 = 1,040.00.
    for method in [FIFO, LAST] {
        let shown = value(
            &item(method, &[]),
            &sold_out_then_bought(),
            &[3],
            vec![],
            date!(2026 - 04 - 30),
        );
        assert_eq!(shown.unwrap(), Paise::new(104_000), "{method:?}");
    }
    // derived: on 12 Apr, before the sale, the readings differ under FIFO. A: 5 / 500.00 + 10 /
    // 1,200.00 = 1,700.00; B off the first: 5 / 400.00 + 10 / 1,200.00 = 1,600.00.
    let err = value(
        &item(FIFO, &[]),
        &sold_out_then_bought(),
        &[3],
        vec![],
        date!(2026 - 04 - 12),
    )
    .unwrap_err()
    .to_string();
    for part in [
        "debit note DN/3",
        "'Widget'",
        "1700.00",
        "1600.00",
        "100.00 apart",
    ] {
        assert!(err.contains(part), "{part}: {err}");
    }
}

#[test]
fn an_amount_no_old_purchase_could_give_does_not_matter_once_its_goods_are_sold() {
    // derived: 5 / 500.00 all sold, then 10 / 1,200.00 and 5 back for 600.00. A: 5 left of the
    // second, 600.00. B off the second: 5 / 600.00. B off the first: 600.00 cannot come off 500.00,
    // but the five sold then came out of the second purchase and later goods than the first have
    // gone, so none of the first is in stock and what it cost is in no closing value: 5 x 120.00 =
    // 600.00. Until round s111 this was refused.
    let moves = [
        mv(1, date!(2026 - 04 - 05), 5, 500),
        mv(2, date!(2026 - 04 - 06), -5, 900),
        mv(3, date!(2026 - 04 - 10), 10, 1_200),
        mv(4, date!(2026 - 04 - 12), -5, 600),
    ];
    let at = date!(2026 - 04 - 30);
    let shown = value(&item(FIFO, &[]), &moves, &[4], vec![], at).unwrap();
    assert_eq!(shown, Paise::new(60_000));
    // derived: last purchase cost: the last receipt is at 120.00 whole or halved: 5 x 120.00.
    let shown = value(&item(LAST, &[]), &moves, &[4], vec![], at).unwrap();
    assert_eq!(shown, Paise::new(60_000));
}

/// 60 purchases of 5, the first 40 at 90.00 or 110.00 a piece and the last 20 at 100.00; the
/// first 200 pieces sold; then a return of each quantity in `back` at 100.00 a piece.
fn sixty_purchases(back: &[i64]) -> (Vec<StockMove>, Vec<u64>) {
    let mut moves: Vec<StockMove> = (1..=60_i64)
        .map(|n| {
            let price = match n {
                1..=40 if n % 2 == 0 => 90,
                1..=40 => 110,
                _ => 100,
            };
            mv(n.unsigned_abs(), date!(2026 - 04 - 05), 5, 5 * price)
        })
        .collect();
    moves.push(mv(100, date!(2026 - 04 - 20), -200, 30_000));
    let mut notes = Vec::new();
    for (voucher, qty) in (101..).zip(back) {
        moves.push(mv(voucher, date!(2026 - 04 - 25), -qty, qty * 100));
        notes.push(voucher);
    }
    (moves, notes)
}

#[test]
fn three_returns_over_sixty_purchases_are_worked_out_in_full() {
    // derived: 300 bought, 200 sold, 1 + 2 + 3 = 6 returned: 94 left. The 200 sold are the 40
    // purchases at 90.00 and 110.00 when no return comes off those, and 6 fewer of them otherwise,
    // the rest being of the next purchases; either way every piece left was bought at 100.00, and a
    // return at 100.00 leaves a purchase at 100.00 as it was: 94 x 100.00 = 9,400.00. Sixty
    // places for each of three returns are up to 216,000 readings, past the 2,500 tried before
    // round s111.
    let (moves, notes) = sixty_purchases(&[1, 2, 3]);
    let at = date!(2026 - 04 - 30);
    for method in [FIFO, LAST] {
        let shown = value(&item(method, &[]), &moves, &notes, vec![], at).unwrap();
        assert_eq!(shown, Paise::new(940_000), "{method:?}");
    }
    // derived: as above with two pieces returned at 100.00 and one at 95.00: taken off a purchase
    // in stock that one leaves 5.00 more in it than its goods cost, so the readings differ.
    let (mut moves, notes) = sixty_purchases(&[1, 1, 1]);
    if let Some(last) = moves.last_mut() {
        last.value = Paise::new(9_500);
    }
    let err = value(&item(FIFO, &[]), &moves, &notes, vec![], at).unwrap_err();
    assert!(err.to_string().contains("5.00 apart"), "{err}");
}

#[test]
fn past_the_step_limit_the_item_is_refused_and_not_guessed() {
    // derived: sixteen returns, each of its own quantity, have at least 2^16 = 65,536 different
    // sets placed so far, over each of 20 purchases that can hold every one of them: more than the
    // 500,000 steps. The purchases are of 200, at 90.00 and 110.00 (all sold) and then 100.00, so
    // the readings tried first agree and only the full working could tell.
    let mut moves: Vec<StockMove> = (1..=40_i64)
        .map(|n| {
            let price = match n {
                1..=20 if n % 2 == 0 => 90,
                1..=20 => 110,
                _ => 100,
            };
            mv(n.unsigned_abs(), date!(2026 - 04 - 05), 200, 200 * price)
        })
        .collect();
    moves.push(mv(100, date!(2026 - 04 - 20), -4_000, 600_000));
    let mut notes = Vec::new();
    for (voucher, qty) in (101..).zip(1..=16_i64) {
        moves.push(mv(voucher, date!(2026 - 04 - 25), -qty, qty * 100));
        notes.push(voucher);
    }
    let at = date!(2026 - 04 - 30);
    let err = value(&item(FIFO, &[]), &moves, &notes, vec![], at).unwrap_err();
    assert!(err.to_string().contains("too many purchases"), "{err}");
}

/// Year one: 10 / 1,000.00, 2 back for 250.00, 3 sold, 10 / 1,200.00. Year two: `sold` sold, then
/// 4 / 520.00.
fn over_a_year_end(sold: i64) -> Vec<StockMove> {
    vec![
        mv(1, date!(2026 - 04 - 05), 10, 1_000),
        mv(2, date!(2026 - 04 - 20), -2, 250),
        mv(3, date!(2026 - 05 - 10), -3, 450),
        mv(4, date!(2027 - 03 - 01), 10, 1_200),
        mv(5, date!(2027 - 05 - 01), -sold, 3_000),
        mv(6, date!(2027 - 06 - 01), 4, 520),
    ]
}

#[test]
fn a_return_of_last_year_matters_until_last_years_closing_stock_is_sold() {
    // derived, 31 Mar 2027. A: 2 and 3 leave the first ten, 5 / 500.00, and 10 / 1,200.00 =
    // 1,700.00. B off the first purchase: 8 / 750.00, three sold cost 750.00 x 3 / 8 = 281.25,
    // 5 / 468.75, and 1,200.00 = 1,668.75. 31.25 apart.
    let fifo = item(FIFO, &[]);
    let year_end = date!(2027 - 03 - 31);
    let err = value(&fifo, &over_a_year_end(15), &[2], vec![], year_end).unwrap_err();
    assert!(err.to_string().contains("31.25 apart"), "{err}");
    // derived, 31 Mar 2028, all 15 sold in May: the stock is 4 / 520.00 in every reading.
    let later = date!(2028 - 03 - 31);
    let shown = value(&fifo, &over_a_year_end(15), &[2], vec![], later).unwrap();
    assert_eq!(shown, Paise::new(52_000));
    // derived, one of the fifteen left: the year opened with one layer. A: 1,700.00, 14 of 15
    // cost 1,586.67, 113.33 left; B: 1,668.75, 14 of 15 cost 1,557.50, 111.25 left. 2.08 apart,
    // 633.33 and 631.25 with the 520.00.
    let err = value(&fifo, &over_a_year_end(14), &[2], vec![], later)
        .unwrap_err()
        .to_string();
    for part in ["633.33", "631.25", "2.08 apart", "debit note DN/2"] {
        assert!(err.contains(part), "{part}: {err}");
    }
    // derived: last purchase cost: 4 left at 130.00, or 5 with one more, bought after the return.
    let last = item(LAST, &[]);
    let shown = value(&last, &over_a_year_end(14), &[2], vec![], later).unwrap();
    assert_eq!(shown, Paise::new(65_000));
}

#[test]
fn last_years_goods_returned_this_year_at_the_one_price_paid() {
    // derived: 10 / 1,000.00 in 2026-27, 4 sold; in 2027-28 2 go back for 200.00. 4 left at
    // 100.00 = 400.00 under each method: average A: the year opens 6 / 600.00, 4 x 100.00; B: 4 /
    // 400.00.
    let moves = [
        mv(1, date!(2026 - 04 - 05), 10, 1_000),
        mv(2, date!(2026 - 05 - 10), -4, 600),
        mv(3, date!(2027 - 04 - 10), -2, 200),
    ];
    for method in [FIFO, LAST, ValuationMethod::AverageCost] {
        let shown = value(
            &item(method, &[]),
            &moves,
            &[3],
            vec![],
            date!(2027 - 04 - 30),
        );
        assert_eq!(shown.unwrap(), Paise::new(40_000), "{method:?}");
    }
}

#[test]
fn a_price_cut_on_goods_all_sold_is_in_no_closing_value() {
    // derived: 10 / 1,000.00 on 5 Apr, 50.00 allowed on it on 8 Apr, all 10 sold on 10 Apr, 5 /
    // 600.00 on 12 Apr. The cut lowers the cost of goods that are gone, or is an expense; the stock
    // is 5 / 600.00 under FIFO, and 5 x 120.00 = 600.00 at the last purchase's rate.
    let moves = |sold: i64| {
        vec![
            mv(1, date!(2026 - 04 - 05), 10, 1_000),
            mv(3, date!(2026 - 04 - 10), -sold, 1_500),
            mv(4, date!(2026 - 04 - 12), 5, 600),
        ]
    };
    let at = date!(2026 - 04 - 30);
    let cuts = || vec![cut(50, date!(2026 - 04 - 08), 2)];
    for method in [FIFO, LAST] {
        let shown = value(&item(method, &[]), &moves(10), &[], cuts(), at);
        assert_eq!(shown.unwrap(), Paise::new(60_000), "{method:?}");
    }
    // derived, nine sold. An expense: 1 / 100.00 + 600.00 = 700.00. Off the purchase: 10 /
    // 950.00, nine cost 855.00, 95.00 + 600.00 = 695.00. Refused under FIFO, naming the note; at the
    // last purchase's rate the six left are 6 x 120.00 = 720.00 either way.
    let err = value(&item(FIFO, &[]), &moves(9), &[], cuts(), at)
        .unwrap_err()
        .to_string();
    for part in [
        "debit note DN/2",
        "'Widget'",
        "700.00",
        "695.00",
        "5.00 apart",
    ] {
        assert!(err.contains(part), "{part}: {err}");
    }
    let shown = value(&item(LAST, &[]), &moves(9), &[], cuts(), at).unwrap();
    assert_eq!(shown, Paise::new(72_000));
}

#[test]
fn a_price_cut_before_any_purchase_is_of_the_first_one() {
    // derived (Stock Items FAQ, "the value will get adjusted with first purchase"): the note is
    // dated before the only purchase, 10 / 1,000.00, which is then its first purchase: 1,000.00 as
    // an expense or 950.00 off it. Refused, not taken as an expense because the dates do not fit.
    let moves = [mv(2, date!(2026 - 04 - 10), 10, 1_000)];
    let cuts = vec![cut(50, date!(2026 - 04 - 08), 1)];
    let err = value(&item(FIFO, &[]), &moves, &[], cuts, date!(2026 - 04 - 30))
        .unwrap_err()
        .to_string();
    assert!(err.contains("50.00 apart"), "{err}");
}

#[test]
fn an_opening_stock_with_no_exact_rate_left_is_still_valued() {
    // derived: opening 4 at 0.3325 = 1.33. One goes back for 0.33. A: a quarter of 1.33 is 0.3325,
    // 0.33 to the paisa, so 1.00 is left. B: 3 / 1.00. A third of a rupee is no exact rate a piece, and
    // none is needed.
    let mut it = item(FIFO, &[(4, 1)]);
    if let Some(row) = it.opening.first_mut() {
        row.rate = Rate(Decimal::new(3_325, 4));
    }
    let mut back = mv(2, date!(2026 - 04 - 10), -1, 0);
    back.value = Paise::new(33);
    let at = date!(2026 - 04 - 30);
    let shown = value(&it, &[back], &[2], vec![], at).unwrap();
    assert_eq!(shown, Paise::new(100));
    // derived: opening 4 at 100.00 and 3 bought for 300.01, 2 back for 200.00. FIFO, A: 2 / 200.00 +
    // 300.01 = 500.01; off the opening the same; off the purchase: 1 / 100.01 + 400.00 = 500.01.
    let mut buy = mv(1, date!(2026 - 04 - 05), 3, 0);
    buy.value = Paise::new(30_001);
    back = mv(2, date!(2026 - 04 - 10), -2, 200);
    let it = item(FIFO, &[(4, 100)]);
    let shown = value(&it, &[buy, back], &[2], vec![], at).unwrap();
    assert_eq!(shown, Paise::new(50_001));
}

#[test]
fn a_return_from_several_purchases_at_different_prices_is_refused_while_they_are_in_stock() {
    // derived: 10 at 100.00 and 10 at 120.00, 15 back for 1,650.00. No one purchase held 15, and how
    // the amount divides between two prices is not in the books.
    let moves = [
        mv(1, date!(2026 - 04 - 05), 10, 1_000),
        mv(2, date!(2026 - 04 - 10), 10, 1_200),
        mv(3, date!(2026 - 04 - 20), -15, 1_650),
    ];
    for method in [FIFO, LAST] {
        let err = value(
            &item(method, &[]),
            &moves,
            &[3],
            vec![],
            date!(2026 - 04 - 30),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("more than any one purchase holds"),
            "{err}"
        );
    }
}
