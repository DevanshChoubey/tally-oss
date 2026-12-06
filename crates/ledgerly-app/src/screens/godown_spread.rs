//! A stock line spread over several godowns on the stock journal, note and physical stock
//! screens (round s34, mock state `stock-journal.alter-godowns`).
//!
//! The product splits one stock line over several godowns, each with its quantity (Stock Item
//! Allocations, <https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>,
//! and the godowns FAQ,
//! <https://help.tallysolutions.com/tally-prime/godowns-locations/godowns-locations-faq-tally/>,
//! read 2026-11-29), and alters a saved voucher like any other ("Open such master or voucher in
//! alteration mode", <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read
//! 2026-12-06).
//!
//! A row of these screens holds the line's first allocation in its own godown, batch and
//! quantity boxes. Each further allocation is a [`SpreadAlloc`] under the row: its godown and
//! quantity are typed, its batch is kept as saved, and it takes the line's rate. The line's
//! quantity is the sum of the allocations and its amount the sum of their amounts, each the
//! allocation's quantity at the line's rate in whole paise (exact decimal arithmetic on what was
//! typed; a product needing more than two decimals is refused, as on a row).

use ledgerly_core::{BatchId, Decimal, GodownId, Paise, Qty, RoundingRule, round_rupees_to_paise};
use ledgerly_model::{GodownAllocation, Masters, StockItem};

/// A further godown allocation of a stock row, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpreadAlloc {
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown box.
    pub godown_text: String,
    /// The batch, kept as saved.
    pub batch: Option<BatchId>,
    /// The quantity, in the item's unit.
    pub qty_text: String,
    /// The allocation's own rate (round s34), empty for the line's rate: each Stock Item
    /// Allocations row has its own rate and amount.
    pub rate_text: String,
}

/// The further allocations of a stored line (all but the first), as rows to type in. One whose
/// amount is not its quantity at `line_rate` opens with its own rate, the amount over the quantity,
/// when that rate gives the amount back exactly; otherwise its Rate box is left empty and the
/// rebuilt line differs from the stored one, which the alteration refuses. A screen with no rate
/// (a physical stock count) passes `None` and gets no own rate.
#[must_use]
pub fn spread_of(
    masters: &Masters,
    godowns: &[GodownAllocation],
    line_rate: Option<Decimal>,
) -> Vec<SpreadAlloc> {
    godowns
        .iter()
        .skip(1)
        .map(|a| SpreadAlloc {
            rate_text: line_rate.map_or_else(String::new, |r| own_rate(a, r)),
            godown: Some(a.godown),
            godown_text: masters
                .godowns
                .get(&a.godown)
                .map_or_else(String::new, |g| g.name.clone()),
            batch: a.batch,
            qty_text: a.qty.0.normalize().to_string(),
        })
        .collect()
}

/// The rate allocation `a` was saved at, as typed, when it is not `line_rate`.
fn own_rate(a: &GodownAllocation, line_rate: Decimal) -> String {
    if amount_at(a.qty.0, line_rate) == Ok(a.amount) || a.qty.0.is_zero() {
        return String::new();
    }
    a.amount
        .to_rupees()
        .checked_div(a.qty.0)
        .map(|r| r.normalize())
        .filter(|r| a.qty.0.checked_mul(*r) == Some(a.amount.to_rupees()))
        .filter(|r| crate::screens::stock_journal::number("rate", &r.to_string()) == Ok(*r))
        .map_or_else(String::new, |r| r.to_string())
}

/// The godown typed in a box: the picked one while its name is the text, otherwise the godown
/// named as typed (case aside).
///
/// # Errors
/// "choose a godown" or "no godown named ...".
pub(crate) fn typed_godown(
    masters: &Masters,
    picked: Option<GodownId>,
    text: &str,
) -> Result<GodownId, String> {
    let typed = text.trim();
    if let Some(g) = picked
        .and_then(|g| masters.godowns.get(&g))
        .filter(|g| g.name.eq_ignore_ascii_case(typed))
    {
        return Ok(g.id);
    }
    if typed.is_empty() {
        return Err("choose a godown".to_owned());
    }
    masters
        .godowns
        .values()
        .find(|g| g.name.eq_ignore_ascii_case(typed))
        .map(|g| g.id)
        .ok_or_else(|| format!("no godown named \"{typed}\""))
}

/// The quantity of a further allocation of a line of `item`.
///
/// # Errors
/// What is missing or does not read.
fn spread_qty(
    masters: &Masters,
    item: &StockItem,
    text: &str,
    allow_zero: bool,
) -> Result<Decimal, String> {
    let unit = masters
        .units
        .get(&item.unit)
        .ok_or_else(|| format!("unit of '{}' is not in the masters", item.name))?;
    let qty = crate::screens::stock_journal::number("quantity", text)?;
    if qty.is_zero() && !allow_zero {
        return Err("quantity must be more than zero".to_owned());
    }
    if qty.normalize().scale() > u32::from(unit.decimals) {
        return Err(format!(
            "unit '{}' allows {} decimal places",
            unit.symbol, unit.decimals
        ));
    }
    Ok(qty)
}

/// The quantity at `rate`, to the paisa; refused when it needs more than two decimals.
///
/// # Errors
/// The product is too large or not whole paise.
pub(crate) fn amount_at(qty: Decimal, rate: Decimal) -> Result<Paise, String> {
    let exact = qty
        .checked_mul(rate)
        .ok_or_else(|| "the amount is too large".to_owned())?;
    if exact.normalize().scale() > 2 {
        return Err("quantity times rate is not a whole number of paise".to_owned());
    }
    round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise).map_err(|e| e.to_string())
}

/// The line's allocations: `first` (the row's own) and then each of `more` at `rate`, with the
/// line's quantity and amount (their sums). A physical stock count takes a zero in a godown
/// (`allow_zero`); the other screens move a quantity, which is more than zero.
///
/// # Errors
/// "allocation N: ..." for the first further allocation that does not read.
pub(crate) fn spread_line(
    masters: &Masters,
    item: &StockItem,
    first: GodownAllocation,
    more: &[SpreadAlloc],
    rate: Decimal,
    allow_zero: bool,
) -> Result<(Vec<GodownAllocation>, Qty, Paise), String> {
    let mut qty = first.qty.0;
    let mut amount = first.amount;
    let mut out = Vec::with_capacity(more.len().saturating_add(1));
    out.push(first);
    for (k, a) in more.iter().enumerate() {
        let n = k.saturating_add(2);
        let at = |why: String| format!("allocation {n}: {why}");
        let godown = typed_godown(masters, a.godown, &a.godown_text).map_err(at)?;
        let q = spread_qty(masters, item, &a.qty_text, allow_zero).map_err(at)?;
        let own = if a.rate_text.trim().is_empty() {
            rate
        } else {
            crate::screens::stock_journal::number("rate", &a.rate_text).map_err(at)?
        };
        let amt = amount_at(q, own).map_err(at)?;
        qty = qty
            .checked_add(q)
            .ok_or_else(|| at("the quantity is too large".to_owned()))?;
        amount = amount.checked_add(amt).map_err(|e| at(e.to_string()))?;
        out.push(GodownAllocation {
            godown,
            batch: a.batch,
            qty: Qty(q),
            amount: amt,
        });
    }
    Ok((out, Qty(qty), amount))
}

/// The amount a further allocation reads in its cell: its quantity at `rate_text`, or empty.
#[must_use]
pub fn spread_amount_text(a: &SpreadAlloc, rate_text: &str) -> String {
    let parse = |t: &str| crate::screens::stock_journal::number("n", t).ok();
    let rate = if a.rate_text.trim().is_empty() {
        rate_text
    } else {
        a.rate_text.as_str()
    };
    match (parse(&a.qty_text), parse(rate)) {
        (Some(q), Some(r)) => {
            amount_at(q, r).map_or_else(|_| String::new(), ledgerly_core::format::format_inr)
        }
        _ => String::new(),
    }
}
