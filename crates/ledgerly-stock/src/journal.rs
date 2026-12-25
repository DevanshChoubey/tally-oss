//! Stock journals in valuation (round s25).
//!
//! The product's stock journal page (<https://help.tallysolutions.com/stock-journal/>, read
//! 2026-11-29) and its manufacturing FAQ
//! (<https://help.tallysolutions.com/inventory-and-manufacturing-faq/>, read 2026-11-29):
//! goods leave on the Source (Consumption) side and arrive on the Destination (Production) side;
//! a transfer between godowns is "the same item, quantity, and rate" on both sides, and it keeps
//! the quantity while changing the location.
//!
//! [`valuation_moves`] gives the movements the valuation methods take. Stock is valued per item
//! across godowns (spec 6.4), so:
//!
//! - **A transfer** (one item on both sides of one stock journal, with equal quantities and equal
//!   amounts) changes no item's stock and is left out. Kept in, it would add a receipt to the
//!   average cost pool and a new FIFO layer, and change the closing value.
//! - **Consumption** (an item on the Source side only) is an issue, consumed at the item's
//!   method like any other issue.
//! - **Production** (an item on the Destination side only) is a receipt at its amount (the stock
//!   items FAQ, <https://help.tallysolutions.com/stock-items-faq/>, read 2026-11-29: stock "with
//!   Quantity and Rate on the Destination (Production) side"). Under last purchase cost no page
//!   says whether it sets the item's last purchase cost, so such an item is refused.
//! - **An item on both sides with different quantities** is refused: the stock journal page
//!   records the difference as a stock discrepancy and gives it no value. **Equal quantities at
//!   different amounts** are refused too: no page says how that changes the item's value.
//!
//! - **A Destination line with no amount** is refused: the product adds stock at no value only
//!   with "Allow zero-valued transactions" switched on in the voucher type (stock items FAQ), and
//!   this app has no such switch.
//!
//! [`check_entry`] refuses the same shapes when a stock journal is posted or altered, so the
//! books never hold a stock journal that leaves the balance sheet without a figure;
//! [`valuation_moves`] keeps the refusal for books that hold one anyway. A movement whose voucher
//! the books do not hold leaves its item without a value, never valued as if it were not a
//! stock journal.
//!
//! # Goods a physical count found (round s111)
//!
//! A count above the book brings the excess in ("the difference in stock is automatically added as
//! inwards or outwards as the case may be", the Physical Stock Register page,
//! <https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Inventory_Reports/Physical_Stock_Register.htm>)
//! and gives it no rate: the stock valuation FAQ
//! (<https://help.tallysolutions.com/stock-valuation-faq/>, both read 2026-12-25) says "If only
//! Quantity has to be updated in the books, record Physical Stock voucher", and a stock journal "If
//! Quantity and Rate has to be updated".
//!
//! - **Last purchase cost** and **standard cost** value the closing quantity at a rate the count
//!   does not set, so the goods found need no value: they are marked here as no purchase, as goods
//!   a customer returned are, and only add to the quantity.
//! - Under **average cost** and **FIFO** the value of the goods found changes the closing value
//!   and no page gives it, so the item is refused here, as the store refuses such a count
//!   (`ledgerly_store::stock_load`). Books whose items are valued by another method for a column of
//!   the Stock Valuation Methods reach this.
//!
//! Positions by godown keep every movement; only valuation leaves transfers out.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, Paise, Qty, StockItemId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Books, JournalSide, Masters, StockItem, StockMove, ValuationMethod, Voucher,
};

use crate::StockError;

/// The movements valuation takes, and the items no figure can be given for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValuationMoves {
    /// `books.stock_moves` without the stock journal transfers, in the same order, with goods a
    /// physical count found marked as no purchase (`customer_return`).
    pub moves: Vec<StockMove>,
    /// Items a stock journal dated on or before the valuation date leaves without a value, with
    /// the reason.
    pub refused: BTreeMap<StockItemId, String>,
    /// The stock journal transfers left out of `moves`, by voucher and item.
    pub transfers: BTreeSet<(VoucherId, StockItemId)>,
}

/// One item's movements on one stock journal.
#[derive(Default)]
struct Sides {
    in_qty: Decimal,
    in_value: Paise,
    out_qty: Decimal,
    out_value: Paise,
    overflow: bool,
}

impl Sides {
    fn add(&mut self, m: &StockMove) {
        self.add_parts(m.qty_in, m.qty_out, m.value);
    }

    fn add_parts(&mut self, qty_in: Qty, qty_out: Qty, value: Paise) {
        let in_qty = self.in_qty.checked_add(qty_in.0);
        let out_qty = self.out_qty.checked_add(qty_out.0);
        let (in_value, out_value) = if qty_in.0.is_zero() {
            (Some(self.in_value), self.out_value.checked_add(value).ok())
        } else {
            (self.in_value.checked_add(value).ok(), Some(self.out_value))
        };
        if let (Some(a), Some(b), Some(c), Some(d)) = (in_qty, out_qty, in_value, out_value) {
            self.in_qty = a;
            self.out_qty = b;
            self.in_value = c;
            self.out_value = d;
        } else {
            self.overflow = true;
        }
    }
}

/// What one item's lines on one stock journal mean for its value.
enum Shape {
    /// Equal quantities and amounts on both sides: no change to the item's stock.
    Transfer,
    /// Consumption or production: the movements are valued like any issue or receipt.
    Plain,
    /// No figure can be given; the text says why.
    Refused(&'static str),
}

/// The shape of one item's lines on one stock journal (module docs).
fn shape(s: &Sides, item: &StockItem) -> Shape {
    let received = !s.in_qty.is_zero();
    let issued = !s.out_qty.is_zero();
    if s.overflow {
        Shape::Refused("its quantities or amounts overflow")
    } else if received && issued {
        if s.in_qty != s.out_qty {
            Shape::Refused(
                "the Source and Destination quantities of the item differ; the product records the difference as a stock discrepancy, whose value its pages do not give",
            )
        } else if s.in_value == s.out_value {
            Shape::Transfer
        } else {
            Shape::Refused(
                "the item has a different amount on each side, and no page says how that changes its value",
            )
        }
    } else if received && item.valuation == ValuationMethod::LastPurchaseCost {
        Shape::Refused(
            "it produces an item valued at last purchase cost, and no page says whether a production line sets that cost",
        )
    } else if received && s.in_value.is_zero() {
        Shape::Refused(
            "it adds the item at no value; the product allows that only when zero-valued transactions are switched on, which this app does not have",
        )
    } else {
        Shape::Plain
    }
}

/// Refuses a stock journal about to be posted whose stock the valuation could not value, before
/// it reaches the books (round s25). Any other voucher passes.
///
/// # Errors
/// [`StockError::Invalid`] naming the item and why; [`StockError::Unit`] for a unit that does not
/// convert to the item's base unit.
pub fn check_entry(v: &Voucher, masters: &Masters) -> Result<(), StockError> {
    let journal = masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::StockJournal);
    if !journal {
        return Ok(());
    }
    let mut sides: BTreeMap<StockItemId, Sides> = BTreeMap::new();
    for line in &v.inventory_lines {
        let item = item_of(masters, line.item)?;
        let qty = crate::units::to_base_units(line.qty, line.unit, item, masters)?;
        let (qty_in, qty_out) = match line.refs.side {
            Some(JournalSide::Destination) => (qty, Qty::ZERO),
            Some(JournalSide::Source) | None => (Qty::ZERO, qty),
        };
        sides
            .entry(item.id)
            .or_default()
            .add_parts(qty_in, qty_out, line.amount);
    }
    for (id, s) in &sides {
        let item = item_of(masters, *id)?;
        if let Shape::Refused(reason) = shape(s, item) {
            return Err(StockError::Invalid {
                field: format!("stock journal line of {}", item.name),
                reason: reason.to_owned(),
            });
        }
    }
    Ok(())
}

fn item_of(masters: &Masters, id: StockItemId) -> Result<&StockItem, StockError> {
    masters
        .stock_items
        .get(&id)
        .ok_or_else(|| StockError::Invalid {
            field: "inventory_lines".to_owned(),
            reason: format!("stock item {} does not exist", id.0),
        })
}

/// Whether voucher `id` of the books is a physical stock count.
#[must_use]
pub fn is_count(books: &Books, id: VoucherId) -> bool {
    books
        .vouchers
        .get(&id)
        .and_then(|v| books.masters.voucher_types.get(&v.type_id))
        .is_some_and(|t| t.base == BaseVoucherKind::PhysicalStock)
}

/// Whether goods a physical count finds change the closing value by a figure no page gives (module
/// docs).
fn excess_needs_value(method: ValuationMethod) -> bool {
    match method {
        ValuationMethod::AverageCost | ValuationMethod::Fifo => true,
        ValuationMethod::LastPurchaseCost | ValuationMethod::StandardCost => false,
    }
}

/// The items physical counts found more of, by count, with the ones no value can be given for added
/// to `refused` when dated on or before `through` (module docs).
fn goods_found(
    books: &Books,
    through: Date,
    refused: &mut BTreeMap<StockItemId, String>,
) -> BTreeSet<(VoucherId, StockItemId)> {
    let mut found: BTreeSet<(VoucherId, StockItemId)> = BTreeSet::new();
    for m in &books.stock_moves {
        if m.qty_in.0.is_zero() || !is_count(books, m.voucher) {
            continue;
        }
        found.insert((m.voucher, m.item));
        let refuse = books
            .masters
            .stock_items
            .get(&m.item)
            .is_none_or(|i| excess_needs_value(i.valuation));
        if refuse && m.date <= through {
            refused.entry(m.item).or_insert_with(|| {
                format!(
                    "the physical stock voucher of {} found more than the book quantity, and no page gives the value of the goods found under average cost or FIFO",
                    m.date
                )
            });
        }
    }
    found
}

/// The movements to value stock with at the end of `through`, and the items refused (module docs).
#[must_use]
pub fn valuation_moves(books: &Books, through: Date) -> ValuationMoves {
    let mut refused = BTreeMap::new();
    let mut sides: BTreeMap<(VoucherId, StockItemId), Sides> = BTreeMap::new();
    for m in &books.stock_moves {
        let Some(voucher) = books.vouchers.get(&m.voucher) else {
            // A movement must name a voucher of the books; without it the kind is not known.
            if m.date <= through {
                refused.entry(m.item).or_insert_with(|| {
                    format!(
                        "a stock movement names voucher {}, which the books do not hold",
                        m.voucher.0
                    )
                });
            }
            continue;
        };
        let journal = books
            .masters
            .voucher_types
            .get(&voucher.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::StockJournal);
        if journal {
            sides.entry((m.voucher, m.item)).or_default().add(m);
        }
    }
    let found = goods_found(books, through, &mut refused);
    let mut transfers = BTreeSet::new();
    for ((voucher, item), s) in &sides {
        let Some(v) = books.vouchers.get(voucher) else {
            continue;
        };
        let number = v
            .number
            .as_deref()
            .map_or_else(|| format!("{}", voucher.0), str::to_owned);
        let reason = match books.masters.stock_items.get(item) {
            None => Some(format!(
                "stock journal {number} names an item the masters do not hold"
            )),
            Some(stock_item) => match shape(s, stock_item) {
                Shape::Transfer => {
                    transfers.insert((*voucher, *item));
                    None
                }
                Shape::Plain => None,
                Shape::Refused(reason) => Some(format!("stock journal {number}: {reason}")),
            },
        };
        if let Some(reason) = reason
            && v.date <= through
        {
            refused.entry(*item).or_insert(reason);
        }
    }
    let moves = books
        .stock_moves
        .iter()
        .filter(|m| !transfers.contains(&(m.voucher, m.item)))
        .copied()
        .map(|mut m| {
            // Goods a count found are no purchase, so they never set a rate.
            m.customer_return |= !m.qty_in.0.is_zero() && found.contains(&(m.voucher, m.item));
            m
        })
        .collect();
    ValuationMoves {
        moves,
        refused,
        transfers,
    }
}
