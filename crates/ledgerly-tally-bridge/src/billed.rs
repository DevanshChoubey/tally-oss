//! Item lines billed for another quantity than the one that moved (round s111).
//!
//! `ACTUALQTY` "would affect all inventory reports", `BILLEDQTY` is "the quantity billed" and `RATE`
//! the "rate for billed quantity" (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25;
//! the other sources are in [`ledgerly_model::billed`]). So the line and its godowns take the actual
//! quantity, and the billed one is kept beside it when it differs.
//!
//! - A line billed for nothing needs no rate: any rate of nothing is nothing.
//! - The part billed from each godown is not kept: a godown holds its goods and their amount. The
//!   parts must add up to the line's, and a line in several places says that they are not kept.
//! - What the books cannot hold ([`ledgerly_model::billed::refusal`]: a tracking number, a stock
//!   journal) is refused, and so is a line against an order, whose number is not read: the voucher is
//!   left out and named ([`crate::left_out`]).

use ledgerly_core::{Decimal, Qty, Rate, UnitId};
use ledgerly_model::{BaseVoucherKind, InventoryLine, Masters, StockItem};
use ledgerly_tally_xml::vouchers::{RawNode, TInventoryEntry, TQty, TRate};

use crate::mapping::MapError;
use crate::quantity::{ItemQty, read_qty};
use crate::stock::{is_blank, unsupported};

/// The quantities of a line or of one of its places, as written.
pub(crate) struct Written<'a> {
    /// What moved: the actual quantity, or the billed one when it is the only one written.
    pub(crate) actual: &'a TQty,
    /// The billed quantity, when both are written.
    pub(crate) billed: Option<&'a TQty>,
}

impl<'a> Written<'a> {
    /// The quantities of `entry`.
    pub(crate) fn of(
        label: &str,
        what: &str,
        entry: &'a TInventoryEntry,
    ) -> Result<Self, MapError> {
        match (&entry.actual_qty, &entry.billed_qty) {
            (Some(actual), billed) => Ok(Self {
                actual,
                billed: billed.as_ref(),
            }),
            (None, Some(actual)) => Ok(Self {
                actual,
                billed: None,
            }),
            (None, None) => Err(no_quantity(label, what)),
        }
    }
}

/// `what` has no quantity at all.
pub(crate) fn no_quantity(label: &str, what: &str) -> MapError {
    unsupported(
        format!("{label}: {what} has no quantity"),
        "the quantity is not guessed",
    )
}

/// The rate of a line billed for nothing, for one that writes none; `None` when something is billed.
pub(crate) fn of_nothing(billed: Option<&ItemQty>) -> Option<TRate> {
    billed.filter(|b| b.base.is_zero()).map(|_| TRate {
        rate: Rate(Decimal::ZERO),
        unit: String::new(),
    })
}

/// The quantity in `unit` of a line billed for `billed`, which is not its actual quantity, checked
/// against its places and its order; says what of it is not kept.
///
/// # Errors
/// [`MapError::Unsupported`] for an Order No., for places that do not add up, and for a quantity that
/// is not exact in `unit`.
pub(crate) fn check(
    label: &str,
    what: &str,
    entry: &TInventoryEntry,
    billed: &ItemQty,
    unit: UnitId,
    (item, m): (&StockItem, &Masters),
    dropped: &mut Vec<String>,
) -> Result<Qty, MapError> {
    let ordered = |n: &&RawNode| n.name.starts_with("ORDERN") && !is_blank(n);
    let mut nodes = entry
        .extra
        .iter()
        .chain(entry.batches.iter().flat_map(|b| &b.extra));
    if let Some(order) = nodes.find(ordered) {
        return Err(unsupported(
            format!(
                "{label}: {what} is against order {} and billed for another quantity than its \
                 actual one",
                order.text.trim()
            ),
            "no page read says which of the two the order counts",
        ));
    }
    let parts: Option<Vec<&TQty>> = entry
        .batches
        .iter()
        .map(|b| b.billed_qty.as_ref())
        .collect();
    if let Some(parts) = parts.filter(|p| !p.is_empty()) {
        let mut total = Decimal::ZERO;
        for part in parts {
            let part = read_qty(part, item, m).map_err(|why| {
                unsupported(
                    format!("{label}: a billed quantity of {what} cannot be read: {why}"),
                    "a quantity is converted only when the result is exact",
                )
            })?;
            total = total.checked_add(part.base).unwrap_or(Decimal::MAX);
        }
        if total != billed.base {
            return Err(unsupported(
                format!("{label}: the billed quantities of {what} do not add up to the line's"),
                "allocations must total the line's billed quantity",
            ));
        }
    }
    if entry.batches.len() > 1 {
        dropped.push(format!(
            "the part billed from each godown or batch of {what} is not kept: the line keeps the \
             billed quantity in all, and each place its goods and amount"
        ));
    }
    billed.in_unit(unit, item).map(Qty).ok_or_else(|| {
        unsupported(
            format!("{label}: the billed quantity of {what} is not exact in the unit of its rate"),
            "a quantity or rate is converted only when the result is exact",
        )
    })
}

/// Refuses `lines` of a voucher of `kind` when the books cannot hold the billed quantity of one.
///
/// # Errors
/// [`MapError::Unsupported`] naming the item and both quantities.
pub(crate) fn refuse(
    label: &str,
    kind: BaseVoucherKind,
    m: &Masters,
    lines: &[InventoryLine],
) -> Result<(), MapError> {
    for line in lines {
        if let Some(reason) = ledgerly_model::billed::refusal(line, kind) {
            return Err(unsupported(
                format!(
                    "{label}: stock item '{}' has billed quantity {} and actual quantity {}",
                    m.item_name(line.item),
                    line.billed_qty().0.normalize(),
                    line.qty.0.normalize()
                ),
                reason,
            ));
        }
    }
    Ok(())
}
