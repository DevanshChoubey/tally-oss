//! FIFO (annual) valuation. **Card T4** implements this module.
//!
//! Frozen interface (plan card T4):
//!
//! ```text
//! pub fn fifo(item: &StockItem, moves: &[StockMove], period: Period) -> Result<StockValuation, StockError>;
//! ```
//!
//! # Method (annual FIFO)
//!
//! Cost layers are built from the item's opening stock, then from every receipt (`qty_in`) dated
//! on or before the end of the period, oldest first. Every issue (`qty_out`) consumes the oldest
//! layer first (AS 2: cost of items sold is taken from the earliest layers). Closing stock is what
//! is left, each lot at its own cost.
//!
//! **Year-end collapse (the "annual" in annual FIFO).** At each financial-year boundary (1 April)
//! the remaining layers are merged into one layer worth the total closing value for the total
//! closing quantity, so the next year's opening rate is `closing value / closing quantity`
//! (`docs/research/03-inventory.md` section 4; the vendor behaviour is `unconfirmed` against a real
//! build, the rule here is the card's). Lot identity therefore never crosses a year boundary. This
//! is deliberately not FIFO-perpetual: with year-1 closing lots 10 @ 50 and 10 @ 60, year 2 opens
//! as 20 @ 55 and a year-2 sale of 10 costs 550, not 500.
//!
//! * The collapse keeps the exact total value in paise and the exact total quantity; the unit
//!   rate `value / qty` is never rounded to a paisa. Rounding happens only when part of a layer is
//!   issued (below), so the collapse itself creates or loses no paisa.
//! * Financial years are April to March (`FinancialYear::containing`). The opening stock is the
//!   opening of the financial year the period starts in (the caller's period starts at the first
//!   day of the books), or of the first movement when that is earlier. It is first collapsed when
//!   a movement in a later financial year is reached, also when the first year has none.
//! * Moves are taken in slice order after a stable sort by date. The caller supplies them sorted by
//!   `(date, voucher)` (see `Books`), which fixes the order of same-day moves.
//! * Godowns and batches are not distinguished: FIFO runs per item.
//! * Rounding: a partly consumed layer gives up `value x qty_used / qty_left` paise, rounded half
//!   away from zero to the paisa; the layer keeps the exact remainder, so no paisa is created or
//!   lost across a layer's life.
//! * Negative stock: an issue larger than the layers leaves a shortfall. Later receipts first
//!   cover the shortfall (those units were issued at an unknown cost). The result is then
//!   `Provisional { NegativeStock }` with the first date the quantity went negative, and a
//!   negative closing quantity carries no value and no rate. The history is always replayed from
//!   the start, so that first date may fall in an earlier year than the period, and every later
//!   period stays Provisional (never silently final).
//! * Goods a customer returns ([`StockMove::customer_return`]) come back at cost: a return is a
//!   negative outward ([`crate::avg`], "Goods returned by customers", gives the sources). What was
//!   issued is then sales less returns, so the layers left are the latest purchases. A return
//!   puts back, at the front, the pieces of layers issued last, at the cost they left at; that
//!   gives the same layers as issuing the net quantity, and goods sold in an earlier year come
//!   back at the cost of that year's layers. It covers a shortfall first: the units issued last
//!   had no layer. A return larger than everything the books issued has units the books never
//!   had a cost for: they stand at the front, before every purchase, and while any of them is
//!   left they are valued at the item's standard cost, or refused when it has none.
//! * Moves dated after the period end are dropped before validation, so a malformed later move is
//!   not reported by this period's valuation.
//!
//! Not supported, returned as [`StockError::Invalid`] instead of a number: an item whose valuation
//! method is not FIFO, a move of another item, negative quantities or values, returned goods with
//! no cost (above), a move that both receives and issues, a movement with a value but no quantity, and a voucher that both receives
//! and issues the item (godown transfer, stock journal), whose cost basis FIFO cannot know here.
//! A dedicated `StockError::Unsupported` variant is requested in `docs/interface-requests.md`
//! (T4); until the wave reviewer adds it these cases use `Invalid`.

use std::collections::{BTreeSet, VecDeque};

use ledgerly_core::{
    Date, Decimal, FinancialYear, MoneyError, Paise, Period, Qty, Rate, RoundingRule, VoucherId,
    round_rupees_to_paise,
};
use ledgerly_model::{OpeningStock, StockItem, StockMove, ValuationMethod};

use crate::other_methods::returned_goods_rate;
use crate::{ProvisionalReason, StockError, StockValuation, ValuationStatus};

/// An unconsumed cost layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Layer {
    pub(crate) qty: Decimal,
    /// What it cost; `None` for goods a customer returned that the books never issued.
    pub(crate) value: Option<Paise>,
}

fn invalid(field: &str, reason: impl Into<String>) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn dec_add(a: Decimal, b: Decimal) -> Result<Decimal, StockError> {
    a.checked_add(b)
        .ok_or(StockError::Money(MoneyError::Overflow))
}

fn dec_sub(a: Decimal, b: Decimal) -> Result<Decimal, StockError> {
    a.checked_sub(b)
        .ok_or(StockError::Money(MoneyError::Overflow))
}

fn financial_year(date: Date) -> Result<FinancialYear, StockError> {
    FinancialYear::containing(date)
        .map_err(|e| invalid("moves", format!("movement date {date}: {e}")))
}

/// Paise given up when `used` of `left` units of a layer worth `value` are consumed.
fn partial_cost(value: Paise, used: Decimal, left: Decimal) -> Result<Paise, StockError> {
    let paise = Decimal::from(value.get())
        .checked_mul(used)
        .and_then(|n| n.checked_div(left))
        .ok_or(StockError::Money(MoneyError::Overflow))?;
    let rupees = paise
        .checked_div(Decimal::ONE_HUNDRED)
        .ok_or(StockError::Money(MoneyError::Overflow))?;
    Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
}

/// Takes `qty`, less than the whole, off `layer` and returns it as a layer of its own.
fn split(layer: &mut Layer, qty: Decimal) -> Result<Layer, StockError> {
    let value = match layer.value {
        None => None,
        Some(whole) => {
            let cost = partial_cost(whole, qty, layer.qty)?;
            layer.value = Some(whole.checked_sub(cost)?);
            Some(cost)
        }
    };
    layer.qty = dec_sub(layer.qty, qty)?;
    Ok(Layer { qty, value })
}

/// Consumes `qty` from the oldest layers, puts what it took on `issued`, and returns the quantity
/// no layer could supply.
pub(crate) fn consume(
    layers: &mut VecDeque<Layer>,
    issued: &mut Vec<Layer>,
    qty: Decimal,
) -> Result<Decimal, StockError> {
    let mut remaining = qty;
    while remaining > Decimal::ZERO {
        let Some(front) = layers.front_mut() else {
            break;
        };
        if front.qty <= remaining {
            remaining = dec_sub(remaining, front.qty)?;
            issued.push(*front);
            layers.pop_front();
        } else {
            issued.push(split(front, remaining)?);
            remaining = Decimal::ZERO;
        }
    }
    Ok(remaining)
}

/// Puts `qty` of what was issued last back in front of `layers`, at the cost it left at, and
/// returns the quantity that was never issued.
pub(crate) fn put_back(
    layers: &mut VecDeque<Layer>,
    issued: &mut Vec<Layer>,
    qty: Decimal,
) -> Result<Decimal, StockError> {
    let mut left = qty;
    while left > Decimal::ZERO {
        let Some(last) = issued.last_mut() else {
            break;
        };
        if last.qty <= left {
            left = dec_sub(left, last.qty)?;
            layers.push_front(*last);
            issued.pop();
        } else {
            layers.push_front(split(last, left)?);
            left = Decimal::ZERO;
        }
    }
    Ok(left)
}

pub(crate) fn opening_layer(o: &OpeningStock) -> Result<Option<Layer>, StockError> {
    if o.qty.0.is_sign_negative() || o.rate.0.is_sign_negative() {
        return Err(invalid(
            "opening",
            "opening quantity and rate must not be negative",
        ));
    }
    if o.qty.0.is_zero() {
        return Ok(None);
    }
    let rupees = o
        .qty
        .0
        .checked_mul(o.rate.0)
        .ok_or(StockError::Money(MoneyError::Overflow))?;
    let value = round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?;
    Ok(Some(Layer {
        qty: o.qty.0,
        value: Some(value),
    }))
}

/// Checks one move; returns `false` for an all-zero move that changes nothing.
fn validate(item: &StockItem, m: &StockMove) -> Result<bool, StockError> {
    if m.item != item.id {
        return Err(invalid(
            "moves",
            format!(
                "a movement of stock item no. {} was given for {}",
                m.item.0, item.name
            ),
        ));
    }
    if m.qty_in.0.is_sign_negative() || m.qty_out.0.is_sign_negative() {
        return Err(invalid("moves", "movement quantities must not be negative"));
    }
    let has_in = !m.qty_in.0.is_zero();
    let has_out = !m.qty_out.0.is_zero();
    if has_in && has_out {
        return Err(invalid("moves", "a movement cannot both receive and issue"));
    }
    if !has_in && !has_out {
        if m.value.is_zero() {
            return Ok(false);
        }
        return Err(invalid(
            "moves",
            "a movement with a value but no quantity is not supported by FIFO",
        ));
    }
    if has_in && m.value.is_negative() {
        return Err(invalid("moves", "a receipt must not have a negative value"));
    }
    Ok(true)
}

/// Running state of one item's FIFO replay.
struct Book {
    layers: VecDeque<Layer>,
    /// The pieces of layers issued and not returned, latest last.
    issued: Vec<Layer>,
    shortfall: Decimal,
    first_negative: Option<Date>,
    year: FinancialYear,
}

impl Book {
    /// Quantity and value of the layers with a cost, and the quantity without one.
    fn totals(&self) -> Result<(Decimal, Paise, Decimal), StockError> {
        let mut qty = Decimal::ZERO;
        let mut value = Paise::ZERO;
        let mut no_cost = Decimal::ZERO;
        for layer in &self.layers {
            match layer.value {
                Some(cost) => {
                    qty = dec_add(qty, layer.qty)?;
                    value = value.checked_add(cost)?;
                }
                None => no_cost = dec_add(no_cost, layer.qty)?,
            }
        }
        Ok((qty, value, no_cost))
    }

    /// Merges the layers with a cost into one at `value / qty` (year-end collapse of annual
    /// FIFO). Returned goods with no cost stay apart, in front.
    fn collapse(&mut self) -> Result<(), StockError> {
        if self.layers.len() < 2 {
            return Ok(());
        }
        let (qty, value, no_cost) = self.totals()?;
        self.layers.clear();
        if !no_cost.is_zero() {
            self.layers.push_back(Layer {
                qty: no_cost,
                value: None,
            });
        }
        if !qty.is_zero() {
            self.layers.push_back(Layer {
                qty,
                value: Some(value),
            });
        }
        Ok(())
    }

    /// Takes `qty` back from a customer: a negative outward (module docs).
    fn take_back(&mut self, qty: Decimal) -> Result<(), StockError> {
        let cover = self.shortfall.min(qty);
        self.shortfall = dec_sub(self.shortfall, cover)?;
        let left = put_back(&mut self.layers, &mut self.issued, dec_sub(qty, cover)?)?;
        if left > Decimal::ZERO {
            self.layers.push_front(Layer {
                qty: left,
                value: None,
            });
        }
        Ok(())
    }

    /// Collapses the layers when `date` is in a later financial year than the previous move.
    fn enter_year(&mut self, date: Date) -> Result<(), StockError> {
        let fy = financial_year(date)?;
        if fy > self.year {
            self.collapse()?;
        }
        self.year = fy;
        Ok(())
    }

    /// Applies one validated movement.
    fn apply(&mut self, m: &StockMove) -> Result<(), StockError> {
        self.enter_year(m.date)?;
        if m.customer_return && m.qty_out.0.is_zero() {
            self.take_back(m.qty_in.0)?;
        } else if m.qty_out.0.is_zero() {
            self.layers.push_back(Layer {
                qty: m.qty_in.0,
                value: Some(m.value),
            });
            if self.shortfall > Decimal::ZERO {
                let cover = self.shortfall.min(m.qty_in.0);
                consume(&mut self.layers, &mut self.issued, cover)?;
                self.shortfall = dec_sub(self.shortfall, cover)?;
            }
        } else {
            let unmet = consume(&mut self.layers, &mut self.issued, m.qty_out.0)?;
            if unmet > Decimal::ZERO {
                self.shortfall = dec_add(self.shortfall, unmet)?;
                self.first_negative.get_or_insert(m.date);
            }
        }
        Ok(())
    }
}

/// Rejects a voucher that both receives and issues the item.
fn reject_in_out_vouchers(moves: &[&StockMove]) -> Result<(), StockError> {
    let receiving: BTreeSet<VoucherId> = moves
        .iter()
        .filter(|m| !m.qty_in.0.is_zero())
        .map(|m| m.voucher)
        .collect();
    let clash = moves
        .iter()
        .any(|m| !m.qty_out.0.is_zero() && receiving.contains(&m.voucher));
    if clash {
        return Err(invalid(
            "moves",
            "a voucher that both receives and issues the item (transfer or stock journal) is not supported by FIFO",
        ));
    }
    Ok(())
}

/// Values the closing stock of `item` at the end of `period` by FIFO.
///
/// Uses every movement dated on or before `period.to()`, collapsing the layers to one at
/// `value / qty` at each financial-year boundary. See the module documentation for the collapse,
/// rounding and negative-stock rules.
///
/// # Errors
/// [`StockError::Invalid`] for input FIFO cannot value (see the module documentation) and
/// [`StockError::Money`] on arithmetic overflow.
pub fn fifo(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<StockValuation, StockError> {
    match item.valuation {
        ValuationMethod::Fifo => {}
        ValuationMethod::AverageCost
        | ValuationMethod::LastPurchaseCost
        | ValuationMethod::StandardCost => {
            return Err(invalid(
                "valuation",
                "item is not set to FIFO; refusing to value it by another method",
            ));
        }
    }

    let mut in_period: Vec<&StockMove> = moves.iter().filter(|m| m.date <= period.to()).collect();
    in_period.sort_by_key(|m| m.date);
    let mut live: Vec<&StockMove> = Vec::with_capacity(in_period.len());
    for m in in_period {
        if validate(item, m)? {
            live.push(m);
        }
    }
    reject_in_out_vouchers(&live)?;

    let mut book = Book {
        layers: VecDeque::new(),
        issued: Vec::new(),
        shortfall: Decimal::ZERO,
        first_negative: None,
        year: financial_year(
            period
                .from()
                .min(live.first().map_or(Date::MAX, |m| m.date)),
        )?,
    };
    for o in &item.opening {
        if let Some(layer) = opening_layer(o)? {
            book.layers.push_back(layer);
        }
    }
    for m in live {
        book.apply(m)?;
    }

    let (cost_qty, cost_value, no_cost) = book.totals()?;
    let value = if no_cost.is_zero() {
        cost_value
    } else {
        let rupees = returned_goods_rate(item, period.to())?
            .checked_mul(no_cost)
            .ok_or(StockError::Money(MoneyError::Overflow))?;
        cost_value.checked_add(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)?
    };
    let qty = dec_sub(dec_add(cost_qty, no_cost)?, book.shortfall)?;

    let rate = if qty > Decimal::ZERO {
        Some(Rate(
            value
                .to_rupees()
                .checked_div(qty)
                .ok_or(StockError::Money(MoneyError::Overflow))?,
        ))
    } else {
        None
    };
    let status = match book.first_negative {
        Some(date) => ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
            item: item.id,
            date,
        }),
        None => ValuationStatus::Final,
    };
    Ok(StockValuation {
        item: item.id,
        as_of: period.to(),
        qty: Qty(qty),
        value,
        rate,
        status,
    })
}
