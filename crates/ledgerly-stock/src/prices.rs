//! Price levels and price lists (round s25).
//!
//! Sources, read 2026-11-29: the price list page (<https://help.tallysolutions.com/price-list/>)
//! and the sales with price list page (<https://help.tallysolutions.com/sales-with-price-list/>).
//! A price list is set per price level with an Applicable From date; each item has rates and
//! discounts by quantity slab with From and Less Than, both blank meaning any quantity; revised
//! prices are entered under a later Applicable From date; an invoice's rate comes from the list
//! of the selected level by stock item, voucher date and quantity.
//!
//! Worked out here: for a level, the list with the latest Applicable From on or before the date
//! applies, and in it the slab with `from <= qty < less_than` (a blank bound is no bound). The
//! pages say no more about the bounds, so the From is taken as inclusive and the Less Than as
//! exclusive, as the words say. A quantity in no slab, a date before every list of the level, or
//! a level with no list has no listed price: `None`, never a guessed rate.

use std::collections::BTreeSet;

use ledgerly_core::{Date, Decimal, Qty, Rate};
use ledgerly_model::{PriceList, PriceSlab, StockItem};

use crate::StockError;

/// A rate and discount read off a price list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedPrice {
    /// The rate per unit, in rupees.
    pub rate: Rate,
    /// The discount in percent, if the slab has one.
    pub discount_percent: Option<Rate>,
    /// The Applicable From date of the list the price came from.
    pub applicable_from: Date,
}

fn invalid(reason: String) -> StockError {
    StockError::Invalid {
        field: "price list".to_owned(),
        reason,
    }
}

fn below_zero(q: Option<Qty>) -> bool {
    q.is_some_and(|q| q.0 < Decimal::ZERO)
}

fn check_slab(level: &str, s: &PriceSlab) -> Result<(), StockError> {
    if s.rate.0 < Decimal::ZERO || below_zero(s.from) || below_zero(s.less_than) {
        return Err(invalid(format!(
            "{level}: a rate or quantity cannot be below zero"
        )));
    }
    if let (Some(from), Some(less_than)) = (s.from, s.less_than)
        && from.0 >= less_than.0
    {
        return Err(invalid(format!(
            "{level}: a slab's From ({}) must be less than its Less Than ({})",
            from.0, less_than.0
        )));
    }
    if let Some(d) = s.discount_percent
        && (d.0 < Decimal::ZERO || d.0 > Decimal::ONE_HUNDRED)
    {
        return Err(invalid(format!(
            "{level}: a discount must be from 0 to 100 per cent, not {}",
            d.0
        )));
    }
    Ok(())
}

/// Whether two slabs hold a quantity in common (a blank From has no lower bound and a blank Less
/// Than no upper bound).
fn overlaps(a: &PriceSlab, b: &PriceSlab) -> bool {
    // [a.from, a.less_than) and [b.from, b.less_than) overlap when each starts before the other
    // ends.
    let starts_before_end = |s: &PriceSlab, e: &PriceSlab| match (s.from, e.less_than) {
        (Some(from), Some(less_than)) => from.0 < less_than.0,
        (None, Some(_) | None) | (Some(_), None) => true,
    };
    starts_before_end(a, b) && starts_before_end(b, a)
}

fn check_list(l: &PriceList) -> Result<(), StockError> {
    let level = l.level.trim();
    if level.is_empty() {
        return Err(invalid("a price list needs a price level name".to_owned()));
    }
    if l.slabs.is_empty() {
        return Err(invalid(format!(
            "{level} from {}: the list has no rate",
            l.applicable_from
        )));
    }
    for (i, s) in l.slabs.iter().enumerate() {
        check_slab(level, s)?;
        if l.slabs.iter().skip(i + 1).any(|t| overlaps(s, t)) {
            return Err(invalid(format!(
                "{level} from {}: quantity slabs overlap; one quantity would have two rates",
                l.applicable_from
            )));
        }
    }
    Ok(())
}

/// Check an item's price lists before it is saved.
///
/// # Errors
/// [`StockError::Invalid`] for a list with a blank level name or no slab, a level and Applicable
/// From date given twice, a rate or bound below zero, a slab whose From is not less than its Less
/// Than, a discount outside 0 to 100 per cent, or overlapping slabs in one list.
pub fn check_item(item: &StockItem) -> Result<(), StockError> {
    let mut seen = BTreeSet::new();
    for l in &item.prices {
        check_list(l)?;
        if !seen.insert((l.level.trim(), l.applicable_from)) {
            return Err(invalid(format!(
                "{} from {}: the level and date are given twice; one list per level and date",
                l.level.trim(),
                l.applicable_from
            )));
        }
    }
    Ok(())
}

fn holds(s: &PriceSlab, qty: Qty) -> bool {
    s.from.is_none_or(|f| qty.0 >= f.0) && s.less_than.is_none_or(|l| qty.0 < l.0)
}

/// The price of `qty` units of `item` at `level` on `date`, or `None` when no list of the level
/// applies on the date or no slab of it holds the quantity. Level names compare after trimming.
#[must_use]
pub fn price(item: &StockItem, level: &str, date: Date, qty: Qty) -> Option<ListedPrice> {
    let level = level.trim();
    let list = item
        .prices
        .iter()
        .filter(|l| l.level.trim() == level && l.applicable_from <= date)
        .max_by_key(|l| l.applicable_from)?;
    let slab = list.slabs.iter().find(|s| holds(s, qty))?;
    Some(ListedPrice {
        rate: slab.rate,
        discount_percent: slab.discount_percent,
        applicable_from: list.applicable_from,
    })
}

/// Every price level named by any item's lists, sorted and once each.
pub fn levels<'a>(items: impl IntoIterator<Item = &'a StockItem>) -> Vec<String> {
    let set: BTreeSet<&str> = items
        .into_iter()
        .flat_map(|i| i.prices.iter().map(|l| l.level.trim()))
        .collect();
    set.into_iter().map(str::to_owned).collect()
}
