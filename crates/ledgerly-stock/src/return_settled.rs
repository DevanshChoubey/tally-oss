//! Items whose closing value no reading of a return can change, seen without trying the readings
//! ([`crate::returns`]). Each check takes one pass over the movements, whatever the number of
//! returns, and is sure when it says yes; when it says no the readings are worked out.
//!
//! Each also holds when a return came from several purchases at once, each part at the return's own
//! rate, so a return larger than any one purchase is settled by them too.

use ledgerly_core::{Date, Decimal};
use ledgerly_model::StockMove;

use crate::StockError;
use crate::return_fifo::year_of;
use crate::return_places::{Places, minus, overflow, plus};

/// Everything was bought, and sent back, at one price.
///
/// Whatever comes off a lot at the price every lot has leaves it at that price, so in every reading
/// all goods in stock are worth the closing quantity at that price. No rounding can part two
/// readings: the price of the smallest quantity the item is ever counted in is a whole number of
/// paise, so every part of every layer is one too. `lowest` is the least net quantity ever issued,
/// without the returns: below zero some goods in stock would have no purchase price at all.
pub(crate) fn one_price(
    places: &Places<'_>,
    moves: &[StockMove],
    lowest: Decimal,
) -> Result<bool, StockError> {
    let Some(first) = places.lots.first() else {
        return Ok(false);
    };
    let paise = |value: ledgerly_core::Paise| Decimal::from(value.get());
    let Some(price) = paise(first.value).checked_div(first.qty) else {
        return Ok(false);
    };
    let at_price = |qty: Decimal, value| price.checked_mul(qty) == Some(paise(value));
    let mut bought = Decimal::ZERO;
    for lot in places.lots {
        bought = plus(bought, lot.qty)?;
    }
    let mut sent_back = Decimal::ZERO;
    for off in &places.offs {
        let all = off
            .qty
            .checked_mul(Decimal::from(off.count))
            .ok_or_else(overflow)?;
        sent_back = plus(sent_back, all)?;
    }
    let decimals = moves
        .iter()
        .flat_map(|m| [m.qty_in.0, m.qty_out.0])
        .chain(places.lots.iter().map(|l| l.qty))
        .map(|q| q.normalize().scale())
        .max()
        .unwrap_or(0);
    let whole_paise = price
        .checked_mul(Decimal::new(1, decimals))
        .is_some_and(|p| p.fract().is_zero());
    Ok(whole_paise
        && lowest >= Decimal::ZERO
        && bought > sent_back
        && places.lots.iter().all(|l| at_price(l.qty, l.value))
        && places.offs.iter().all(|o| at_price(o.qty, o.value))
        && places.fit_in_parts()?)
}

/// FIFO: nothing is left of what was in stock when the last return left.
///
/// After the last return every reading has the same quantity in stock as when the return is an
/// issue, so each later receipt lies the same distance ahead of the pointer
/// ([`crate::return_fifo`], "The line") and is cut at the same places. Only the goods that were
/// there before can differ in value: those up to `edge`. A year end with some of them in stock
/// merges them with the rest, so then everything in stock is such goods. When the pointer ends at
/// or past the edge, the goods in stock are all later ones, at one value in every reading.
pub(crate) fn nothing_old_left(
    places: &Places<'_>,
    moves: &[StockMove],
    begin: Option<Date>,
    is_return: impl Fn(&StockMove) -> bool,
) -> Result<bool, StockError> {
    let held = |index: &usize| places.offs.iter().any(|o| places.reaches(o, *index));
    // The lots up to the last one a return can have come from.
    let reachable = (0..places.lots.len())
        .rev()
        .find(held)
        .map_or(0, |i| i.saturating_add(1));
    let mut returns = moves.iter().filter(|m| is_return(m)).count();
    let mut total = Decimal::ZERO;
    let mut lots = 0_usize;
    for lot in places.lots.iter().take_while(|l| l.rank.is_none()) {
        total = plus(total, lot.qty)?;
        lots = lots.saturating_add(1);
    }
    let mut edge = total;
    let mut at = Decimal::ZERO;
    let mut year = match moves.first().map(|m| m.date).into_iter().chain(begin).min() {
        Some(date) => year_of(date)?,
        None => return Ok(false),
    };
    for m in moves {
        if m.qty_in.0.is_zero() && m.qty_out.0.is_zero() {
            continue;
        }
        let of = year_of(m.date)?;
        if of > year {
            year = of;
            if at < edge {
                edge = total;
            }
        }
        // Lots and returns still to come when this movement is made.
        let open = returns > 0 || lots < reachable;
        if !m.qty_out.0.is_zero() {
            at = plus(at, m.qty_out.0)?;
            returns = returns.saturating_sub(usize::from(is_return(m)));
        } else if m.customer_return {
            at = minus(at, m.qty_in.0)?;
        } else {
            total = plus(total, m.qty_in.0)?;
            lots = lots.saturating_add(1);
        }
        if open {
            edge = total;
        }
    }
    Ok(returns == 0 && lots >= reachable && at >= edge && places.fit_in_parts()?)
}

/// Last purchase cost: no return can have come from the receipt that sets the rate, or from a
/// later one, so every reading has that rate.
pub(crate) fn rate_untouched(places: &Places<'_>) -> Result<bool, StockError> {
    let Some(sets) = places
        .lots
        .iter()
        .rposition(|l| l.rank.is_some() && !l.value.is_zero())
    else {
        return Ok(false);
    };
    let reached =
        (sets..places.lots.len()).any(|i| places.offs.iter().any(|o| places.reaches(o, i)));
    Ok(!reached && places.fit_in_parts()?)
}
