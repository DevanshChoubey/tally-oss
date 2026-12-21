//! Last purchase cost and standard cost valuation; dispatch by method. **Card T5** implements this module.
//!
//! Frozen interface (plan card T5):
//!
//! ```text
//! pub fn last_purchase_cost(item: &StockItem, moves: &[StockMove], period: Period) -> Result<StockValuation, StockError>;
//! pub fn standard_cost(item: &StockItem, moves: &[StockMove], period: Period) -> Result<StockValuation, StockError>;
//! pub fn value_item(item: &StockItem, moves: &[StockMove], period: Period) -> Result<StockValuation, StockError>;
//! ```
//!
//! # Closing quantity
//!
//! Both methods value the closing quantity at `period.to()`: the item's opening stock plus every
//! receipt minus every issue dated on or before `period.to()`, across godowns and batches.
//! Moves of other items and moves after the period end are ignored. `period.from()` plays no part
//! (the closing quantity is a running balance since books-begin). The moves need not be sorted.
//! Refused with [`StockError::Invalid`] (no number): a negative quantity or value, a move that
//! both receives and issues, and a negative opening quantity or rate. A running quantity below zero
//! on any date gives [`ValuationStatus::Provisional`] with the first date it went negative (the
//! same rule as the average and FIFO methods).
//!
//! # Stock below zero
//!
//! A closing quantity below zero is worth the method's rate times that quantity, a negative value,
//! and is provisional (round s110; it used to have no figure, which stopped the profit and loss
//! and the balance sheet for one item). The Stock Summary FAQ
//! (<https://help.tallysolutions.com/stock-summary-faq-tally/>, read 2026-12-21) says of goods sold
//! from a godown that holds none that "the closing value and quantity show negative", and tells
//! "how can I correct negative balances in closing stock values"; the costing methods page's value is the rate times "the
//! quantity of the remaining stock". The goods sold and not yet bought are then a cost of the
//! period at the rate known today, in place of no cost at all. With no purchase and no opening
//! stock there is no rate, and the item is refused with what the same FAQ says to do: record the
//! missing purchase, or correct the opening quantity. That no page gives the amount, and that a
//! release shows this one, is NOT VERIFIED.
//!
//! FIFO has no layer for units it never received, so it shows them at nothing, provisional
//! ([`crate::fifo`]).
//!
//! # Last purchase cost
//!
//! Closing quantity times the unit rate of the latest receipt dated on or before `period.to()`:
//! `value = closing quantity x receipt value / receipt quantity`, rounded once, half away from
//! zero, to the paisa; the reported rate is `receipt value / receipt quantity` at full precision
//! (`docs/research/03-inventory.md`, valuation worked examples, item 8: 40 x 15 = 600). The latest
//! receipt is the one with the greatest `(date, voucher)`.
//!
//! Goods a customer returns ([`StockMove::customer_return`]) are no purchase: they add to the closing
//! quantity and never set the rate, which stays that of the latest true purchase ("the rate at
//! which you made the last purchase",
//! <https://help.tallysolutions.com/costing-methods/>, read 2026-12-21; [`crate::avg`] has the
//! sources on returns). Goods received at no value (a free quantity on a bill, a sample) were not
//! purchased at any rate, so they add to the quantity and do not set the rate either: a line of
//! free goods on the last bill would otherwise value the whole stock at nothing. Only when every
//! receipt was free is the rate nil. Stock journal transfers are left out before valuation, and a stock journal that
//! produces an item valued this way is refused (round s25, [`crate::journal`]). A
//! zero closing quantity is worth nothing without needing a rate.
//!
//! Until something is purchased the rate is that of the opening stock: its value over its quantity
//! (round s110; it used to be refused). The Stock Items FAQ
//! (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-21): "Closing stock valuation
//! considers the opening balance of stock item as on date, and the transactions recorded with that
//! stock item", and the opening is the only cost the books then hold. No page says so of last
//! purchase cost by name.
//!
//! # Standard cost
//!
//! Closing quantity times the item's standard cost with the latest `from` on or before
//! `period.to()`, rounded half away from zero to the paisa. **No fallback**: when the item has no
//! standard cost dated on or before that date the result is [`StockError::NoStandardCost`], even
//! when the closing quantity is zero, and never the last purchase rate. Two standard costs
//! with the same `from` and different rates are ambiguous and refused with
//! [`StockError::Invalid`]; a negative standard rate is refused too.
//!
//! Two figures need no such cost and are given beside the method (round s110). **Nothing held** is
//! worth nothing at any rate ([`nothing_held`]). **The opening stock** is what the books begin
//! with, so [`opening_valuation`] takes the cost in force on the first day of the books when none
//! is dated before it: a cost entered from that day used to leave the first year without a profit
//! and loss.
//!
//! Neither method starts afresh at a year end: the last purchase may be of an earlier year, and
//! the costing methods page works an annual opening for the FIFO and LIFO methods only.
//!
//! # Returned goods with no cost
//!
//! Goods a customer returns when the books hold no cost for them (sold before the books began, with
//! no purchase and no opening stock) are valued at the item's standard cost under every method, or
//! refused when it has none. The Stock Summary FAQ
//! (<https://help.tallysolutions.com/stock-summary-faq-tally/>, read 2026-12-21) says of a credit
//! note in a company whose items have no opening balance that "this value will not affect the
//! closing balance", and gives the standard cost as the remedy: "the value are reflected" once it
//! is entered. This app refuses in place of showing the goods at nothing.
//!
//! # Dispatch
//!
//! [`value_item`] picks the method from `item.valuation`, matching every variant.

use ledgerly_core::round_rupees_to_paise;
use ledgerly_core::{Date, Decimal, MoneyError, Paise, Period, Qty, Rate, RoundingRule};
use ledgerly_model::{StockItem, StockMove, ValuationMethod};

use crate::negative::{first_negative_with_opening, opening_qty};
use crate::{ProvisionalReason, StockError, StockValuation, ValuationStatus, avg, fifo};

fn invalid(field: &str, reason: impl Into<String>) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn overflow() -> StockError {
    StockError::Money(MoneyError::Overflow)
}

/// Closing quantity at `as_of` and whether the history was ever negative up to then.
fn closing_position(
    item: &StockItem,
    moves: &[StockMove],
    as_of: Date,
) -> Result<(Decimal, ValuationStatus), StockError> {
    let mut qty = opening_qty(item)?;
    for o in &item.opening {
        if o.rate.0 < Decimal::ZERO {
            return Err(invalid("opening", "negative opening rate"));
        }
    }
    for m in moves
        .iter()
        .filter(|m| m.item == item.id && m.date <= as_of)
    {
        let (q_in, q_out) = (m.qty_in.0, m.qty_out.0);
        if q_in < Decimal::ZERO || q_out < Decimal::ZERO {
            return Err(invalid("moves", "negative movement quantity"));
        }
        if !q_in.is_zero() && !q_out.is_zero() {
            return Err(invalid("moves", "a movement cannot be both in and out"));
        }
        if !q_in.is_zero() && m.value.is_negative() {
            return Err(invalid("moves", "negative inward value"));
        }
        qty = qty
            .checked_add(q_in)
            .and_then(|r| r.checked_sub(q_out))
            .ok_or_else(overflow)?;
    }
    let status = match first_negative_with_opening(item, moves, as_of)? {
        Some(date) => ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
            item: item.id,
            date,
        }),
        None => ValuationStatus::Final,
    };
    Ok((qty, status))
}

fn round(rupees: Decimal) -> Result<Paise, StockError> {
    Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
}

/// Closing stock of `item` at `period.to()` at the rate of its last receipt (module docs).
///
/// # Errors
/// [`StockError::Invalid`] for the refused inputs in the module docs; [`StockError::Money`] on
/// overflow.
pub fn last_purchase_cost(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<StockValuation, StockError> {
    let as_of = period.to();
    let (qty, status) = closing_position(item, moves, as_of)?;
    if qty.is_zero() {
        return Ok(StockValuation {
            item: item.id,
            as_of,
            qty: Qty(qty),
            value: Paise::new(0),
            rate: None,
            status,
        });
    }
    let last = last_purchase(
        moves
            .iter()
            .filter(|m| m.item == item.id && m.date <= as_of),
    )
    .map(|m| (m.value, m.qty_in.0));
    let basis = match last {
        Some(purchase) => Some(purchase),
        None => opening_cost(item)?,
    };
    let (closing_rupees, rate) = if let Some((cost, bought)) = basis {
        let cost = cost.to_rupees();
        (
            cost.checked_mul(qty).and_then(|n| n.checked_div(bought)),
            cost.checked_div(bought).ok_or_else(overflow)?,
        )
    } else {
        let rate = no_rate(item, qty, as_of)?;
        (rate.checked_mul(qty), rate)
    };
    Ok(StockValuation {
        item: item.id,
        as_of,
        qty: Qty(qty),
        value: round(closing_rupees.ok_or_else(overflow)?)?,
        rate: Some(Rate(rate)),
        status,
    })
}

/// The receipt whose rate is the last purchase cost: the latest one at a value, else (all of them
/// free) the latest. Goods a customer returned are no purchase (module docs).
pub(crate) fn last_purchase<'a>(
    moves: impl Iterator<Item = &'a StockMove>,
) -> Option<&'a StockMove> {
    moves
        .filter(|m| m.qty_in.0 > Decimal::ZERO && !m.customer_return)
        .max_by_key(|m| (!m.value.is_zero(), m.date, m.voucher))
}

/// Value and quantity of the item's opening stock, each row rounded half away from zero to the
/// paisa as the other methods do; `None` when there is no quantity.
fn opening_cost(item: &StockItem) -> Result<Option<(Paise, Decimal)>, StockError> {
    let qty = opening_qty(item)?;
    if qty.is_zero() {
        return Ok(None);
    }
    let mut value = Paise::ZERO;
    for o in &item.opening {
        value = value.checked_add(round(o.qty.0.checked_mul(o.rate.0).ok_or_else(overflow)?)?)?;
    }
    Ok(Some((value, qty)))
}

/// The standard rate in force on `as_of`: the entry with the latest `from` on or before it.
pub(crate) fn standard_rate(item: &StockItem, as_of: Date) -> Result<Decimal, StockError> {
    let latest = item
        .standard_costs
        .iter()
        .filter(|s| s.from <= as_of)
        .map(|s| s.from)
        .max()
        .ok_or(StockError::NoStandardCost {
            item: item.id,
            date: as_of,
        })?;
    let mut rate: Option<Decimal> = None;
    for s in item.standard_costs.iter().filter(|s| s.from == latest) {
        if s.rate.0 < Decimal::ZERO {
            return Err(invalid("standard_costs", "negative standard cost"));
        }
        match rate {
            Some(r) if r != s.rate.0 => {
                return Err(invalid(
                    "standard_costs",
                    format!("two different standard costs are dated {latest}"),
                ));
            }
            Some(_) | None => rate = Some(s.rate.0),
        }
    }
    rate.ok_or(StockError::NoStandardCost {
        item: item.id,
        date: as_of,
    })
}

/// The rate for a closing quantity `qty` that no purchase and no opening stock gives a cost for:
/// goods customers returned have the item's standard cost; goods sold and never received have none.
///
/// # Errors
/// [`StockError::Invalid`] naming the item and what to enter; as [`returned_goods_rate`].
pub(crate) fn no_rate(item: &StockItem, qty: Decimal, as_of: Date) -> Result<Decimal, StockError> {
    if qty < Decimal::ZERO {
        return Err(invalid(
            crate::returns::REFUSED_FIELD,
            format!(
                "'{}' is {} below zero on {as_of} and has no purchase or opening stock to take a cost from, so its value is not shown; record the missing purchase, or enter its opening quantity and rate",
                item.name,
                qty.abs().normalize()
            ),
        ));
    }
    returned_goods_rate(item, as_of)
}

/// The rate for goods a customer returned that the books hold no cost for (module docs): the
/// standard cost in force on `as_of`.
///
/// # Errors
/// [`StockError::Invalid`] naming the item and what to enter when it has no standard cost;
/// whatever else [`standard_cost`] refuses about the rate.
pub(crate) fn returned_goods_rate(item: &StockItem, as_of: Date) -> Result<Decimal, StockError> {
    match standard_rate(item, as_of) {
        Err(StockError::NoStandardCost { .. }) => Err(invalid(
            crate::returns::REFUSED_FIELD,
            format!(
                "goods of '{}' came back from a customer and the books hold no cost for them on {as_of}, so their value is not shown; enter the opening stock or the purchase they came from, or a standard cost on the item",
                item.name
            ),
        )),
        other => other,
    }
}

/// Closing stock of `item` at `period.to()` at its dated standard cost (module docs). There is no
/// fallback to another rate.
///
/// # Errors
/// [`StockError::NoStandardCost`] when no standard cost is dated on or before `period.to()`;
/// [`StockError::Invalid`] for the refused inputs in the module docs; [`StockError::Money`] on
/// overflow.
pub fn standard_cost(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<StockValuation, StockError> {
    let as_of = period.to();
    let rate = standard_rate(item, as_of)?;
    let (qty, status) = closing_position(item, moves, as_of)?;
    let rupees = qty.checked_mul(rate).ok_or_else(overflow)?;
    Ok(StockValuation {
        item: item.id,
        as_of,
        qty: Qty(qty),
        value: round(rupees)?,
        rate: Some(Rate(rate)),
        status,
    })
}

/// The valuation of an item of which nothing is held at `as_of`: nil under every method, with the
/// status its history gives. `None` when something is held.
///
/// # Errors
/// [`StockError::Invalid`] for the refused inputs in the module docs; [`StockError::Money`] on
/// overflow.
pub fn nothing_held(
    item: &StockItem,
    moves: &[StockMove],
    as_of: Date,
) -> Result<Option<StockValuation>, StockError> {
    let (qty, status) = closing_position(item, moves, as_of)?;
    Ok(qty.is_zero().then_some(StockValuation {
        item: item.id,
        as_of,
        qty: Qty(qty),
        value: Paise::ZERO,
        rate: None,
        status,
    }))
}

/// The item's opening stock, the stock the books begin with on `books_begin`, valued on `as_of`, a
/// day before them. At standard cost with none dated by then it takes the cost in force on
/// `books_begin` (module docs).
///
/// # Errors
/// As [`value_item`], with no cost on or before `books_begin` for a quantity at standard cost.
pub fn opening_valuation(
    item: &StockItem,
    as_of: Date,
    books_begin: Date,
) -> Result<StockValuation, StockError> {
    let day = |d: Date| Period::new(d, d).map_err(|e| invalid("as_of", e.to_string()));
    match value_item(item, &[], day(as_of)?) {
        Err(StockError::NoStandardCost { .. }) => match nothing_held(item, &[], as_of)? {
            Some(nil) => Ok(nil),
            None => Ok(StockValuation {
                as_of,
                ..value_item(item, &[], day(books_begin)?)?
            }),
        },
        other => other,
    }
}

/// Values `item` with the method set on the item.
///
/// # Errors
/// Whatever the chosen method returns.
pub fn value_item(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<StockValuation, StockError> {
    match item.valuation {
        ValuationMethod::AverageCost => avg::average_cost(item, moves, period),
        ValuationMethod::Fifo => fifo::fifo(item, moves, period),
        ValuationMethod::LastPurchaseCost => last_purchase_cost(item, moves, period),
        ValuationMethod::StandardCost => standard_cost(item, moves, period),
    }
}
