//! Purchase returns and price cuts in a closing value (round s96).
//!
//! A debit note with items sends goods back to the supplier. No page read says how the return is
//! valued under a costing method (the purchase-return pages, the Stock Items FAQ and the costing
//! method pages are silent), so two readings are worked out with the costing code and the value
//! is shown only when they agree to the paisa:
//!
//! * **A, an issue.** The return is an outward like any other and leaves at the method's cost.
//! * **B, taken off the inward.** The returned quantity and the note's amount come off the
//!   purchase the goods came from.
//!
//! | method | A | B |
//! |---|---|---|
//! | average cost | the pool keeps its inward value and quantity; the closing quantity is worth the pool rate | the pool loses the returned quantity and the note's amount first |
//! | FIFO | the oldest layer gives up the quantity | the purchase's own layer gives up the quantity and the amount |
//! | last purchase cost | the latest receipt's rate is unchanged | the purchase's layer shrinks, so the latest receipt's rate may change |
//! | standard cost | closing quantity times the standard rate | the same: the value does not depend on a purchase |
//!
//! No third reading is worked out for a method. A value is also shown, without any reading, when
//! nothing is left in stock (zero closing quantity is worth nothing under every method) and for
//! standard cost, whose value never depends on a purchase.
//!
//! # Where the goods came from
//!
//! * **Average cost** has one pool, so B does not depend on the lot: the pool loses the returned
//!   quantity and the note's amount (a [`PoolAdjustment`] dated at the note, which is exactly how
//!   `build_pool` takes a rejection out of the pool, so its checks that the pool stays at or above
//!   zero apply). One reading, whatever the number of purchases.
//! * **FIFO and last purchase cost**: the note names no purchase, so every place that could have
//!   held the goods is tried (a purchase dated before the note, in the same batch when the note
//!   names one, with at least the returned quantity; and an opening stock row, which is reduced on
//!   a copy and must keep an exact rate), and all readings must agree. A place that could hold the
//!   quantity but not the amount (the amount would go below zero, or an amount would be left with
//!   no quantity) refuses the item: it is a reading that cannot be worked out, not one to skip.
//!   Up to 2,500 readings are tried, so one return over 2,000 purchases works. For last purchase
//!   cost with one return the value is the closing quantity times the rate of the latest receipt,
//!   so every place other than the latest receipt gives the same value: only the latest receipt
//!   and the first other place are tried, which is exact. FIFO has no such shortcut (the layers
//!   consumed depend on which layer is smaller), so each place is valued in full.
//! * A return larger than every single place is refused with its own reason (the books do not say
//!   which purchases it came from); it is not split over places.
//!
//! Moves dated after the end of the period are dropped first, so a purchase or note after the
//! date valued never takes part (`ValuationMoves` holds every move of the books).
//!
//! Goods a customer returns (a credit note, a rejection in) are not a place: they came back at
//! cost, as a negative outward ([`crate::avg`]), so they are no purchase the goods can have come
//! from.
//!
//! # Price cuts
//!
//! A debit note line with an amount and no quantity. The Stock Items FAQ
//! (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-20) says: "If debit note is
//! recorded only with value, then the value will be treated as additional expenses", "The debit
//! note will not be tracked to the purchase", "When quantity is blank in debit note, then the
//! value will get adjusted with first purchase" and "Note: Calculation is based on the inward
//! value." Under average cost, which values the pool by its inward value, the amount comes off the
//! first purchase's value. Standard cost does not depend on a purchase, so its value is
//! unchanged. For FIFO and last purchase cost the page does not say which layer's cost the
//! amount changes, so those items are refused.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, Decimal, MoneyError, Paise, Qty, Rate, RoundingRule, VoucherId, round_rupees_to_paise,
};
use ledgerly_model::{OpeningStock, StockItem, StockMove, ValuationMethod};

use crate::avg::PoolAdjustment;
use crate::{StockError, StockValuation};

/// The most readings tried for one item.
const MAX_READINGS: usize = 2_500;

/// A debit note line with an amount and no quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCut {
    /// How the note is named to the user.
    pub name: String,
    /// The amount.
    pub amount: Paise,
}

/// The debit notes of one item and the purchases of the books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReturns<'a> {
    /// The debit notes with a quantity of the item, by voucher, with how each is named.
    pub notes: BTreeMap<VoucherId, String>,
    /// The price cuts of the item.
    pub cuts: Vec<PriceCut>,
    /// The purchase and receipt note vouchers of the books, shared by every item.
    pub purchases: &'a BTreeSet<VoucherId>,
    /// The date the stock is valued at: later movements take no part.
    pub as_of: Date,
}

impl<'a> ItemReturns<'a> {
    /// No notes yet, over the given purchases, valued at `as_of`.
    #[must_use]
    pub fn new(purchases: &'a BTreeSet<VoucherId>, as_of: Date) -> Self {
        Self {
            notes: BTreeMap::new(),
            cuts: Vec::new(),
            purchases,
            as_of,
        }
    }
}

/// The field of a refusal whose reason is a whole sentence naming the item, shown as it is.
pub const REFUSED_FIELD: &str = "stock return";

fn refuse(reason: String) -> StockError {
    StockError::Invalid {
        field: REFUSED_FIELD.to_owned(),
        reason,
    }
}

fn overflow() -> StockError {
    StockError::Money(MoneyError::Overflow)
}

fn note_names(returns: &ItemReturns<'_>) -> String {
    let mut names: Vec<&str> = returns.notes.values().map(String::as_str).collect();
    names.extend(returns.cuts.iter().map(|c| c.name.as_str()));
    names.join(", ")
}

/// Values `item` with `value` over its `moves`, taking its debit notes into account as the
/// module docs say. `value` is given the item (its opening stock may be reduced), the moves and
/// the pool adjustments to add (average cost only; empty otherwise).
///
/// # Errors
/// [`StockError::Invalid`] whose reason names the note when the readings differ, no place could
/// have held the goods, a price cut cannot be applied, or `value` refuses; any other error `value`
/// gives.
pub fn value_with_returns(
    item: &StockItem,
    moves: &[StockMove],
    returns: &ItemReturns<'_>,
    value: impl Fn(&StockItem, &[StockMove], &[PoolAdjustment]) -> Result<StockValuation, StockError>,
) -> Result<StockValuation, StockError> {
    let mut own: Vec<StockMove> = moves
        .iter()
        .filter(|m| m.item == item.id && m.date <= returns.as_of)
        .copied()
        .collect();
    if matches!(item.valuation, ValuationMethod::StandardCost) {
        return value(item, &own, &[]);
    }
    apply_cuts(item, &mut own, returns)?;
    let returned: Vec<StockMove> = own
        .iter()
        .filter(|m| returns.notes.contains_key(&m.voucher) && !m.qty_out.0.is_zero())
        .copied()
        .collect();
    let as_issued = value(item, &own, &[])?;
    if returned.is_empty() || as_issued.qty.0.is_zero() {
        return Ok(as_issued);
    }
    match item.valuation {
        ValuationMethod::AverageCost => {
            let taken = pool_reading(item, &own, &returned, returns, &value)?;
            agree(item, returns, &as_issued, &taken)?;
        }
        ValuationMethod::Fifo | ValuationMethod::LastPurchaseCost => {
            let mut search = Search {
                item,
                purchases: returns.purchases,
                names: note_names(returns),
                single: returned.len() == 1,
                evaluated: 0,
            };
            let start = Reading {
                moves: own,
                opening: item.opening.clone(),
            };
            search.run(&start, &returned, &|reading| {
                let mut reduced = item.clone();
                reduced.opening.clone_from(&reading.opening);
                let taken = value(&reduced, &reading.moves, &[])?;
                agree(item, returns, &as_issued, &taken)
            })?;
        }
        ValuationMethod::StandardCost => {}
    }
    Ok(as_issued)
}

/// Whether two valuations are the same quantity and value; the error names the note otherwise.
fn agree(
    item: &StockItem,
    returns: &ItemReturns<'_>,
    issued: &StockValuation,
    taken: &StockValuation,
) -> Result<(), StockError> {
    if taken.qty == issued.qty && taken.value == issued.value {
        return Ok(());
    }
    let apart = issued
        .value
        .get()
        .saturating_sub(taken.value.get())
        .saturating_abs();
    Err(refuse(format!(
        "{} returns goods at a rate other than their cost, so the closing value of '{}' is not settled: it is {} or {}, {} apart",
        note_names(returns),
        item.name,
        issued.value.to_rupees(),
        taken.value.to_rupees(),
        Paise::new(apart).to_rupees()
    )))
}

/// Average cost, reading B: the returns leave the moves and come off the pool instead.
fn pool_reading(
    item: &StockItem,
    own: &[StockMove],
    returned: &[StockMove],
    returns: &ItemReturns<'_>,
    value: &impl Fn(&StockItem, &[StockMove], &[PoolAdjustment]) -> Result<StockValuation, StockError>,
) -> Result<StockValuation, StockError> {
    let mut adjustments = Vec::with_capacity(returned.len());
    for back in returned {
        adjustments.push(PoolAdjustment {
            date: back.date,
            qty_off: back.qty_out,
            value: Paise::new(0).checked_sub(back.value)?,
        });
    }
    let without: Vec<StockMove> = own
        .iter()
        .filter(|m| !returned.contains(m))
        .copied()
        .collect();
    value(item, &without, &adjustments).map_err(|e| {
        refuse(format!(
            "{} cannot be taken off the purchases of '{}': {e}",
            note_names(returns),
            item.name
        ))
    })
}

/// Takes the price cuts off the first purchase (average cost), or says why they cannot be.
fn apply_cuts(
    item: &StockItem,
    own: &mut [StockMove],
    returns: &ItemReturns<'_>,
) -> Result<(), StockError> {
    if returns.cuts.is_empty() {
        return Ok(());
    }
    match item.valuation {
        ValuationMethod::StandardCost => return Ok(()),
        ValuationMethod::AverageCost => {}
        ValuationMethod::Fifo | ValuationMethod::LastPurchaseCost => {
            return Err(refuse(format!(
                "{} has an amount and no quantity for '{}', and it is not settled which cost layer that changes under this costing method, so its value is not shown",
                note_names(returns),
                item.name
            )));
        }
    }
    let Some(first) = own
        .iter_mut()
        .find(|m| !m.qty_in.0.is_zero() && returns.purchases.contains(&m.voucher))
    else {
        return Err(refuse(format!(
            "{} has an amount and no quantity for '{}', and there is no purchase on or before the date to take it off, so its value is not shown",
            note_names(returns),
            item.name
        )));
    };
    for cut in &returns.cuts {
        let left = first.value.checked_sub(cut.amount)?;
        if left.is_negative() {
            return Err(refuse(format!(
                "{} takes more than the first purchase of '{}' cost, so its value is not shown",
                cut.name, item.name
            )));
        }
        first.value = left;
    }
    Ok(())
}

/// The moves and the opening stock under one reading.
struct Reading {
    moves: Vec<StockMove>,
    opening: Vec<OpeningStock>,
}

/// A place the returned goods can have come from, with what is left of it.
#[derive(Clone, Copy)]
enum Place {
    /// The move at this index, reduced; `None` when nothing is left of it.
    Lot(usize, Option<StockMove>),
    /// The opening stock row at this index, reduced.
    Opening(usize, OpeningStock),
}

/// The search over the places the goods can have come from.
struct Search<'a> {
    item: &'a StockItem,
    purchases: &'a BTreeSet<VoucherId>,
    names: String,
    single: bool,
    evaluated: usize,
}

impl Search<'_> {
    fn run(
        &mut self,
        state: &Reading,
        returned: &[StockMove],
        visit: &dyn Fn(&Reading) -> Result<(), StockError>,
    ) -> Result<(), StockError> {
        let Some((back, rest)) = returned.split_first() else {
            self.evaluated = self.evaluated.saturating_add(1);
            if self.evaluated > MAX_READINGS {
                return Err(refuse(format!(
                    "too many purchases of '{}' could have held the goods that {} returns, so its value is not shown",
                    self.item.name, self.names
                )));
            }
            return visit(state);
        };
        let Some(at) = state.moves.iter().position(|m| m == back) else {
            return Err(refuse(format!(
                "the goods that {} returns are not among the movements of '{}'",
                self.names, self.item.name
            )));
        };
        let without: Vec<StockMove> = state
            .moves
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != at)
            .map(|(_, m)| *m)
            .collect();
        let (mut found, held) = self.places(&without, &state.opening, back)?;
        if found.is_empty() {
            return Err(self.nowhere(back, held));
        }
        if self.single && matches!(self.item.valuation, ValuationMethod::LastPurchaseCost) {
            found = keep_two(found, &without);
        }
        for place in found {
            let next = apply(place, &without, &state.opening);
            self.run(&next, rest, visit)?;
        }
        Ok(())
    }

    /// The places that can hold `back`, and the quantity held by every place before it.
    fn places(
        &self,
        moves: &[StockMove],
        opening: &[OpeningStock],
        back: &StockMove,
    ) -> Result<(Vec<Place>, Decimal), StockError> {
        let mut found = Vec::new();
        let mut held = Decimal::ZERO;
        for (index, lot) in moves.iter().enumerate() {
            let before = (lot.date, lot.voucher) < (back.date, back.voucher);
            let same_batch = back.batch.is_none() || lot.batch == back.batch;
            if lot.qty_in.0.is_zero()
                || !self.purchases.contains(&lot.voucher)
                || !before
                || !same_batch
            {
                continue;
            }
            held = held.checked_add(lot.qty_in.0).ok_or_else(overflow)?;
            if let Some(place) = self.lot_left(index, lot, back)? {
                found.push(place);
            }
        }
        for (index, row) in opening.iter().enumerate() {
            let same_batch = back.batch.is_none() || row.batch == back.batch;
            if row.qty.0.is_zero() || row.qty.0.is_sign_negative() || !same_batch {
                continue;
            }
            held = held.checked_add(row.qty.0).ok_or_else(overflow)?;
            if let Some(left) = self.opening_left(row, back)? {
                found.push(Place::Opening(index, left));
            }
        }
        Ok((found, held))
    }

    /// The lot at `index` as a place, with what is left of it after `back` comes off it. `None`
    /// when it holds less than the quantity; an error when it holds the quantity but the amount
    /// cannot come off it.
    fn lot_left(
        &self,
        index: usize,
        lot: &StockMove,
        back: &StockMove,
    ) -> Result<Option<Place>, StockError> {
        let left = lot
            .qty_in
            .0
            .checked_sub(back.qty_out.0)
            .ok_or_else(overflow)?;
        if left.is_sign_negative() && !left.is_zero() {
            return Ok(None);
        }
        let value_left = lot.value.checked_sub(back.value)?;
        if value_left.is_negative() || (left.is_zero() && !value_left.is_zero()) {
            return Err(self.amount_refused(lot.value, lot.qty_in, back));
        }
        if left.is_zero() {
            return Ok(Some(Place::Lot(index, None)));
        }
        let reduced = StockMove {
            qty_in: Qty(left),
            value: value_left,
            ..*lot
        };
        Ok(Some(Place::Lot(index, Some(reduced))))
    }

    /// As [`Self::lot_left`] for an opening stock row, which holds a rate and not an amount: the
    /// reduced amount must give an exact rate.
    fn opening_left(
        &self,
        row: &OpeningStock,
        back: &StockMove,
    ) -> Result<Option<OpeningStock>, StockError> {
        let left = row.qty.0.checked_sub(back.qty_out.0).ok_or_else(overflow)?;
        if left.is_sign_negative() && !left.is_zero() {
            return Ok(None);
        }
        let rupees = row.qty.0.checked_mul(row.rate.0).ok_or_else(overflow)?;
        let amount = round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?;
        let value_left = amount.checked_sub(back.value)?;
        if value_left.is_negative() || (left.is_zero() && !value_left.is_zero()) {
            return Err(self.amount_refused(amount, row.qty, back));
        }
        if left.is_zero() {
            return Ok(Some(OpeningStock {
                qty: Qty(left),
                ..*row
            }));
        }
        let rate = value_left
            .to_rupees()
            .checked_div(left)
            .ok_or_else(overflow)?;
        if rate.checked_mul(left) != Some(value_left.to_rupees()) {
            return Err(refuse(format!(
                "{} returns goods that may have come from the opening stock of '{}', and what is left of it has no exact rate, so its value is not shown",
                self.names, self.item.name
            )));
        }
        Ok(Some(OpeningStock {
            qty: Qty(left),
            rate: Rate(rate),
            ..*row
        }))
    }

    fn amount_refused(&self, amount: Paise, qty: Qty, back: &StockMove) -> StockError {
        refuse(format!(
            "{} returns {} of '{}' for {}, which cannot come off a purchase of {} for {} that may have held the goods, and the books do not say which purchase they came from, so its value is not shown",
            self.names,
            back.qty_out.0,
            self.item.name,
            back.value.to_rupees(),
            qty.0,
            amount.to_rupees()
        ))
    }

    /// Why no single place holds the goods.
    fn nowhere(&self, back: &StockMove, held: Decimal) -> StockError {
        if held >= back.qty_out.0 {
            refuse(format!(
                "{} returns {} of '{}', more than any one purchase holds, and the books do not say which purchases the goods came from, so its value is not shown",
                self.names, back.qty_out.0, self.item.name
            ))
        } else {
            refuse(format!(
                "no purchase or opening stock of '{}' before {} held the {} it returns, so its value is not shown",
                self.item.name, self.names, back.qty_out.0
            ))
        }
    }
}

/// The state with `place` reduced and the returned move gone.
fn apply(place: Place, moves: &[StockMove], opening: &[OpeningStock]) -> Reading {
    match place {
        Place::Lot(at, left) => Reading {
            moves: moves
                .iter()
                .enumerate()
                .filter_map(|(index, m)| if index == at { left } else { Some(*m) })
                .collect(),
            opening: opening.to_vec(),
        },
        Place::Opening(at, left) => Reading {
            moves: moves.to_vec(),
            opening: opening
                .iter()
                .enumerate()
                .map(|(index, row)| if index == at { left } else { *row })
                .collect(),
        },
    }
}

/// Last purchase cost with one return: the latest receipt and the first other place.
fn keep_two(found: Vec<Place>, moves: &[StockMove]) -> Vec<Place> {
    let latest = moves
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.qty_in.0.is_zero() && !m.customer_return)
        .max_by_key(|(_, m)| (m.date, m.voucher))
        .map(|(index, _)| index);
    let mut kept = Vec::new();
    let mut other = false;
    for place in found {
        let is_latest = matches!(place, Place::Lot(at, _) if Some(at) == latest);
        if is_latest || !other {
            other = other || !is_latest;
            kept.push(place);
        }
    }
    kept
}
