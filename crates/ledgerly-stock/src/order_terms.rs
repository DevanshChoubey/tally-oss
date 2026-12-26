//! The rate and the value of pending orders (round s111).
//!
//! Sources, read 2026-12-25. The Sales Order Outstandings page
//! (<https://help.tallysolutions.com/sales-order-outstandings/>, last updated 2026-11-04): "The
//! report displays quantity, rate and value of the pending orders". The pending orders page
//! (<https://help.tallysolutions.com/pending-orders-tally/>): the Value is the "total Amount of the
//! Pending Stock Items". An order line's amount is its quantity at its rate less its discount, so
//! the value of what is pending is the **balance quantity at the order's rate**, less that
//! discount.
//!
//! No page says how a value finer than a paisa is rounded, so [`order_terms`] gives:
//!
//! - the order line's own amount while the whole of it is pending, since that is the amount ordered;
//! - balance x rate less discount when that is exact to the paisa;
//! - `Unsupported` with the reason otherwise: a value finer than a paisa, more moved than ordered,
//!   an order amount that its quantity and rate do not give (it was typed, so the rate does not
//!   price a part of it), or an order number that holds the item on more than one line.

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, LedgerId, Outcome, Paise, Qty, Rate, RoundingRule, StockItemId,
    round_rupees_to_paise,
};
use ledgerly_model::{Books, InventoryLine};

use crate::StockError;
use crate::orders::{Outstanding, order_lines, outstanding};
use crate::tracking::TrackingSide;

/// The rate and value of one row of the order outstandings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderTerms {
    /// The Order No.
    pub order: String,
    /// The order's party.
    pub party: LedgerId,
    /// The stock item.
    pub item: StockItemId,
    /// The order's rate for the item, in rupees per unit; `None` when the order holds the item on
    /// more than one line.
    pub rate: Option<Rate>,
    /// The order line's discount in percent, if any.
    pub discount_percent: Option<Rate>,
    /// The value of the balance quantity (module docs).
    pub value: Outcome<Paise>,
}

fn overflow() -> StockError {
    StockError::Invalid {
        field: "inventory_lines".to_owned(),
        reason: "order value overflow".to_owned(),
    }
}

/// `qty` at the line's rate less its discount, in paise, not rounded.
fn exact_paise(line: &InventoryLine, qty: Qty) -> Result<Decimal, StockError> {
    let kept = Decimal::ONE_HUNDRED
        .checked_sub(line.discount_percent.map_or(Decimal::ZERO, |d| d.0))
        .ok_or_else(overflow)?;
    // Rupees x (percent kept / 100) x 100 paise: the two hundreds cancel, so nothing is divided.
    qty.0
        .checked_mul(line.rate.0)
        .and_then(|v| v.checked_mul(kept))
        .ok_or_else(overflow)
}

fn to_paise(paise: Decimal) -> Result<Paise, StockError> {
    let rupees = paise
        .checked_div(Decimal::ONE_HUNDRED)
        .ok_or_else(overflow)?;
    Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
}

fn value_of(row: &Outstanding, line: &InventoryLine) -> Result<Outcome<Paise>, StockError> {
    let what = || format!("the pending value of Order No. {}", row.order);
    if row.pending.0 < Decimal::ZERO {
        return Ok(Outcome::unsupported(
            what(),
            "more has moved than was ordered, so nothing is pending to value",
        ));
    }
    if row.pending == line.qty {
        return Ok(Outcome::Value(line.amount));
    }
    if to_paise(exact_paise(line, line.billed_qty())?)? != line.amount {
        return Ok(Outcome::unsupported(
            what(),
            "the order's amount is not its quantity at its rate, so the rate does not give the value of a part of it",
        ));
    }
    let exact = exact_paise(line, row.pending)?;
    if !exact.fract().is_zero() {
        return Ok(Outcome::unsupported(
            what(),
            "the pending quantity at the order's rate is finer than a paisa, and no page says how it is rounded",
        ));
    }
    Ok(Outcome::Value(to_paise(exact)?))
}

/// The rate and value of each row of [`outstanding`] for `side` on `as_of`, in the same order.
///
/// # Errors
/// As [`outstanding`]; [`StockError::Money`] or [`StockError::Invalid`] on overflow.
pub fn order_terms(
    books: &Books,
    side: TrackingSide,
    as_of: Date,
) -> Result<Vec<OrderTerms>, StockError> {
    let rows = outstanding(books, side, as_of)?;
    let mut lines: BTreeMap<(&str, LedgerId, StockItemId), Vec<&InventoryLine>> = BTreeMap::new();
    for (party, line, number) in order_lines(books, side, as_of)? {
        lines
            .entry((number, party, line.item))
            .or_default()
            .push(line);
    }
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let held = lines
            .get(&(row.order.as_str(), row.party, row.item))
            .map_or(&[][..], Vec::as_slice);
        let (rate, discount_percent, value) = if let [line] = held {
            (
                Some(line.rate),
                line.discount_percent,
                value_of(&row, line)?,
            )
        } else {
            (
                None,
                None,
                Outcome::unsupported(
                    format!("the pending value of Order No. {}", row.order),
                    "the order number holds the item on more than one line, and which of them is pending is not known",
                ),
            )
        };
        out.push(OrderTerms {
            order: row.order,
            party: row.party,
            item: row.item,
            rate,
            discount_percent,
            value,
        });
    }
    Ok(out)
}
