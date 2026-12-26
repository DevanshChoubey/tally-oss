//! Purchase returns and price cuts in a closing value (rounds s96 and s111).
//!
//! A debit note with items sends goods back to the supplier. No page read says how the return is
//! valued under a costing method (the purchase-return pages, the Stock Items FAQ and the costing
//! method pages are silent), so two readings are worked out and the value is shown only when they
//! agree to the paisa:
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
//!   zero apply). One reading, whatever the number of purchases. A note of a later year comes off
//!   that year's pool.
//! * **FIFO and last purchase cost**: the note names no purchase, so every place that could have
//!   held the goods is a reading: a purchase dated before the note, in the same batch when the note
//!   names one, and every opening stock row. With several returns a reading gives each its own
//!   place, whole, and what they take off one purchase together must be there.
//!
//! Moves dated after the end of the period are dropped first, so a purchase or note after the
//! date valued never takes part (`ValuationMoves` holds every move of the books).
//!
//! Goods a customer returns (a credit note, a rejection in) are not a place: they came back at
//! cost, as a negative outward ([`crate::avg`]), so they are no purchase the goods can have come
//! from.
//!
//! # A reading with no figure
//!
//! A purchase may have held the quantity but not the amount (the amount would go below zero, or an
//! amount would be left with no quantity). That reading cannot be worked out, and the item is refused
//! naming it, unless the closing value does not depend on what that purchase cost: under FIFO when
//! all of it, and goods bought after it when nothing would be left of it, had been issued by a
//! year end or the date valued for good; under last purchase cost when a later receipt sets the
//! rate.
//!
//! # Why the result is exact
//!
//! The readings multiply: three returns over 2,000 purchases are 8,000,000,000 of them. Rather than
//! trying each, the **least and the greatest** closing value over all of them are worked out. When
//! both are the value of reading A, every reading gives that value; when either is not, two readings
//! differ and the refusal gives both figures. Nothing is sampled, estimated or rounded to make
//! readings agree: the least and the greatest are each the value of a true reading, with every
//! rounding the costing method makes. The arguments are beside the code:
//!
//! 1. Under FIFO what a purchase adds to the closing value depends only on what came off it and on
//!    how much came off all earlier ones together, so only *which* returns have been placed has to be
//!    remembered, not where (`return_fifo`). Last purchase cost depends on the latest receipt left
//!    with a value alone (`return_last_cost`).
//! 2. Returns alike in quantity, amount and possible purchases are counted, not told apart
//!    (`return_places`).
//! 3. Three common cases are seen in one pass whatever the number of returns: everything bought
//!    and sent back at one price, nothing left (FIFO) of what was in stock at the last return, and a
//!    last purchase later than every return (`return_settled`). They hold however a return is divided
//!    between purchases, so a return larger than any one purchase is valued there too.
//! 4. Reading A is worked out by the same code as well and must equal the costing method's own
//!    figure, or the item is refused.
//!
//! A return larger than any single place is otherwise refused with its own reason (the books do not
//! say which purchases it came from, nor how its amount is divided between them).
//!
//! # Cost
//!
//! An item with no debit note takes none of this path. For one with `n` purchases, `m` movements and
//! `k` returns of different kinds the one-pass checks and two single readings (the returns off the
//! latest and off the earliest purchases, which find most differences at once) take time in
//! proportion to `(n + k) x k + m`. The full working takes at most `n x 3^k` steps and holds `2^k`
//! values: a handful of returns over thousands of purchases. It is limited to 500,000 steps for
//! an item, which limits its memory to as many values. Past the limit the item is refused; it is
//! never valued from the readings tried so far.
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
//! amount changes, so each is a reading (round s111): no layer's (an expense), the opening stock's,
//! that of any purchase before the note, and that of the first purchase whenever it was. The value is
//! shown when they agree, as when all those goods have been sold, and refused when they differ.
//! With returns too, every pairing of the two sets of readings is worked out.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Paise, VoucherId};
use ledgerly_model::{StockItem, StockMove, ValuationMethod};

use crate::avg::PoolAdjustment;
use crate::return_fifo::Line;
use crate::return_last_cost::AtLastCost;
use crate::return_places::{
    Bad, Budget, Choice, Lot, Off, Places, Spread, Stop, lots, off_of_cut, off_of_return,
};
use crate::return_settled::{nothing_old_left, one_price, rate_untouched};
use crate::{StockError, StockValuation, return_fifo};

/// A debit note line with an amount and no quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCut {
    /// How the note is named to the user.
    pub name: String,
    /// The amount.
    pub amount: Paise,
    /// The note's date and voucher: purchases after it are not what it cuts, except the first.
    /// `None` when not known, and then it may be of any purchase.
    pub on: Option<(Date, VoucherId)>,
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
    /// The first day of the period valued, whose financial year is the first FIFO closes; `None`
    /// takes the first movement's.
    pub from: Option<Date>,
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
            from: None,
        }
    }

    fn is_return(&self, m: &StockMove) -> bool {
        self.notes.contains_key(&m.voucher) && !m.qty_out.0.is_zero()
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

/// The names of the debit notes that are placed: those with goods, those with an amount alone, or
/// both.
fn names(returns: &ItemReturns<'_>, goods: bool, cuts: bool) -> String {
    let mut names: Vec<&str> = Vec::new();
    if goods {
        names.extend(returns.notes.values().map(String::as_str));
    }
    if cuts {
        names.extend(returns.cuts.iter().map(|c| c.name.as_str()));
    }
    names.join(", ")
}

/// Values `item` with `value` over its `moves`, taking its debit notes into account as the
/// module docs say. `value` is given the item, the moves and the pool adjustments to add (average
/// cost only; empty otherwise), and values by the item's own method.
///
/// # Errors
/// [`StockError::Invalid`] whose reason names the item and the note when the readings differ, no
/// place could have held the goods, a price cut cannot be applied, or `value` refuses; any other
/// error `value` gives.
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
    let as_issued = value(item, &own, &[])?;
    // A price cut with no goods it can be for is a slip to put right, even with nothing in stock.
    let had_goods = item.opening.iter().any(|o| !o.qty.0.is_zero())
        || own
            .iter()
            .any(|m| !m.qty_in.0.is_zero() && returns.purchases.contains(&m.voucher));
    if as_issued.qty.0.is_zero() && (returns.cuts.is_empty() || had_goods) {
        return Ok(as_issued);
    }
    let returned = own.iter().any(|m| returns.is_return(m));
    match item.valuation {
        ValuationMethod::StandardCost => Ok(as_issued),
        ValuationMethod::AverageCost => {
            apply_cuts(item, &mut own, returns)?;
            let as_issued = value(item, &own, &[])?;
            if returned {
                let taken = pool_reading(item, &own, returns, &value)?;
                agree(item, &names(returns, true, true), &as_issued, &taken)?;
            }
            Ok(as_issued)
        }
        ValuationMethod::Fifo | ValuationMethod::LastPurchaseCost => {
            let cuts = !returns.cuts.is_empty();
            if returned || cuts {
                let layers = Layers::new(item, &own, returns, &as_issued)?;
                layers.same_as_method()?;
                for (goods, cut) in [(true, false), (false, true), (true, true)] {
                    if (returned || !goods) && (cuts || !cut) {
                        layers.every_reading(goods, cut)?;
                    }
                }
            }
            Ok(as_issued)
        }
    }
}

/// "it is 10 or 12, 2 apart".
fn figures(one: Paise, other: Paise) -> String {
    let apart = one.get().saturating_sub(other.get()).saturating_abs();
    format!(
        "it is {} or {}, {} apart",
        one.to_rupees(),
        other.to_rupees(),
        Paise::new(apart).to_rupees()
    )
}

/// Whether two valuations are the same quantity and value; the error names the note otherwise.
fn agree(
    item: &StockItem,
    names: &str,
    issued: &StockValuation,
    taken: &StockValuation,
) -> Result<(), StockError> {
    if taken.qty == issued.qty && taken.value == issued.value {
        return Ok(());
    }
    Err(goods_differ(item, names, issued.value, taken.value))
}

fn goods_differ(item: &StockItem, names: &str, one: Paise, other: Paise) -> StockError {
    refuse(format!(
        "{names} returns goods at a rate other than their cost, so the closing value of '{}' is not settled: {}",
        item.name,
        figures(one, other)
    ))
}

/// Average cost, reading B: the returns leave the moves and come off the pool instead.
fn pool_reading(
    item: &StockItem,
    own: &[StockMove],
    returns: &ItemReturns<'_>,
    value: &impl Fn(&StockItem, &[StockMove], &[PoolAdjustment]) -> Result<StockValuation, StockError>,
) -> Result<StockValuation, StockError> {
    let (returned, without): (Vec<StockMove>, Vec<StockMove>) =
        own.iter().copied().partition(|m| returns.is_return(m));
    let mut adjustments = Vec::with_capacity(returned.len());
    for back in &returned {
        adjustments.push(PoolAdjustment {
            date: back.date,
            qty_off: back.qty_out,
            value: Paise::new(0).checked_sub(back.value)?,
        });
    }
    value(item, &without, &adjustments).map_err(|e| {
        refuse(format!(
            "{} cannot be taken off the purchases of '{}': {e}",
            names(returns, true, true),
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
    let Some(first) = own
        .iter_mut()
        .find(|m| !m.qty_in.0.is_zero() && returns.purchases.contains(&m.voucher))
    else {
        return Err(no_purchase_to_cut(item, &names(returns, true, true)));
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

fn no_purchase_to_cut(item: &StockItem, names: &str) -> StockError {
    refuse(format!(
        "{names} has an amount and no quantity for '{}', and there is no purchase on or before the date to take it off, so its value is not shown",
        item.name
    ))
}

/// FIFO or last purchase cost: the item's lots, and its value with every return an issue.
struct Layers<'a> {
    item: &'a StockItem,
    own: &'a [StockMove],
    returns: &'a ItemReturns<'a>,
    issued: &'a StockValuation,
    lots: Vec<Lot>,
}

impl<'a> Layers<'a> {
    fn new(
        item: &'a StockItem,
        own: &'a [StockMove],
        returns: &'a ItemReturns<'a>,
        issued: &'a StockValuation,
    ) -> Result<Self, StockError> {
        if !own.is_sorted_by_key(|m| (m.date, m.voucher)) {
            return Err(StockError::Invalid {
                field: "moves".to_owned(),
                reason: "stock moves must be sorted by (date, voucher)".to_owned(),
            });
        }
        let lots = lots(item, own, |v| returns.purchases.contains(&v))?;
        Ok(Self {
            item,
            own,
            returns,
            issued,
            lots,
        })
    }

    fn fifo(&self) -> bool {
        match self.item.valuation {
            ValuationMethod::Fifo => true,
            ValuationMethod::AverageCost
            | ValuationMethod::LastPurchaseCost
            | ValuationMethod::StandardCost => false,
        }
    }

    /// The line of the movements, without the returns when they are `placed`.
    fn line(&self, placed: bool) -> Result<Line, StockError> {
        Line::new(&self.lots, self.own, self.returns.from, |m| {
            placed && self.returns.is_return(m)
        })
    }

    /// The values of the readings `plan` gives, every one when it is `None`.
    fn spread(
        &self,
        places: &Places<'_>,
        line: &Line,
        plan: Option<&[Choice]>,
    ) -> Result<Option<Spread>, Stop> {
        let mut budget = Budget::new();
        if self.fifo() {
            let as_of = self.returns.as_of;
            return return_fifo::spread(self.item, as_of, line, places, plan, &mut budget);
        }
        let last = AtLastCost {
            item: self.item,
            qty: self.issued.qty.0,
            as_of: self.returns.as_of,
        };
        match plan {
            None => last.spread(places, &mut budget),
            Some(plan) => Ok(last.of_plan(places, plan)?.map(|value| Spread {
                range: Some((value, value)),
                bad: None,
            })),
        }
    }

    /// Checks this module's working of reading A against the costing method's own figure.
    fn same_as_method(&self) -> Result<(), StockError> {
        let nothing = Places::new(&self.lots, Vec::new());
        let value = self.issued.value;
        match self.spread(&nothing, &self.line(false)?, None) {
            Ok(Some(Spread {
                range: Some((low, high)),
                bad: None,
            })) if low == value && high == value => Ok(()),
            Ok(_) | Err(Stop::TooMany) => Err(refuse(format!(
                "the ways {} can have changed the cost of '{}' could not be checked against its costing method, so its value is not shown",
                names(self.returns, true, true),
                self.item.name
            ))),
            Err(Stop::Error(e)) => Err(e),
        }
    }

    /// Refuses unless every reading with the `goods` and the `cuts` placed gives the value the
    /// item has with every return an issue.
    fn every_reading(&self, goods: bool, cuts: bool) -> Result<(), StockError> {
        let mut offs: Vec<Off> = Vec::new();
        if goods {
            let back = self.own.iter().filter(|m| self.returns.is_return(m));
            offs.extend(back.map(|m| off_of_return(&self.lots, m)));
        }
        if cuts {
            let cut = self.returns.cuts.iter();
            offs.extend(cut.map(|c| off_of_cut(&self.lots, c.amount, c.on)));
        }
        let places = Places::new(&self.lots, offs);
        let line = self.line(goods)?;
        if self.settled(&places, &line, goods)? {
            return Ok(());
        }
        let refusal = Refusal {
            item: self.item,
            names: names(self.returns, goods, cuts),
            goods,
        };
        if let Some((off, held)) = places.homeless()? {
            return Err(refusal.nowhere(off, held));
        }
        for latest in [true, false] {
            let Some(plan) = places.one_plan(latest)? else {
                continue;
            };
            match self.spread(&places, &line, Some(&plan)) {
                Ok(Some(found)) => self.same(&refusal, found)?,
                Ok(None) | Err(Stop::TooMany) => {}
                Err(Stop::Error(e)) => return Err(e),
            }
        }
        match self.spread(&places, &line, None) {
            Ok(Some(found)) => {
                self.same(&refusal, found)?;
                match found.bad {
                    Some(bad) => Err(refusal.no_figure(self.lots.get(bad.lot), bad)),
                    None => Ok(()),
                }
            }
            Ok(None) => Err(refusal.not_together()),
            Err(Stop::TooMany) => Err(refusal.too_many()),
            Err(Stop::Error(e)) => Err(e),
        }
    }

    /// Whether the value is seen to be the same in every reading without trying them.
    fn settled(&self, places: &Places<'_>, line: &Line, goods: bool) -> Result<bool, StockError> {
        if one_price(places, self.own, line.lowest())? {
            return Ok(true);
        }
        if self.fifo() {
            nothing_old_left(places, self.own, self.returns.from, |m| {
                goods && self.returns.is_return(m)
            })
        } else {
            rate_untouched(places)
        }
    }

    /// Refuses when a value found is not the one with every return an issue.
    fn same(&self, refusal: &Refusal<'_>, found: Spread) -> Result<(), StockError> {
        let value = self.issued.value;
        match found.range {
            Some((low, high)) if low != value || high != value => {
                let below = value.get().saturating_sub(low.get());
                let above = high.get().saturating_sub(value.get());
                Err(refusal.differ(value, if below > above { low } else { high }))
            }
            Some(_) | None => Ok(()),
        }
    }
}

/// What a refusal names.
struct Refusal<'a> {
    item: &'a StockItem,
    names: String,
    /// The notes return goods; otherwise they have an amount alone.
    goods: bool,
}

impl Refusal<'_> {
    fn differ(&self, one: Paise, other: Paise) -> StockError {
        if self.goods {
            return goods_differ(self.item, &self.names, one, other);
        }
        refuse(format!(
            "{} has an amount and no quantity for '{}', and it is not settled which cost layer that changes under this costing method, so the closing value is not settled: {}",
            self.names,
            self.item.name,
            figures(one, other)
        ))
    }

    fn no_figure(&self, lot: Option<&Lot>, bad: Bad) -> StockError {
        let place = lot.map_or_else(
            || "a purchase".to_owned(),
            |l| format!("a purchase of {} for {}", l.qty, l.value.to_rupees()),
        );
        if !self.goods {
            return refuse(format!(
                "{} takes {} off the cost of '{}', which cannot come off {place} that it may be for, so its value is not shown",
                self.names,
                bad.value.to_rupees(),
                self.item.name
            ));
        }
        refuse(format!(
            "{} returns {} of '{}' for {}, which cannot come off {place} that may have held the goods, and the books do not say which purchase they came from, so its value is not shown",
            self.names,
            bad.qty,
            self.item.name,
            bad.value.to_rupees()
        ))
    }

    /// Why no single place holds a return.
    fn nowhere(&self, off: &Off, held: ledgerly_core::Decimal) -> StockError {
        if off.qty.is_zero() {
            no_purchase_to_cut(self.item, &self.names)
        } else if held >= off.qty {
            refuse(format!(
                "{} returns {} of '{}', more than any one purchase holds, and the books do not say which purchases the goods came from, so its value is not shown",
                self.names, off.qty, self.item.name
            ))
        } else {
            refuse(format!(
                "no purchase or opening stock of '{}' before {} held the {} it returns, so its value is not shown",
                self.item.name, self.names, off.qty
            ))
        }
    }

    fn not_together(&self) -> StockError {
        refuse(format!(
            "{} together return more of '{}' than the purchases before them can each have held, and the books do not say which purchases the goods came from, so its value is not shown",
            self.names, self.item.name
        ))
    }

    fn too_many(&self) -> StockError {
        refuse(format!(
            "too many purchases of '{}' could have held the goods that {} returns, so its value is not shown",
            self.item.name, self.names
        ))
    }
}
