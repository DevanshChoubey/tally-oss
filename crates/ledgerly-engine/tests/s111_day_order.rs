//! Round s111: the order of the vouchers of a date, read for the sequences whose counters fall
//! only, is the order read for every sequence.
//!
//! Provenance: `derived` from the rule in `day_order.rs`: on one date the vouchers of a type and
//! series, put in the order of their counters, take the places the same vouchers held in the order
//! they were saved. The reference below does exactly that for every date, as the first version did.
#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap and panic (engineering rule B2)"
)]

mod s26_fixture;

use std::collections::BTreeMap;

use ledgerly_core::{Date, Paise, SignedAmount, VoucherId};
use ledgerly_engine::day_order::DayOrder;
use ledgerly_model::{Books, NumberingMethod};
use s26_fixture::{BANK, SALES, T_RECEIPT, T_SALES, books, line, voucher};
use time::macros::date;

/// The counter of a number that is one.
fn counter(number: &str) -> Option<u64> {
    number.parse().ok()
}

/// Forty vouchers of two types over four dates, numbered `number(id)`.
fn numbered(number: impl Fn(u64) -> String) -> Books {
    let mut b = books();
    for kind in [T_RECEIPT, T_SALES] {
        let numbering = &mut b.masters.voucher_types.get_mut(&kind).unwrap().numbering;
        numbering.method = NumberingMethod::Automatic;
    }
    let start = date!(2021 - 05 - 01);
    let one = Paise::new(100);
    let mut all = BTreeMap::new();
    for id in 1..=40_u64 {
        let kind = if id % 3 == 0 { T_RECEIPT } else { T_SALES };
        let on = start + time::Duration::days(i64::try_from(id % 4).unwrap());
        let lines = vec![
            line(BANK, SignedAmount::dr(one), Vec::new()),
            line(SALES, SignedAmount::cr(one), Vec::new()),
        ];
        let mut v = voucher(id, kind, on, lines);
        v.number = Some(number(id).into());
        all.insert(v.id, v);
    }
    b.vouchers = all.into();
    b
}

/// Every voucher's key, by the rule done in full.
fn reference(b: &Books) -> BTreeMap<VoucherId, (Date, VoucherId)> {
    let mut groups: BTreeMap<_, Vec<(u64, VoucherId)>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for v in b.vouchers.values() {
        out.insert(v.id, (v.date, v.id));
        if let Some(n) = counter(v.number.as_deref().unwrap()) {
            groups
                .entry((v.date, v.type_id))
                .or_default()
                .push((n, v.id));
        }
    }
    for members in groups.values() {
        let mut ranked = members.clone();
        ranked.sort_unstable();
        for ((_, place), (_, id)) in members.iter().zip(&ranked) {
            out.get_mut(id).unwrap().1 = *place;
        }
    }
    out
}

#[test]
fn the_order_is_the_same_whether_counters_rise_fall_or_are_not_there() {
    type Number = fn(u64) -> String;
    let ways: [(Number, bool); 4] = [
        (|id| id.to_string(), false),
        (|id| (100 - id).to_string(), true),
        // Repeats and falls here and there, and some are no counter.
        (|id| (id * 7 % 11).to_string(), true),
        (
            |id| match id % 5 {
                0 => format!("by hand {id}"),
                _ => (id * 13 % 17).to_string(),
            },
            true,
        ),
    ];
    for (number, moves) in ways {
        let b = numbered(number);
        let (whole, wanted) = (DayOrder::of(&b), reference(&b));
        assert_eq!(whole.moved() > 0, moves);
        let two = |d: Date| d <= date!(2021 - 05 - 02);
        let part = DayOrder::on(&b, two);
        for v in b.vouchers.values() {
            assert_eq!(whole.key(v.date, v.id), wanted[&v.id], "{:?}", v.number);
            if two(v.date) {
                assert_eq!(part.key(v.date, v.id), wanted[&v.id], "{:?}", v.number);
            }
        }
    }
}
