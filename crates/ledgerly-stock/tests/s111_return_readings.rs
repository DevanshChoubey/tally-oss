//! Round s111: every reading of random small histories tried one by one, against the working of
//! `ledgerly_stock::returns`, which never lists them.
//!
//! Provenance: `derived`. The readings are written out here from their definition: each return (and
//! each amount-only note) comes whole off one place that can have held it, and the item is valued
//! with what is left. FIFO is `ledgerly_stock::fifo` over those reduced purchases (its own figures
//! are pinned by hand in `t4_fifo.rs`); last purchase cost is worked out here in whole numbers.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeSet;

use ledgerly_core::{
    BatchId, Date, Decimal, GodownId, Paise, Period, Qty, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{
    OpeningStock, StandardCost, StockItem, StockMove, ValuationMethod, VoucherStatus,
};
use ledgerly_stock::other_methods::value_item;
use ledgerly_stock::returns::{ItemReturns, PriceCut, value_with_returns};
use proptest::prelude::*;
use time::Duration;
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);
const BEGIN: Date = date!(2025 - 04 - 01);
const STANDARD: i64 = 77;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Buy,
    Sell,
    SendBack,
    CustomerBack,
    Cut,
}

#[derive(Debug, Clone, Copy)]
struct Event {
    kind: Kind,
    voucher: u64,
    on: Date,
    qty: i64,
    /// Paise.
    value: i64,
    batch: Option<u64>,
}

/// A place: an opening row (no event) or a purchase, with what is left of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    came: Option<(Date, u64)>,
    batch: Option<u64>,
    qty: i64,
    value: i64,
}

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
            .map(|(qty, paise)| OpeningStock {
                godown: GodownId(1),
                batch: None,
                qty: Qty(Decimal::from(*qty)),
                rate: Rate(Decimal::new(*paise, 2)),
            })
            .collect(),
        standard_costs: vec![StandardCost {
            from: date!(2020 - 04 - 01),
            rate: Rate(Decimal::from(STANDARD)),
        }],
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn mv(e: &Event) -> StockMove {
    let comes_in = matches!(e.kind, Kind::Buy | Kind::CustomerBack);
    let qty = |yes: bool| Qty(Decimal::from(if yes { e.qty } else { 0 }));
    StockMove {
        voucher: VoucherId(e.voucher),
        date: e.on,
        item: ITEM,
        godown: GodownId(1),
        batch: e.batch.map(BatchId),
        qty_in: qty(comes_in),
        qty_out: qty(!comes_in),
        value: Paise::new(e.value),
        status: VoucherStatus::Regular,
        customer_return: e.kind == Kind::CustomerBack,
    }
}

/// `a x b / c` to the nearest whole, halves away from zero; `c` is above zero.
fn share(a: i64, b: i64, c: i64) -> i64 {
    let (a, b, c) = (i128::from(a), i128::from(b), i128::from(c));
    let twice = 2 * a * b;
    let nearest = if twice >= 0 {
        (twice + c) / (2 * c)
    } else {
        -((-twice + c) / (2 * c))
    };
    i64::try_from(nearest).unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Figure {
    Value(i64),
    /// A place lacks the amount, and the value depends on it.
    Unknown,
    /// A place is left with an amount and no goods: whether that matters is a question of words.
    Leftover,
}

fn fifo_of(places: &[Place], others: &[StockMove], as_of: Date) -> i64 {
    let mut moves: Vec<StockMove> = Vec::new();
    for p in places.iter().filter(|p| p.qty > 0) {
        // Opening stock is the first layer of the first year, as a receipt on its first day is.
        let (on, voucher) = p.came.unwrap_or((BEGIN, 0));
        moves.push(mv(&Event {
            kind: Kind::Buy,
            voucher,
            on,
            qty: p.qty,
            value: p.value,
            batch: None,
        }));
    }
    moves.extend(others.iter().copied());
    moves.sort_by_key(|m| (m.date, m.voucher));
    let period = Period::new(BEGIN, as_of).unwrap();
    let it = item(ValuationMethod::Fifo, &[]);
    value_item(&it, &moves, period).unwrap().value.get()
}

fn fifo_figure(places: &[Place], others: &[StockMove], as_of: Date) -> Figure {
    if places.iter().any(|p| p.qty == 0 && p.value != 0) {
        return Figure::Leftover;
    }
    let with = |cost: i64| {
        let mut costed = places.to_vec();
        for p in costed.iter_mut().filter(|p| p.value < 0) {
            p.value = cost;
        }
        fifo_of(&costed, others, as_of)
    };
    let (free, dear) = (with(0), with(100_000_000));
    if free == dear {
        Figure::Value(free)
    } else {
        Figure::Unknown
    }
}

fn last_cost_figure(places: &[Place], closing: i64) -> Figure {
    let mut free = false;
    for p in places.iter().rev().filter(|p| p.came.is_some()) {
        if p.value < 0 {
            return Figure::Unknown;
        }
        if p.qty == 0 && p.value != 0 {
            return Figure::Unknown;
        }
        if p.value > 0 {
            return Figure::Value(share(p.value, closing, p.qty));
        }
        free |= p.qty > 0;
    }
    if free {
        return Figure::Value(0);
    }
    let opening = || places.iter().filter(|p| p.came.is_none());
    if opening().any(|p| p.value < 0 || (p.qty == 0 && p.value != 0)) {
        return Figure::Leftover;
    }
    let qty: i64 = opening().map(|p| p.qty).sum();
    let value: i64 = opening().map(|p| p.value).sum();
    if qty > 0 {
        Figure::Value(share(value, closing, qty))
    } else if closing > 0 {
        Figure::Value(closing * STANDARD * 100)
    } else {
        Figure::Unknown
    }
}

/// Every way to take `offs` off `places`, each whole off one place that can have held it.
fn all_ways(places: Vec<Place>, offs: &[Event], out: &mut BTreeSet<Vec<Place>>) {
    let Some((off, rest)) = offs.split_first() else {
        out.insert(places);
        return;
    };
    let first = places.iter().position(|p| p.came.is_some());
    for at in 0..places.len() {
        let p = &places[at];
        let before = p.came.is_none_or(|c| c < (off.on, off.voucher));
        let cut = off.kind == Kind::Cut;
        let batch = cut || off.batch.is_none() || p.batch == off.batch;
        let qty = if cut { 0 } else { off.qty };
        if (before || (cut && first == Some(at))) && batch && p.qty >= qty && (cut || p.qty > 0) {
            let mut next = places.clone();
            next[at].qty -= qty;
            next[at].value -= off.value;
            all_ways(next, rest, out);
        }
    }
}

/// The figure of every reading, and whether some notes could not all be placed. With goods and
/// amounts sent back, each is tried alone, with the other an issue or an expense, and then both.
fn every_figure(
    method: ValuationMethod,
    opening: &[(i64, i64)],
    events: &[Event],
    (closing, as_of): (i64, Date),
) -> (Vec<Figure>, bool) {
    let of = |kind: Kind| events.iter().filter(move |e| e.kind == kind).copied();
    let returns: Vec<Event> = of(Kind::SendBack).collect();
    let cuts: Vec<Event> = of(Kind::Cut).collect();
    let rows = opening.iter().map(|(qty, paise)| Place {
        came: None,
        batch: None,
        qty: *qty,
        value: qty * paise,
    });
    let bought = of(Kind::Buy).map(|e| Place {
        came: Some((e.on, e.voucher)),
        batch: e.batch,
        qty: e.qty,
        value: e.value,
    });
    let places: Vec<Place> = rows.chain(bought).collect();
    let mut figures = Vec::new();
    let mut unplaced = false;
    for (goods, cut) in [(true, false), (false, true), (true, true)] {
        if (goods && returns.is_empty()) || (cut && cuts.is_empty()) {
            continue;
        }
        let mut offs = Vec::new();
        let mut others: Vec<StockMove> = events
            .iter()
            .filter(|e| matches!(e.kind, Kind::Sell | Kind::CustomerBack))
            .map(mv)
            .collect();
        if goods {
            offs.extend(returns.iter().copied());
        } else {
            others.extend(returns.iter().map(mv));
        }
        if cut {
            offs.extend(cuts.iter().copied());
        }
        let mut ways = BTreeSet::new();
        all_ways(places.clone(), &offs, &mut ways);
        unplaced |= ways.is_empty();
        figures.extend(ways.iter().map(|way| match method {
            ValuationMethod::Fifo => fifo_figure(way, &others, as_of),
            ValuationMethod::LastPurchaseCost => last_cost_figure(way, closing),
            ValuationMethod::AverageCost | ValuationMethod::StandardCost => panic!("not tried"),
        }));
    }
    (figures, unplaced)
}

fn check(method: ValuationMethod, opening: &[(i64, i64)], all: &[Event], as_of: Date) {
    let events: Vec<Event> = all.iter().filter(|e| e.on <= as_of).copied().collect();
    let of = |kind: Kind| events.iter().filter(move |e| e.kind == kind);
    let it = item(method, opening);
    let moves: Vec<StockMove> = all.iter().filter(|e| e.kind != Kind::Cut).map(mv).collect();
    let purchases: BTreeSet<VoucherId> = all
        .iter()
        .filter(|e| e.kind == Kind::Buy)
        .map(|e| VoucherId(e.voucher))
        .collect();
    let mut held = ItemReturns::new(&purchases, as_of);
    held.from = Some(BEGIN);
    for e in of(Kind::SendBack) {
        held.notes
            .insert(VoucherId(e.voucher), format!("debit note {}", e.voucher));
    }
    held.cuts = of(Kind::Cut)
        .map(|e| PriceCut {
            name: format!("debit note {}", e.voucher),
            amount: Paise::new(e.value),
            on: Some((e.on, VoucherId(e.voucher))),
        })
        .collect();
    let period = Period::new(BEGIN, as_of).unwrap();
    let live: Vec<StockMove> = moves.iter().filter(|m| m.date <= as_of).copied().collect();
    let shown = value_with_returns(&it, &moves, &held, |i, own, _| value_item(i, own, period));
    let Ok(issued) = value_item(&it, &live, period) else {
        assert!(shown.is_err(), "{shown:?}");
        return;
    };
    let value = issued.value.get();
    let shown = shown.map(|v| v.value.get());
    let (returns, cuts): (Vec<Event>, Vec<Event>) = (
        of(Kind::SendBack).copied().collect(),
        of(Kind::Cut).copied().collect(),
    );
    let had_goods = !opening.is_empty() || of(Kind::Buy).next().is_some();
    if issued.qty.0.is_zero() && !had_goods {
        // A cut or a return with nothing it can be for may be refused; it is never worth a rupee.
        assert_eq!(shown.unwrap_or(0), 0);
        return;
    }
    if issued.qty.0.is_zero() || (returns.is_empty() && cuts.is_empty()) {
        assert_eq!(shown.unwrap(), value);
        return;
    }
    let closing = i64::try_from(issued.qty.0).unwrap();
    let (figures, unplaced) = every_figure(method, opening, &events, (closing, as_of));
    if figures
        .iter()
        .any(|f| *f == Figure::Unknown || matches!(f, Figure::Value(v) if *v != value))
    {
        assert!(shown.is_err(), "{shown:?} but {value} and {figures:?}");
    } else if unplaced || figures.contains(&Figure::Leftover) {
        if let Ok(v) = shown {
            assert_eq!(v, value);
        }
    } else {
        assert_eq!(shown.unwrap(), value, "{figures:?}");
    }
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        5 => Just(Kind::Buy),
        4 => Just(Kind::Sell),
        3 => Just(Kind::SendBack),
        1 => Just(Kind::CustomerBack),
        1 => Just(Kind::Cut),
    ]
}

/// Prices that often agree, and some whose shares do not come to whole paise.
fn price() -> impl Strategy<Value = i64> {
    prop_oneof![6 => Just(100_i64), 1 => Just(101_i64), 1 => Just(37_i64)]
}

type Raw = (Kind, i64, i64, i64, i64, Option<u64>);

fn raw() -> impl Strategy<Value = Raw> {
    (
        kind(),
        1_i64..6,
        price(),
        0_i64..120,
        prop_oneof![9 => Just(0_i64), 1 => Just(1_i64)],
        prop_oneof![5 => Just(None), 1 => Just(Some(1_u64)), 1 => Just(Some(2_u64))],
    )
}

fn events(raw: &[Raw]) -> Vec<Event> {
    let mut on = BEGIN;
    let mut placed = 0;
    let mut out = Vec::new();
    for (voucher, (kind, qty, price, gap, more, batch)) in (1_u64..).zip(raw) {
        on = on.checked_add(Duration::days(*gap)).unwrap();
        // At most three things to place, so that every way can be listed.
        let mut kind = *kind;
        if matches!(kind, Kind::SendBack | Kind::Cut) {
            placed += 1;
            if placed > 3 {
                kind = Kind::Sell;
            }
        }
        out.push(Event {
            kind,
            voucher,
            on,
            qty: *qty,
            value: if kind == Kind::Cut {
                *qty
            } else {
                qty * price + more
            },
            batch: *batch,
        });
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_value_is_shown_exactly_when_every_reading_agrees(
        opening in proptest::collection::vec((1_i64..6, price()), 0..3),
        raw in proptest::collection::vec(raw(), 2..10),
        last in any::<bool>(),
    ) {
        let method = if last {
            ValuationMethod::LastPurchaseCost
        } else {
            ValuationMethod::Fifo
        };
        let events = events(&raw);
        // At the end, at the first year end, and on the day of the middle movement.
        let middle = events[events.len() / 2].on;
        for as_of in [date!(2028 - 03 - 31), date!(2026 - 03 - 31), middle] {
            check(method, &opening, &events, as_of);
        }
    }
}
