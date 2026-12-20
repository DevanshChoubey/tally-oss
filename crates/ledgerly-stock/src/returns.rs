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
//! No third reading is worked out for a method. When the note names no purchase, every inward
//! lot dated before it that could have held the goods is tried, and all must agree.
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

use ledgerly_core::{Paise, Qty, VoucherId};
use ledgerly_model::{StockItem, StockMove, ValuationMethod};

use crate::{StockError, StockValuation};

/// The most readings tried for one item.
const MAX_READINGS: usize = 64;

/// A debit note line with an amount and no quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCut {
    /// How the note is named to the user.
    pub name: String,
    /// The amount.
    pub amount: Paise,
}

/// The debit notes of one item and the purchases of the books.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemReturns {
    /// The debit notes with a quantity of the item, by voucher, with how each is named.
    pub notes: BTreeMap<VoucherId, String>,
    /// The price cuts of the item.
    pub cuts: Vec<PriceCut>,
    /// The purchase and receipt note vouchers of the books.
    pub purchases: BTreeSet<VoucherId>,
}

fn refuse(reason: String) -> StockError {
    StockError::Invalid {
        field: "stock return".to_owned(),
        reason,
    }
}

fn note_names(returns: &ItemReturns) -> String {
    let mut names: Vec<&str> = returns.notes.values().map(String::as_str).collect();
    names.extend(returns.cuts.iter().map(|c| c.name.as_str()));
    names.join(", ")
}

/// Values `item` with `value` over its `moves`, taking its debit notes into account as the
/// module docs say.
///
/// # Errors
/// [`StockError::Invalid`] whose reason names the note when the two readings differ, no purchase
/// could have held the goods, a price cut cannot be applied, or `value` refuses; any other error
/// `value` gives.
pub fn value_with_returns(
    item: &StockItem,
    moves: &[StockMove],
    returns: &ItemReturns,
    value: impl Fn(&[StockMove]) -> Result<StockValuation, StockError>,
) -> Result<StockValuation, StockError> {
    let mut own: Vec<StockMove> = moves
        .iter()
        .filter(|m| m.item == item.id)
        .copied()
        .collect();
    apply_cuts(item, &mut own, returns)?;
    let returned: Vec<StockMove> = own
        .iter()
        .filter(|m| returns.notes.contains_key(&m.voucher) && !m.qty_out.0.is_zero())
        .copied()
        .collect();
    let as_issued = value(&own)?;
    if returned.is_empty() {
        return Ok(as_issued);
    }
    let mut readings = Vec::new();
    take_off(own, &returned, &returns.purchases, &mut readings)?;
    if readings.is_empty() {
        return Err(refuse(format!(
            "no purchase of '{}' can have held the goods that {} returns, so its value is not shown",
            item.name,
            note_names(returns)
        )));
    }
    for reading in &readings {
        let taken = value(reading)?;
        if taken.qty != as_issued.qty || taken.value != as_issued.value {
            let apart = as_issued
                .value
                .get()
                .saturating_sub(taken.value.get())
                .saturating_abs();
            return Err(refuse(format!(
                "{} returns goods at a rate other than their cost, so the closing value of '{}' is not settled: it is {} or {}, {} apart",
                note_names(returns),
                item.name,
                as_issued.value.to_rupees(),
                taken.value.to_rupees(),
                Paise::new(apart).to_rupees()
            )));
        }
    }
    Ok(as_issued)
}

/// Takes the price cuts off the first purchase (average cost), or says why they cannot be.
fn apply_cuts(
    item: &StockItem,
    own: &mut [StockMove],
    returns: &ItemReturns,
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
            "{} has an amount and no quantity for '{}', and there is no purchase to take it off, so its value is not shown",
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

/// Every way to take the `returned` outward moves off the purchases they could have come from:
/// each reading is `moves` without the returns and with the lots they came from reduced.
fn take_off(
    moves: Vec<StockMove>,
    returned: &[StockMove],
    purchases: &BTreeSet<VoucherId>,
    out: &mut Vec<Vec<StockMove>>,
) -> Result<(), StockError> {
    let Some((ret, rest)) = returned.split_first() else {
        if out.len() >= MAX_READINGS {
            return Err(refuse(
                "too many purchases could have held the returned goods, so the value is not shown"
                    .to_owned(),
            ));
        }
        out.push(moves);
        return Ok(());
    };
    let Some(at) = moves.iter().position(|m| m == ret) else {
        return Ok(());
    };
    let without: Vec<StockMove> = moves
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != at)
        .map(|(_, m)| *m)
        .collect();
    for (index, lot) in without.iter().enumerate() {
        let Some((left_qty, left_value)) = remainder(lot, ret, purchases)? else {
            continue;
        };
        let reduced = (!left_qty.0.is_zero()).then_some(StockMove {
            qty_in: left_qty,
            value: left_value,
            ..*lot
        });
        let branch: Vec<StockMove> = without
            .iter()
            .enumerate()
            .filter_map(|(i, m)| if i == index { reduced } else { Some(*m) })
            .collect();
        take_off(branch, rest, purchases, out)?;
    }
    Ok(())
}

/// What is left of `lot` after `ret` is taken off it, or `None` when the lot cannot have held the
/// goods: not a purchase, not before the return, another batch, or too small.
fn remainder(
    lot: &StockMove,
    ret: &StockMove,
    purchases: &BTreeSet<VoucherId>,
) -> Result<Option<(Qty, Paise)>, StockError> {
    let held = !lot.qty_in.0.is_zero()
        && purchases.contains(&lot.voucher)
        && (lot.date, lot.voucher) < (ret.date, ret.voucher)
        && (ret.batch.is_none() || lot.batch == ret.batch);
    if !held {
        return Ok(None);
    }
    let left = lot
        .qty_in
        .0
        .checked_sub(ret.qty_out.0)
        .ok_or_else(|| refuse("quantity overflow".to_owned()))?;
    if left.is_sign_negative() && !left.is_zero() {
        return Ok(None);
    }
    let value_left = lot.value.checked_sub(ret.value)?;
    if value_left.is_negative() || left.is_zero() != value_left.is_zero() {
        return Ok(None);
    }
    Ok(Some((Qty(left), value_left)))
}
