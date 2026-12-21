//! Receipt note tracking numbers in valuation (round s25).
//!
//! The product's average cost page (te9rel60 "Average Cost",
//! <https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>,
//! read 2026-11-29) works one example: a receipt note with tracking number 1 brings 100 in at
//! 120.00 and adds its cost to the inward cost; a purchase against it at 125.00 adds "the
//! difference between the Receipt Note value and Purchase value" (250.00) to the inward cost; a
//! rejection out against it, 5 at 120.00, "automatically gets reduced from the Inward Cost"
//! (inward quantity 95); a later purchase against it at 135.00 adds 705.00. Average cost is total
//! inward value over total inward quantity.
//!
//! So [`tracking_valuation`] gives, for an **average cost** item:
//!
//! - a [`PoolAdjustment`] of `bill amount - bill quantity x note amount / note quantity` for each
//!   purchase line against a receipt note's tracking number, dated the bill's date;
//! - for each rejection out line against a receipt note's tracking number, the rejection's own
//!   movements are left out of valuation and their quantity and value come off the pool instead.
//!
//! Refused, item by item (no page gives a figure, so no figure):
//!
//! - a bill difference on an item valued any other way (FIFO, last purchase cost, standard
//!   cost): the FIFO page (<https://help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Inventory_Reports/costing_method_fifo.htm>)
//!   says nothing of it;
//! - any rejection out of an item not at average cost, and a rejection out with no tracking
//!   number at average cost: the page's rejection is against the note's tracking number;
//! - receipt note lines of one tracking number and item at more than one rate, a bill dated
//!   before the receipt note it differs from, and a difference finer than a paisa.
//!
//! Regular and post-dated vouchers count, as in the stock movements.
//!
//! The sales side needs nothing: average cost and FIFO ignore an issue's own value, so a sales
//! invoice at another rate than its delivery note changes no stock value.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, LedgerId, Paise, Qty, StockItemId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, InventoryLine, StockItem, ValuationMethod, Voucher};

use crate::StockError;
use crate::avg::PoolAdjustment;
use crate::tracking::is_live;

/// What receipt note tracking numbers change in valuation (module docs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackingValuation {
    /// Movements left out of valuation, by voucher and item: rejections out of average cost
    /// items, which come off the pool as adjustments instead.
    pub off_moves: BTreeSet<(VoucherId, StockItemId)>,
    /// Pool adjustments of average cost items.
    pub adjustments: BTreeMap<StockItemId, Vec<PoolAdjustment>>,
    /// Items that cannot be valued on or before the date, with the reason.
    pub refused: BTreeMap<StockItemId, String>,
}

impl TrackingValuation {
    /// The item has a pool adjustment or a movement left out dated inside `from..=to`.
    #[must_use]
    pub fn adjusts(&self, item: StockItemId, from: Date, to: Date) -> bool {
        self.adjustments
            .get(&item)
            .is_some_and(|a| a.iter().any(|a| a.date >= from && a.date <= to))
    }
}

fn invalid(reason: String) -> StockError {
    StockError::Invalid {
        field: "inventory_lines".to_owned(),
        reason,
    }
}

fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
}

/// The voucher's base kind, or `None` when its type is not in the masters: such a voucher is
/// reported by the movement and report code that reads it, not here.
fn kind(books: &Books, v: &Voucher) -> Option<BaseVoucherKind> {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
}

/// What a bill finds its receipt note by. The party is part of it: another supplier's note of
/// another year may have the same number (`crate::tracking`).
type NoteKey<'a> = (Option<LedgerId>, &'a str, StockItemId);

/// One receipt note line: its date and its line.
struct NoteLine<'a> {
    date: Date,
    line: &'a InventoryLine,
}

/// `bill amount - bill qty x note amount / note qty`, or `None` when it is not whole paise.
///
/// # Errors
/// [`StockError::Invalid`] on overflow or a note line with no quantity.
pub(crate) fn bill_difference(
    bill: &InventoryLine,
    note: &InventoryLine,
) -> Result<Option<Paise>, StockError> {
    let overflow = || invalid("bill difference overflow".to_owned());
    if note.qty.0.is_zero() {
        return Err(invalid("a receipt note line has no quantity".to_owned()));
    }
    let at_note = Decimal::from(note.amount.get())
        .checked_mul(bill.qty.0)
        .and_then(|n| n.checked_div(note.qty.0))
        .ok_or_else(overflow)?;
    let diff = Decimal::from(bill.amount.get())
        .checked_sub(at_note)
        .ok_or_else(overflow)?;
    if diff != diff.trunc() {
        return Ok(None);
    }
    let paise = i64::try_from(diff).map_err(|_| overflow())?;
    Ok(Some(Paise::new(paise)))
}

/// What the receipt note tracking numbers of `books` change in valuation (module docs).
/// Refusals are listed for vouchers dated on or before `through`.
///
/// # Errors
/// [`StockError::Invalid`] for a line of a stock item that does not exist, or overflow.
#[allow(
    clippy::too_many_lines,
    reason = "one pass per voucher kind and one per bill, each a list of documented refusals"
)]
pub fn tracking_valuation(books: &Books, through: Date) -> Result<TrackingValuation, StockError> {
    let mut out = TrackingValuation::default();
    let mut notes: BTreeMap<NoteKey<'_>, Vec<NoteLine<'_>>> = BTreeMap::new();
    let mut bills: Vec<(&Voucher, &InventoryLine, &str)> = Vec::new();
    let refuse = |out: &mut TrackingValuation, item: StockItemId, date: Date, why: String| {
        if date <= through {
            out.refused.entry(item).or_insert(why);
        }
    };
    for v in books.vouchers.values() {
        if !is_live(v) {
            continue;
        }
        let Some(k) = kind(books, v) else {
            continue;
        };
        for line in &v.inventory_lines {
            let tracking = line.refs.tracking.as_deref();
            match k {
                BaseVoucherKind::ReceiptNote => {
                    if let Some(number) = tracking {
                        notes
                            .entry((v.party, number, line.item))
                            .or_default()
                            .push(NoteLine { date: v.date, line });
                    }
                }
                BaseVoucherKind::Purchase => {
                    if let Some(number) = tracking {
                        bills.push((v, line, number));
                    }
                }
                BaseVoucherKind::RejectionOut => {
                    let item = item_of(books, line)?;
                    let average = item.valuation == ValuationMethod::AverageCost;
                    if average && tracking.is_some() {
                        out.off_moves.insert((v.id, line.item));
                    } else if average {
                        refuse(
                            &mut out,
                            line.item,
                            v.date,
                            format!(
                                "rejection out {} has no tracking number; the average cost page takes a rejection out against a receipt note's tracking number off the inward cost, and none without one",
                                label(v)
                            ),
                        );
                    } else {
                        refuse(
                            &mut out,
                            line.item,
                            v.date,
                            format!(
                                "rejection out {}: no page gives a rejection out's effect on {} valuation",
                                label(v),
                                method_name(item.valuation)
                            ),
                        );
                    }
                }
                // The sales side and the other kinds change no inward cost (module docs).
                BaseVoucherKind::Contra
                | BaseVoucherKind::Payment
                | BaseVoucherKind::Receipt
                | BaseVoucherKind::Journal
                | BaseVoucherKind::Sales
                | BaseVoucherKind::CreditNote
                | BaseVoucherKind::DebitNote
                | BaseVoucherKind::Memorandum
                | BaseVoucherKind::ReversingJournal
                | BaseVoucherKind::StockJournal
                | BaseVoucherKind::PhysicalStock
                | BaseVoucherKind::DeliveryNote
                | BaseVoucherKind::RejectionIn
                | BaseVoucherKind::SalesOrder
                | BaseVoucherKind::PurchaseOrder => {}
            }
        }
    }
    for (bill, line, number) in bills {
        let Some(on_notes) = notes.get(&(bill.party, number, line.item)) else {
            // Billed before the goods: the bill moves no stock and the note, when it comes,
            // brings the stock in (`tracking::check_voucher` refuses one at another rate).
            continue;
        };
        let Some(first) = on_notes.first() else {
            continue;
        };
        if let Some(other) = on_notes
            .iter()
            .find(|n| !same_rate(n.line, first.line).unwrap_or(false))
        {
            refuse(
                &mut out,
                line.item,
                other.date.min(bill.date),
                format!(
                    "tracking number {number}: the receipt notes have this item at more than one rate, so a bill against them has no difference to take"
                ),
            );
            continue;
        }
        let Some(diff) = bill_difference(line, first.line)? else {
            refuse(
                &mut out,
                line.item,
                bill.date,
                format!(
                    "tracking number {number}: bill {} differs from the receipt note by less than a paisa",
                    label(bill)
                ),
            );
            continue;
        };
        if diff.is_zero() {
            continue;
        }
        let item = item_of(books, line)?;
        let earliest = on_notes.iter().map(|n| n.date).min().unwrap_or(first.date);
        if item.valuation != ValuationMethod::AverageCost {
            refuse(
                &mut out,
                line.item,
                bill.date,
                format!(
                    "tracking number {number}: bill {} is at another rate than the receipt note, and no page says what that does to {} valuation",
                    label(bill),
                    method_name(item.valuation)
                ),
            );
        } else if bill.date < earliest {
            refuse(
                &mut out,
                line.item,
                earliest,
                format!(
                    "tracking number {number}: bill {} is dated before the receipt note and at another rate",
                    label(bill)
                ),
            );
        } else {
            out.adjustments
                .entry(line.item)
                .or_default()
                .push(PoolAdjustment {
                    date: bill.date,
                    qty_off: Qty(Decimal::ZERO),
                    value: diff,
                });
        }
    }
    for m in &books.stock_moves {
        if !out.off_moves.contains(&(m.voucher, m.item)) {
            continue;
        }
        out.adjustments
            .entry(m.item)
            .or_default()
            .push(PoolAdjustment {
                date: m.date,
                qty_off: m.qty_out,
                value: m.value.checked_neg()?,
            });
    }
    Ok(out)
}

fn item_of<'a>(books: &'a Books, line: &InventoryLine) -> Result<&'a StockItem, StockError> {
    books
        .masters
        .stock_items
        .get(&line.item)
        .ok_or_else(|| invalid(format!("stock item no. {} does not exist", line.item.0)))
}

fn method_name(m: ValuationMethod) -> &'static str {
    match m {
        ValuationMethod::AverageCost => "average cost",
        ValuationMethod::Fifo => "FIFO",
        ValuationMethod::LastPurchaseCost => "last purchase cost",
        ValuationMethod::StandardCost => "standard cost",
    }
}

/// `a.amount / a.qty == b.amount / b.qty`, compared crosswise.
fn same_rate(a: &InventoryLine, b: &InventoryLine) -> Option<bool> {
    let left = Decimal::from(a.amount.get()).checked_mul(b.qty.0)?;
    let right = Decimal::from(b.amount.get()).checked_mul(a.qty.0)?;
    Some(left == right)
}
