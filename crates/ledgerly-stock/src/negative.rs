//! Negative stock detection and policy. **Card T5** implements this module.
//!
//! Frozen interface (plan card T5):
//!
//! ```text
//! pub fn first_negative(item: StockItemId, moves: &[StockMove]) -> Option<Date>;
//! pub fn check_policy(v: &Voucher, books: &Books, policy: NegativeStockPolicy) -> Result<Vec<StockWarning>, StockError>;
//! ```
//!
//! # Detection
//!
//! The running quantity of an item is its opening quantity plus every receipt minus every issue,
//! taken in `(date, voucher)` order, across all godowns and batches (negative stock is checked per
//! item, not per godown). It is negative when it is strictly below zero; exactly zero is fine.
//! The first date at which it is negative after a movement is the date reported.
//!
//! [`first_negative`] has the frozen signature and no item master, so it starts from zero opening
//! stock. Callers that know the item use [`first_negative_with_opening`], which starts from the
//! item's opening stock and stops at a date. [`first_negative`] cannot report an arithmetic
//! overflow; it returns `None` in that case, so valuation code uses the checked variant.
//!
//! # Policy
//!
//! [`check_policy`] answers "would saving this voucher take stock below zero?" for the items the
//! voucher issues:
//!
//! * [`NegativeStockPolicy::Block`]: the first such item (lowest id) is an error,
//!   [`StockError::NegativeStockBlocked`].
//! * [`NegativeStockPolicy::Warn`]: one [`StockWarning`] per such item, lowest id first.
//! * [`NegativeStockPolicy::Allow`]: no warnings; valuations over the period are still marked
//!   provisional by the valuation methods.
//!
//! The voucher's own movements are derived from its inventory lines (base units, direction from
//! the voucher type's base kind, as the movement ledger is built) and replace any movements the
//! books already hold for the same voucher id, so editing a voucher is checked correctly. Only
//! vouchers that issue stock are checked: a voucher that only receives stock cannot lower an
//! item's quantity. A stock journal is checked line by line, Source lines issuing and
//! Destination lines receiving (round s25), so a transfer within an item nets to nothing. A stock effect that cannot be decided (a stock journal line without a side,
//! physical stock, or an accounting voucher kind that carries inventory lines) is refused with
//! [`StockError::Invalid`], never guessed. Optional and cancelled vouchers are not in the books
//! and are not checked; regular and post-dated vouchers are.
//!
//! An item is reported when, with the voucher included, its running quantity is negative after
//! some movement dated on or after the voucher's date. Negative stretches that end before the
//! voucher's date are not this voucher's doing.
//!
//! # What a save checks
//!
//! [`check_policy`] is the plan card's function for one voucher not yet saved, over the whole item.
//! [`shortages`] is what every save asks (`ledgerly_api`'s stock gate): it compares the movements
//! before a change with those after it, so posting, altering, back-dating, cancelling and deleting
//! are one check, a physical count's own movement included. A change is answerable only for what it
//! makes worse: a quantity that was already below zero and is not lowered is not reported, so an
//! old voucher of books with old shortages can still be corrected.
//!
//! It looks at the whole item first and then at each godown and batch. The vendor's stock items
//! page says why a place counts: a sale from a godown and batch "where no stock items exist"
//! shows a "negative balance in the Chennai godown", and it has a report of "batches with negative
//! stock items" (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-21).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{BatchId, Date, Decimal, GodownId, MoneyError, Qty, StockItemId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Books, JournalSide, Masters, NegativeStockPolicy, StockItem, StockMove,
    Voucher, VoucherStatus,
};

use crate::StockError;

/// A voucher would leave an item below zero, and the policy let it through with a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockWarning {
    /// The item that goes below zero.
    pub item: StockItemId,
    /// First date on or after the voucher's date at which the running quantity is negative.
    pub date: Date,
    /// The voucher being checked.
    pub voucher: VoucherId,
}

/// One quantity step of an item's history.
#[derive(Debug, Clone, Copy)]
struct Step {
    date: Date,
    voucher: VoucherId,
    qty_in: Decimal,
    qty_out: Decimal,
}

fn invalid(field: &str, reason: impl Into<String>) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn overflow() -> StockError {
    StockError::Money(MoneyError::Overflow)
}

/// Sum of the item's opening quantities.
///
/// # Errors
/// [`StockError::Invalid`] for a negative opening quantity; [`StockError::Money`] on overflow.
pub(crate) fn opening_qty(item: &StockItem) -> Result<Decimal, StockError> {
    let mut total = Decimal::ZERO;
    for o in &item.opening {
        if o.qty.0 < Decimal::ZERO {
            return Err(invalid("opening", "negative opening quantity"));
        }
        total = total.checked_add(o.qty.0).ok_or_else(overflow)?;
    }
    Ok(total)
}

/// Walks the sorted steps; returns the first date at or after `from` where the running quantity
/// is negative after a step.
fn scan(opening: Decimal, steps: &[Step], from: Option<Date>) -> Result<Option<Date>, StockError> {
    let mut running = opening;
    for s in steps {
        running = running
            .checked_add(s.qty_in)
            .and_then(|r| r.checked_sub(s.qty_out))
            .ok_or_else(overflow)?;
        if running < Decimal::ZERO && from.is_none_or(|f| s.date >= f) {
            return Ok(Some(s.date));
        }
    }
    Ok(None)
}

fn sorted_steps(item: StockItemId, moves: &[StockMove], through: Option<Date>) -> Vec<Step> {
    let mut steps: Vec<Step> = moves
        .iter()
        .filter(|m| m.item == item && through.is_none_or(|t| m.date <= t))
        .map(|m| Step {
            date: m.date,
            voucher: m.voucher,
            qty_in: m.qty_in.0,
            qty_out: m.qty_out.0,
        })
        .collect();
    steps.sort_by_key(|s| (s.date, s.voucher));
    net_by_voucher(steps)
}

/// Joins the steps of one voucher into one (round s25): a stock journal that sends an item out of
/// one godown and into another moves it as a whole, so the item is not below zero part-way
/// through the voucher. `steps` is sorted by `(date, voucher)`. Steps whose sum would overflow stay
/// apart, and the scan then reports the overflow.
fn net_by_voucher(steps: Vec<Step>) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::with_capacity(steps.len());
    for s in steps {
        if let Some(last) = out.last_mut()
            && last.voucher == s.voucher
            && last.date == s.date
            && let (Some(qty_in), Some(qty_out)) = (
                last.qty_in.checked_add(s.qty_in),
                last.qty_out.checked_add(s.qty_out),
            )
        {
            last.qty_in = qty_in;
            last.qty_out = qty_out;
            continue;
        }
        out.push(s);
    }
    out
}

/// First date on which the running quantity of `item` is below zero, counting from zero opening
/// stock and ignoring other items' moves. The moves need not be sorted.
///
/// Returns `None` when the quantity never goes below zero, and also when the quantity
/// arithmetic overflows; use [`first_negative_with_opening`] to see that error.
pub fn first_negative(item: StockItemId, moves: &[StockMove]) -> Option<Date> {
    let steps = sorted_steps(item, moves, None);
    scan(Decimal::ZERO, &steps, None).ok().flatten()
}

/// First date on or before `through` on which the running quantity of `item` is below zero,
/// starting from the item's opening stock. Moves of other items and moves after `through` are
/// ignored; the moves need not be sorted.
///
/// # Errors
/// [`StockError::Invalid`] for a negative opening quantity; [`StockError::Money`] on overflow.
pub fn first_negative_with_opening(
    item: &StockItem,
    moves: &[StockMove],
    through: Date,
) -> Result<Option<Date>, StockError> {
    let steps = sorted_steps(item.id, moves, Some(through));
    scan(opening_qty(item)?, &steps, None)
}

/// The movement after which an item's running quantity first went below zero, and the movement
/// that first brought it back to zero or above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeEpisode {
    /// Date of the movement that took the quantity below zero.
    pub date: Date,
    /// That movement's voucher.
    pub voucher: VoucherId,
    /// The running quantity after it (negative), in the item's base unit.
    pub qty_after: Decimal,
    /// The first later movement after which the quantity is zero or above, when there is one on
    /// or before the `through` date.
    pub recovery: Option<NegativeRecovery>,
}

/// The movement that ended a negative stretch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeRecovery {
    /// Its date.
    pub date: Date,
    /// Its voucher.
    pub voucher: VoucherId,
    /// The running quantity after it (zero or above), in the item's base unit.
    pub qty_after: Decimal,
}

/// The first negative stretch of `item` on or before `through`, starting from its opening stock:
/// the movement that took it below zero and the one that brought it back. Moves of other items
/// and moves after `through` are ignored; the moves need not be sorted.
///
/// # Errors
/// [`StockError::Invalid`] for a negative opening quantity; [`StockError::Money`] on overflow.
pub fn negative_episode(
    item: &StockItem,
    moves: &[StockMove],
    through: Date,
) -> Result<Option<NegativeEpisode>, StockError> {
    let steps = sorted_steps(item.id, moves, Some(through));
    let mut running = opening_qty(item)?;
    let mut episode: Option<NegativeEpisode> = None;
    for s in &steps {
        running = running
            .checked_add(s.qty_in)
            .and_then(|r| r.checked_sub(s.qty_out))
            .ok_or_else(overflow)?;
        match episode.as_mut() {
            None if running < Decimal::ZERO => {
                episode = Some(NegativeEpisode {
                    date: s.date,
                    voucher: s.voucher,
                    qty_after: running,
                    recovery: None,
                });
            }
            Some(e) if e.recovery.is_none() && running >= Decimal::ZERO => {
                e.recovery = Some(NegativeRecovery {
                    date: s.date,
                    voucher: s.voucher,
                    qty_after: running,
                });
            }
            None | Some(_) => {}
        }
    }
    Ok(episode)
}

/// A quantity a change takes below zero, or further below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortage {
    /// The item.
    pub item: StockItemId,
    /// The godown and batch that run short; `None` when the item does over all its places.
    pub place: Option<(GodownId, Option<BatchId>)>,
    /// The first date on which the change leaves too little.
    pub date: Date,
    /// The running quantity there without the change, in the item's base unit.
    pub before: Decimal,
    /// The running quantity there with it (negative).
    pub after: Decimal,
}

/// One movement of an item under change: where, when, and the quantity it adds without the change
/// and with it.
#[derive(Clone, Copy)]
struct ChangeStep {
    item: StockItemId,
    place: (GodownId, Option<BatchId>),
    at: (Date, VoucherId),
    was: Decimal,
    will_be: Decimal,
}

/// The first point at which the quantity with the change is below zero and below what it is
/// without the change: its date and the two quantities. `steps` are in order of `at`; those of one
/// voucher count together.
fn first_worse(
    opening: Decimal,
    steps: &[ChangeStep],
) -> Result<Option<(Date, Decimal, Decimal)>, StockError> {
    let (mut before, mut after) = (opening, opening);
    for voucher in steps.chunk_by(|a, b| a.at == b.at) {
        for s in voucher {
            before = before.checked_add(s.was).ok_or_else(overflow)?;
            after = after.checked_add(s.will_be).ok_or_else(overflow)?;
        }
        if after < Decimal::ZERO
            && after < before
            && let Some(s) = voucher.first()
        {
            return Ok(Some((s.at.0, before, after)));
        }
    }
    Ok(None)
}

/// The movements of `items`, without the change and with it.
fn steps_of<'a, 'b>(
    items: &BTreeSet<StockItemId>,
    before: impl IntoIterator<Item = &'a StockMove>,
    after: impl IntoIterator<Item = &'b StockMove>,
) -> Result<Vec<ChangeStep>, StockError> {
    let step = |m: &StockMove, with: bool| {
        let net = m.qty_in.0.checked_sub(m.qty_out.0).ok_or_else(overflow)?;
        let (was, will_be) = if with {
            (Decimal::ZERO, net)
        } else {
            (net, Decimal::ZERO)
        };
        Ok::<_, StockError>(ChangeStep {
            item: m.item,
            place: (m.godown, m.batch),
            at: (m.date, m.voucher),
            was,
            will_be,
        })
    };
    let mut out = Vec::new();
    for m in before.into_iter().filter(|m| items.contains(&m.item)) {
        out.push(step(m, false)?);
    }
    for m in after.into_iter().filter(|m| items.contains(&m.item)) {
        out.push(step(m, true)?);
    }
    Ok(out)
}

/// Where a change that turns the movements `before` into `after` leaves less than nothing of
/// `items` (see the module note): each item once over all its places, or, when the item as a whole
/// has enough, each godown and batch that has not. By item, then place. `items` that are not in
/// the masters are left out: nothing is held of them.
///
/// # Errors
/// [`StockError::Invalid`] for a negative opening quantity; [`StockError::Money`] on overflow.
pub fn shortages<'a, 'b>(
    items: &BTreeSet<StockItemId>,
    masters: &Masters,
    before: impl IntoIterator<Item = &'a StockMove>,
    after: impl IntoIterator<Item = &'b StockMove>,
) -> Result<Vec<Shortage>, StockError> {
    // Sorted lists, not maps: every save walks the whole history of its items through here.
    let mut whole = steps_of(items, before, after)?;
    whole.sort_by_key(|s| (s.item, s.at));
    let mut out = Vec::new();
    for steps in whole.chunk_by(|a, b| a.item == b.item) {
        let Some(id) = steps.first().map(|s| s.item) else {
            continue;
        };
        let Some(item) = masters.stock_items.get(&id) else {
            continue;
        };
        if let Some((date, before, after)) = first_worse(opening_qty(item)?, steps)? {
            out.push(Shortage {
                item: id,
                place: None,
                date,
                before,
                after,
            });
            continue;
        }
        let mut places = steps.to_vec();
        places.sort_by_key(|s| s.place);
        for steps in places.chunk_by(|a, b| a.place == b.place) {
            let Some(place) = steps.first().map(|s| s.place) else {
                continue;
            };
            let mut opening = Decimal::ZERO;
            for o in &item.opening {
                if (o.godown, o.batch) == place {
                    opening = opening.checked_add(o.qty.0).ok_or_else(overflow)?;
                }
            }
            if let Some((date, before, after)) = first_worse(opening, steps)? {
                out.push(Shortage {
                    item: id,
                    place: Some(place),
                    date,
                    before,
                    after,
                });
            }
        }
    }
    Ok(out)
}

/// How a voucher kind moves stock.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StockEffect {
    Receipt,
    Issue,
    /// Each line's stock journal side gives its direction (round s25).
    BySide,
    NoMovement,
    Undecided,
}

/// Listed in full so that a new voucher kind must be decided here.
fn stock_effect(kind: BaseVoucherKind) -> StockEffect {
    match kind {
        BaseVoucherKind::Purchase
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::CreditNote => StockEffect::Receipt,
        BaseVoucherKind::Sales
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::DebitNote => StockEffect::Issue,
        BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder
        | BaseVoucherKind::Memorandum => StockEffect::NoMovement,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::PhysicalStock => StockEffect::Undecided,
        BaseVoucherKind::StockJournal => StockEffect::BySide,
    }
}

/// The voucher's issues, per item, in base units. On a stock journal (`by_side`) each line's side
/// says whether it issues or receives, and the items it touches are all checked. An invoice line
/// against a tracking number issues nothing: its goods move with the note (round s25).
fn voucher_issues(
    v: &Voucher,
    books: &Books,
    kind: BaseVoucherKind,
    by_side: bool,
) -> Result<BTreeMap<StockItemId, Vec<Step>>, StockError> {
    let mut issues: BTreeMap<StockItemId, Vec<Step>> = BTreeMap::new();
    for line in &v.inventory_lines {
        if !line.moves_stock(kind) {
            continue;
        }
        let item = books.masters.stock_items.get(&line.item).ok_or_else(|| {
            invalid(
                "inventory_lines",
                format!(
                    "{} names stock item no. {}, which does not exist",
                    books.masters.voucher_name(v),
                    line.item.0
                ),
            )
        })?;
        if line.qty.0 < Decimal::ZERO {
            return Err(invalid("inventory_lines", "negative line quantity"));
        }
        // Compound units (1 box = 12 pcs) convert through the unit chain, as in every other
        // quantity conversion; an unrelated unit or an overflow is an error, never a guess.
        let base = crate::units::to_base_units(Qty(line.qty.0), line.unit, item, &books.masters)?.0;
        let (qty_in, qty_out) = match (by_side, line.refs.side) {
            (false, _) | (true, Some(JournalSide::Source)) => (Decimal::ZERO, base),
            (true, Some(JournalSide::Destination)) => (base, Decimal::ZERO),
            (true, None) => {
                return Err(invalid(
                    "inventory_lines",
                    format!(
                        "{} has a stock journal line with neither the Source nor the Destination side",
                        books.masters.voucher_name(v)
                    ),
                ));
            }
        };
        issues.entry(item.id).or_default().push(Step {
            date: v.date,
            voucher: v.id,
            qty_in,
            qty_out,
        });
    }
    Ok(issues)
}

/// First negative date for one item once the voucher's steps replace its own movements.
fn first_negative_with_voucher(
    item: &StockItem,
    v: &Voucher,
    books: &Books,
    new_steps: &[Step],
) -> Result<Option<Date>, StockError> {
    let others: Vec<StockMove> = books
        .stock_moves
        .iter()
        .filter(|m| m.voucher != v.id)
        .copied()
        .collect();
    let mut steps = sorted_steps(item.id, &others, None);
    steps.extend_from_slice(new_steps);
    steps.sort_by_key(|s| (s.date, s.voucher));
    scan(opening_qty(item)?, &net_by_voucher(steps), Some(v.date))
}

/// Applies the company's negative stock policy to a voucher about to be saved.
///
/// See the module docs for what is checked.
///
/// # Errors
/// [`StockError::NegativeStockBlocked`] under [`NegativeStockPolicy::Block`];
/// [`StockError::Invalid`] when the voucher type or an item is unknown or the stock effect of the
/// voucher cannot be decided; [`StockError::Unit`] for an unconvertible unit;
/// [`StockError::Money`] on overflow.
pub fn check_policy(
    v: &Voucher,
    books: &Books,
    policy: NegativeStockPolicy,
) -> Result<Vec<StockWarning>, StockError> {
    match policy {
        NegativeStockPolicy::Allow => return Ok(Vec::new()),
        NegativeStockPolicy::Block | NegativeStockPolicy::Warn => {}
    }
    match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
        VoucherStatus::Optional | VoucherStatus::Cancelled => return Ok(Vec::new()),
    }
    if v.inventory_lines.is_empty() {
        return Ok(Vec::new());
    }
    let kind = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| {
            invalid(
                "type_id",
                format!(
                    "{} does not exist",
                    books.masters.voucher_type_name(v.type_id)
                ),
            )
        })?
        .base;
    let by_side = match stock_effect(kind) {
        StockEffect::Receipt | StockEffect::NoMovement => return Ok(Vec::new()),
        StockEffect::Issue => false,
        StockEffect::BySide => true,
        StockEffect::Undecided => {
            return Err(invalid(
                "inventory_lines",
                format!(
                    "{} carries stock lines, and what they do to the stock on this kind of voucher is not supported",
                    books.masters.voucher_name(v)
                ),
            ));
        }
    };
    let mut warnings = Vec::new();
    for (item_id, steps) in voucher_issues(v, books, kind, by_side)? {
        let item = books.masters.stock_items.get(&item_id).ok_or_else(|| {
            invalid(
                "inventory_lines",
                format!("stock item no. {} does not exist", item_id.0),
            )
        })?;
        let Some(date) = first_negative_with_voucher(item, v, books, &steps)? else {
            continue;
        };
        match policy {
            NegativeStockPolicy::Block => {
                return Err(StockError::NegativeStockBlocked {
                    item: item_id,
                    date,
                });
            }
            NegativeStockPolicy::Warn => warnings.push(StockWarning {
                item: item_id,
                date,
                voucher: v.id,
            }),
            NegativeStockPolicy::Allow => {}
        }
    }
    Ok(warnings)
}
