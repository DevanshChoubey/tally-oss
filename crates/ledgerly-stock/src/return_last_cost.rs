//! Last purchase cost over every reading of where returned goods came from ([`crate::returns`]).
//!
//! The value is the closing quantity, the same in every reading, at the rate of the latest
//! receipt with a value. So only the lots from the latest one down to the first that is left with
//! a quantity and a value matter, and of the others only whether they can hold the returns placed
//! on none of those. The lots are walked from the latest back: a reading is settled at the first
//! lot left with a value, provided the rest can be placed on the lots before it. For that,
//! `placeable` holds for each code the number of first lots that can hold it; more lots never hold
//! less, so one number says it for every lot.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, Paise, RoundingRule, round_rupees_to_paise};
use ledgerly_model::StockItem;

use crate::StockError;
use crate::other_methods::no_rate;
use crate::return_places::{
    Bad, Budget, Choice, Codes, Left, Places, Spread, Stop, left_of, minus, overflow, plus,
};

/// What the last purchase cost of an item is worked out for.
pub(crate) struct AtLastCost<'a> {
    pub(crate) item: &'a StockItem,
    /// The closing quantity.
    pub(crate) qty: Decimal,
    pub(crate) as_of: Date,
}

impl AtLastCost<'_> {
    /// The closing quantity at the rate of `bought` for `cost`.
    fn worth(&self, cost: Paise, bought: Decimal) -> Result<Paise, StockError> {
        let rupees = cost
            .to_rupees()
            .checked_mul(self.qty)
            .and_then(|n| n.checked_div(bought))
            .ok_or_else(overflow)?;
        Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
    }

    /// The value with no receipt left to give a rate: at the opening stock's, less `off`. `None`
    /// when the amount cannot come off it.
    fn at_opening_cost(
        &self,
        places: &Places<'_>,
        off: Choice,
    ) -> Result<Option<Paise>, StockError> {
        let mut qty = minus(Decimal::ZERO, off.qty)?;
        let mut value = Paise::ZERO.checked_sub(off.value)?;
        for lot in places.lots.iter().take_while(|l| l.rank.is_none()) {
            qty = plus(qty, lot.qty)?;
            value = value.checked_add(lot.value)?;
        }
        if value.is_negative() || (qty.is_zero() && !value.is_zero()) {
            return Ok(None);
        }
        if qty.is_zero() {
            let rate = no_rate(self.item, self.qty, self.as_of)?;
            let rupees = rate.checked_mul(self.qty).ok_or_else(overflow)?;
            return Ok(Some(round_rupees_to_paise(
                rupees,
                RoundingRule::HalfUpToPaise,
            )?));
        }
        self.worth(value, qty).map(Some)
    }

    /// The value under one plan; `None` when it has none.
    pub(crate) fn of_plan(
        &self,
        places: &Places<'_>,
        plan: &[Choice],
    ) -> Result<Option<Paise>, StockError> {
        let mut free = false;
        let mut opening = Choice::NONE;
        for (lot, choice) in places.lots.iter().zip(plan).rev() {
            if lot.rank.is_none() {
                opening.qty = plus(opening.qty, choice.qty)?;
                opening.value = opening.value.checked_add(choice.value)?;
                continue;
            }
            match left_of(lot, *choice)? {
                Left::NoCost(_) => return Ok(None),
                Left::Lot(qty, value) if !value.is_zero() => {
                    return self.worth(value, qty).map(Some);
                }
                Left::Lot(qty, _) => free |= !qty.is_zero(),
            }
        }
        if free {
            return Ok(Some(Paise::ZERO));
        }
        self.at_opening_cost(places, opening)
    }

    /// The least and the greatest value over every reading; `None` when there is no reading.
    pub(crate) fn spread(
        &self,
        places: &Places<'_>,
        budget: &mut Budget,
    ) -> Result<Option<Spread>, Stop> {
        let codes = Codes::new(&places.offs).ok_or(Stop::TooMany)?;
        let placeable = placeable(places, &codes, budget)?;
        if !placeable.contains_key(&codes.full) {
            return Ok(None);
        }
        let mut out = Spread::default();
        // What is placed on the lots walked, and whether one of them is left at no value.
        let mut open: BTreeSet<(u64, bool)> = BTreeSet::from([(0, false)]);
        for (index, lot) in places.lots.iter().enumerate().rev() {
            if lot.rank.is_none() {
                break;
            }
            let mut next = BTreeSet::new();
            for (taken, free) in open {
                for choice in codes.choices(places, index, taken, budget)? {
                    let taken = taken.saturating_add(choice.code);
                    let rest = codes.full.saturating_sub(taken);
                    if placeable.get(&rest).is_none_or(|lots| *lots > index) {
                        continue;
                    }
                    match left_of(lot, choice)? {
                        Left::NoCost(_) => {
                            out.bad.get_or_insert(Bad {
                                lot: index,
                                qty: choice.qty,
                                value: choice.value,
                            });
                        }
                        Left::Lot(qty, value) if !value.is_zero() => {
                            let worth = self.worth(value, qty)?;
                            out.add(worth, worth);
                        }
                        Left::Lot(qty, _) => {
                            next.insert((taken, free || !qty.is_zero()));
                        }
                    }
                }
            }
            open = next;
        }
        for (taken, free) in open {
            self.settle_on_opening(places, &codes, (taken, free), &mut out)?;
        }
        Ok(Some(out))
    }

    /// The readings that leave no receipt with a value: the rest came off the opening stock.
    fn settle_on_opening(
        &self,
        places: &Places<'_>,
        codes: &Codes,
        (taken, free): (u64, bool),
        out: &mut Spread,
    ) -> Result<(), StockError> {
        if free {
            out.add(Paise::ZERO, Paise::ZERO);
            return Ok(());
        }
        let mut rest = Choice::NONE;
        for (kind, off) in places.offs.iter().enumerate() {
            let left = off.count.saturating_sub(codes.placed(places, taken, kind));
            for _ in 0..left {
                rest.qty = plus(rest.qty, off.qty)?;
                rest.value = rest.value.checked_add(off.value)?;
            }
        }
        match self.at_opening_cost(places, rest)? {
            Some(worth) => out.add(worth, worth),
            None => {
                out.bad.get_or_insert(Bad {
                    lot: 0,
                    qty: rest.qty,
                    value: rest.value,
                });
            }
        }
        Ok(())
    }
}

/// For each code the lots can hold, the number of first lots that is enough (module docs).
fn placeable(
    places: &Places<'_>,
    codes: &Codes,
    budget: &mut Budget,
) -> Result<BTreeMap<u64, usize>, Stop> {
    let mut found: BTreeMap<u64, usize> = BTreeMap::from([(0, 0)]);
    for index in 0..places.lots.len() {
        if u64::try_from(found.len()).is_ok_and(|n| n > codes.full) {
            break;
        }
        let known: Vec<u64> = found.keys().copied().collect();
        for taken in known {
            for choice in codes.choices(places, index, taken, budget)? {
                found
                    .entry(taken.saturating_add(choice.code))
                    .or_insert(index.saturating_add(1));
            }
        }
    }
    Ok(found)
}
