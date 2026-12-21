//! Average cost (periodic) valuation. **Card T3** implements this module.
//!
//! Frozen interface (plan card T3):
//!
//! ```text
//! pub fn average_cost(item: &StockItem, moves: &[StockMove], period: Period) -> Result<StockValuation, StockError>;
//! ```
//!
//! # Definition (ours, documented; spec open question 1)
//!
//! Over the period, the pool is the item's opening stock plus every inward movement dated inside
//! the period. The average rate is `pool value / pool quantity`, kept at full `Decimal`
//! precision. Closing quantity is `pool quantity - outward quantity`; closing value is
//! `closing quantity x pool value / pool quantity`, rounded once, half away from zero, to the
//! paisa. Outward movements consume at the average and their own `value` is ignored. Moves of
//! other items and moves dated after `period.to()` are ignored. This is **not** a claim about
//! TallyPrime's output until observed.
//!
//! # Goods returned by customers
//!
//! A return ([`StockMove::customer_return`]: a credit note with items, a rejection in) comes back at
//! cost, whatever the note's amount: it is a **negative outward**. The pool keeps its value and
//! quantity, what was issued shrinks, and the closing quantity is worth the pool rate. Sources,
//! read 2026-12-21:
//!
//! - the costing methods page (<https://help.tallysolutions.com/costing-methods/>): the rate is "the
//!   average cost of purchasing", and what is left is "the average cost with the quantity of the
//!   remaining stock"; a customer's return is no purchase;
//! - the average cost page (te9rel63 "Average Cost Valuation",
//!   <https://help.tallysolutions.com/docs/te9rel63/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>):
//!   goods sent back to a supplier are a negative inward, so goods a customer sends back are
//!   taken as its mirror, a negative outward;
//! - the sales return page (<https://help.tallysolutions.com/tally-prime/sales-process/sales-return-tally/>):
//!   "A sales return increases the stock by the returned quantity";
//! - the Stock Summary FAQ (<https://help.tallysolutions.com/stock-summary-faq-tally/>): where an
//!   item has no opening balance, a credit note's value "will not affect the closing balance", so
//!   the note's amount is not a cost.
//!
//! No page states the value of a customer return in words, and it is NOT VERIFIED against a
//! release. A return of more than the pool ever issued is worth the pool rate too, as any
//! remaining stock is. With no quantity in the pool there is no rate: the item's standard cost is
//! used, or the item is refused ([`crate::other_methods`]).
//!
//! # Refused
//!
//! Refused with [`StockError::Invalid`] (no provenance for a number, so no number): moves dated
//! before `period.from()`, a negative closing quantity, a move that is both in and out, negative
//! quantities or values, and an item's moves not sorted by `(date, voucher)`.
//!
//! A running quantity below zero at any point, with a non-negative closing quantity, yields
//! [`ValuationStatus::Provisional`] with the first date it went negative.
//!
//! # Pool adjustments (round s25)
//!
//! [`average_cost_adjusted`] also takes [`PoolAdjustment`]s, from the product's average cost
//! page (te9rel60 "Average Cost",
//! <https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>,
//! read 2026-11-29): a purchase against a receipt note's tracking number adds "the difference
//! between the Receipt Note value and Purchase value" to the inward cost, and a rejection out
//! against it is "reduced from the Inward Cost" (its quantity and value leave the pool). An
//! adjustment dated inside the period changes the pool; a pool left with no quantity but a
//! value, or with a negative quantity or value, is refused.

use ledgerly_core::{Date, Decimal, Paise, Period, Qty, Rate, RoundingRule, round_rupees_to_paise};
use ledgerly_model::{StockItem, StockMove};

use crate::other_methods::returned_goods_rate;
use crate::{ProvisionalReason, StockError, StockValuation, ValuationStatus};

/// The pool and running totals for one item over one period.
struct Pool {
    open_qty: Decimal,
    open_value: Paise,
    in_qty: Decimal,
    in_value: Paise,
    out_qty: Decimal,
    first_negative: Option<Date>,
}

impl Pool {
    fn pool_qty(&self) -> Result<Decimal, StockError> {
        checked(self.open_qty.checked_add(self.in_qty), "pool quantity")
    }

    fn pool_value(&self) -> Result<Paise, StockError> {
        Ok(self.open_value.checked_add(self.in_value)?)
    }

    fn closing_qty(&self) -> Result<Decimal, StockError> {
        checked(
            self.pool_qty()?.checked_sub(self.out_qty),
            "closing quantity",
        )
    }
}

fn invalid(field: &str, reason: impl Into<String>) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn checked(v: Option<Decimal>, field: &str) -> Result<Decimal, StockError> {
    v.ok_or_else(|| invalid(field, "decimal overflow"))
}

/// A change to an item's average cost pool that is not a movement (module docs): `qty` leaves
/// the pool and `value` is added to the pool value (negative to reduce it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolAdjustment {
    /// The date of the voucher that makes it.
    pub date: Date,
    /// Quantity taken off the pool's inward quantity, in base units (zero for a bill difference).
    pub qty_off: Qty,
    /// Added to the pool's inward value.
    pub value: Paise,
}

fn build_pool(
    item: &StockItem,
    moves: &[StockMove],
    adjustments: &[PoolAdjustment],
    period: Period,
) -> Result<Pool, StockError> {
    let mut open_qty = Decimal::ZERO;
    let mut open_value = Paise::new(0);
    for o in &item.opening {
        if o.qty.0.is_sign_negative() || o.rate.0.is_sign_negative() {
            return Err(invalid("opening", "negative opening quantity or rate"));
        }
        open_qty = checked(open_qty.checked_add(o.qty.0), "opening quantity")?;
        let rupees = checked(o.qty.0.checked_mul(o.rate.0), "opening value")?;
        let v = round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?;
        open_value = open_value.checked_add(v)?;
    }
    let mut pool = Pool {
        open_qty,
        open_value,
        in_qty: Decimal::ZERO,
        in_value: Paise::new(0),
        out_qty: Decimal::ZERO,
        first_negative: None,
    };
    let mut running = open_qty;
    let mut last: Option<(Date, ledgerly_core::VoucherId)> = None;
    let mut dated: Vec<&PoolAdjustment> = Vec::with_capacity(adjustments.len());
    for a in adjustments {
        if a.date > period.to() {
            continue;
        }
        if a.date < period.from() {
            return Err(invalid(
                "adjustments",
                "an adjustment before the period start needs a carried-in opening, which is not supported",
            ));
        }
        dated.push(a);
    }
    dated.sort_by_key(|a| a.date);
    let mut pending = dated.into_iter().peekable();
    for m in moves.iter().filter(|m| m.item == item.id) {
        if last.is_some_and(|l| l > (m.date, m.voucher)) {
            return Err(invalid(
                "moves",
                "stock moves must be sorted by (date, voucher)",
            ));
        }
        last = Some((m.date, m.voucher));
        if m.date > period.to() {
            continue;
        }
        if m.date < period.from() {
            return Err(invalid(
                "moves",
                "movements before the period start need a carried-in opening, which is not supported",
            ));
        }
        while let Some(a) = pending.next_if(|a| a.date < m.date) {
            adjust(&mut pool, &mut running, a)?;
        }
        apply(&mut pool, &mut running, m)?;
    }
    for a in pending {
        adjust(&mut pool, &mut running, a)?;
    }
    let pool_qty = pool.pool_qty()?;
    let pool_value = pool.pool_value()?;
    if (pool_qty.is_sign_negative() && !pool_qty.is_zero())
        || pool_value.is_negative()
        || (pool_qty.is_zero() && !pool_value.is_zero())
    {
        return Err(invalid(
            "adjustments",
            "the bill differences and rejections leave the average cost pool with a negative quantity or value, or a value with no quantity, which has no rule",
        ));
    }
    Ok(pool)
}

fn adjust(pool: &mut Pool, running: &mut Decimal, a: &PoolAdjustment) -> Result<(), StockError> {
    if a.qty_off.0.is_sign_negative() && !a.qty_off.0.is_zero() {
        return Err(invalid(
            "adjustments",
            "negative quantity taken off the pool",
        ));
    }
    pool.in_qty = checked(pool.in_qty.checked_sub(a.qty_off.0), "inward quantity")?;
    pool.in_value = pool.in_value.checked_add(a.value)?;
    *running = checked(running.checked_sub(a.qty_off.0), "running quantity")?;
    if running.is_sign_negative() && !running.is_zero() && pool.first_negative.is_none() {
        pool.first_negative = Some(a.date);
    }
    Ok(())
}

fn apply(pool: &mut Pool, running: &mut Decimal, m: &StockMove) -> Result<(), StockError> {
    let (q_in, q_out) = (m.qty_in.0, m.qty_out.0);
    if q_in.is_sign_negative() || q_out.is_sign_negative() {
        return Err(invalid("moves", "negative movement quantity"));
    }
    if !q_in.is_zero() && !q_out.is_zero() {
        return Err(invalid("moves", "a movement cannot be both in and out"));
    }
    if !q_in.is_zero() {
        if m.value.is_negative() {
            return Err(invalid("moves", "negative inward value"));
        }
        if m.customer_return {
            pool.out_qty = checked(pool.out_qty.checked_sub(q_in), "outward quantity")?;
        } else {
            pool.in_qty = checked(pool.in_qty.checked_add(q_in), "inward quantity")?;
            pool.in_value = pool.in_value.checked_add(m.value)?;
        }
        *running = checked(running.checked_add(q_in), "running quantity")?;
    }
    if !q_out.is_zero() {
        pool.out_qty = checked(pool.out_qty.checked_add(q_out), "outward quantity")?;
        *running = checked(running.checked_sub(q_out), "running quantity")?;
        if running.is_sign_negative() && !running.is_zero() && pool.first_negative.is_none() {
            pool.first_negative = Some(m.date);
        }
    }
    Ok(())
}

/// Closing stock of `item` at `period.to()` under periodic average cost (definition in the
/// module docs).
///
/// # Errors
/// [`StockError::Money`] on overflow; [`StockError::Invalid`] for the refused inputs listed in
/// the module docs.
pub fn average_cost(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<StockValuation, StockError> {
    average_cost_adjusted(item, moves, &[], period)
}

/// [`average_cost`] with the item's pool adjustments (module docs). Adjustments of the item
/// only are passed; their order does not matter.
///
/// # Errors
/// As [`average_cost`], and [`StockError::Invalid`] for an adjustment before the period or one
/// that leaves the pool with a negative quantity or value, or a value with no quantity.
pub fn average_cost_adjusted(
    item: &StockItem,
    moves: &[StockMove],
    adjustments: &[PoolAdjustment],
    period: Period,
) -> Result<StockValuation, StockError> {
    let pool = build_pool(item, moves, adjustments, period)?;
    let closing_qty = pool.closing_qty()?;
    if closing_qty.is_sign_negative() && !closing_qty.is_zero() {
        return Err(invalid(
            "qty",
            "closing quantity is negative; its valuation has no verified rule yet",
        ));
    }
    let pool_qty = pool.pool_qty()?;
    let (value, rate) = if pool_qty.is_zero() && closing_qty.is_zero() {
        (Paise::new(0), None)
    } else if pool_qty.is_zero() {
        // Only goods customers returned: nothing bought gives them a cost.
        let rate = returned_goods_rate(item, period.to())?;
        let rupees = checked(rate.checked_mul(closing_qty), "closing value")?;
        (
            round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?,
            Some(Rate(rate)),
        )
    } else {
        let pool_rupees = pool.pool_value()?.to_rupees();
        let rate = checked(pool_rupees.checked_div(pool_qty), "average rate")?;
        let closing_rupees = checked(
            pool_rupees
                .checked_mul(closing_qty)
                .and_then(|n| n.checked_div(pool_qty)),
            "closing value",
        )?;
        (
            round_rupees_to_paise(closing_rupees, RoundingRule::HalfUpToPaise)?,
            Some(Rate(rate)),
        )
    };
    let status = match pool.first_negative {
        Some(date) => ValuationStatus::Provisional(ProvisionalReason::NegativeStock {
            item: item.id,
            date,
        }),
        None => ValuationStatus::Final,
    };
    Ok(StockValuation {
        item: item.id,
        as_of: period.to(),
        qty: Qty(closing_qty),
        value,
        rate,
        status,
    })
}

/// Cost of goods consumed in the period: opening value + inward value - closing value (R3,
/// "consumption"). Uses the same pool and rounding as [`average_cost`].
///
/// # Errors
/// As [`average_cost`].
pub fn average_consumption(
    item: &StockItem,
    moves: &[StockMove],
    period: Period,
) -> Result<Paise, StockError> {
    let pool = build_pool(item, moves, &[], period)?;
    let closing = average_cost(item, moves, period)?;
    Ok(pool.pool_value()?.checked_sub(closing.value)?)
}
