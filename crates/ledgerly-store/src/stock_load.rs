//! Stock movement projection (**card S5**, spec 6.4), revised in round 3 to documented behaviour.
//!
//! Frozen interface:
//!
//! ```text
//! pub fn stock_moves(store: &SqliteStore, period: Option<Period>) -> Result<Vec<StockMove>, StoreError>;
//! ```
//!
//! Round 3 added [`moves_from_vouchers`] (called by `load_books`) and the `status` field of
//! [`StockMove`]. `stock_moves` returns the carried movements, actual and optional; `load_books`
//! returns the actual ones only.
//!
//! Like postings (card S4), stock movements are derived from the vouchers that the event log
//! replays to, not read from the `stock_moves` projection table (nothing fills it in this wave).
//!
//! Rules. "Documented" means stated by a TallyPrime help page read on 2026-11-21 (URLs in the
//! tests and in the round-3 report). Anything a page does not state is refused, not guessed.
//! - Direction follows the voucher kind, except on a stock journal (round s25), where each line's
//!   side gives it: Source (Consumption) sends goods out of the godown and Destination
//!   (Production) brings them in (<https://help.tallysolutions.com/stock-journal/>, read
//!   2026-11-29). Each allocation's amount is the move's value.
//! - Otherwise direction follows the voucher kind. Purchase, receipt note and rejection-in bring goods in;
//!   sales, delivery note and rejection-out send them out. A credit note with items is a sales
//!   return, which increases stock by the returned quantity (sales-return page). The moves of a
//!   credit note and a rejection-in are marked `customer_return`: the goods come back at cost, so
//!   their value, the selling price, is no cost (`ledgerly_stock::avg`). A credit note line with
//!   no quantity changes the price only and moves no goods. Orders never move stock.
//! - Actual stock is the `Regular` movements only. An `Optional` voucher is carried with status
//!   `Optional` when its direction is known, and never counts as actual stock (the optional-voucher
//!   page says it does not affect the books; it is silent on stock). Memorandum and reversing
//!   journal vouchers are neither carried nor counted: their direction is not decided.
//! - Physical stock (regular): the count becomes the book quantity. The book quantity at the voucher
//!   date is the item's opening stock plus the regular movements dated before it, per item, godown
//!   and batch, with an earlier count's quantity in place of the book's (physical-stock page; the
//!   Physical Stock Voucher page, te9rel62: "all transactions subsequent to the physical stock
//!   voucher will use the balance as mentioned in that voucher"). A count equal to the book
//!   quantity gives no movement. A count below it gives an outward of the shortage (round s25: the
//!   Physical Stock Register page, te9rel65, read 2026-11-29: "the difference in stock is
//!   automatically added as inwards or outwards"), with no value of its own, since the costing
//!   method values every issue. A count above it is an inward of the excess (round s111) with no
//!   value, for an item at last purchase cost or standard cost: those methods take their rate from
//!   elsewhere (`ledgerly_stock::journal`, with the sources). At last purchase cost the item needs
//!   that rate by the count's date, from a purchase or its opening stock. Under average cost and
//!   FIFO the excess is refused, because its value changes the closing value and no page gives it.
//!   A negative count is refused (the closing balance mismatch page, te9rel64: "The quantity in a
//!   physical stock voucher cannot be a negative value"). An optional physical-stock voucher gives
//!   no movement.
//! - A count and other movements of its item, godown and batch on one date (round s111). The
//!   Physical Stock Voucher page (te9rel65 PSV.htm, read 2026-12-25): "all transactions subsequent
//!   to the physical stock voucher will use the balance as mentioned in that voucher", and
//!   "Physical Stock quantity will be displayed as Actual Stock in the Stock Summary from the date
//!   of entry of the Physical Stock"; the register page: the count is "the actual balance of stock
//!   in hand as on the date of voucher entry". So the date closes at the count. A movement
//!   entered before the count (a lower voucher id) is in the book it is compared with. A movement
//!   entered after it is refused: "subsequent" would take it off the count, and the date's
//!   closing stock would then not be the count. A second count of the key that day is refused.
//! - Debit note (round s96): a debit note with items sends the goods back to the supplier, an
//!   outward of the returned quantity. The purchase-return pages (<https://help.tallysolutions.com/tally/purchase-returns-tally/>
//!   and <https://help.tallysolutions.com/tally-prime/purchase-process/purchase-returns-tally/>,
//!   read 2026-12-20) say only "Enter the Name of Item and specify the Quantity and Rate"; the
//!   Stock Items FAQ (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-20) lists
//!   debit notes among what the net available stock depends on. No page says how a return is
//!   valued, the closing value of an item with a debit note is shown only when the two readings
//!   agree (`ledgerly_stock::returns`, used by `valuations_at` in the API), and quantities are
//!   carried. A debit note line with no quantity
//!   (a price cut) moves no goods.
//! - A cancelled voucher has no movement. A post-dated voucher's movements count from its date
//!   (the accounting-entry page, <https://help.tallysolutions.com/accounting-and-inventory/accounting-entry-tally/>,
//!   read 2026-12-20: it "will not affect the regular books until its voucher date becomes
//!   effective"; silent on stock, so stock follows the books of accounts).
//! - Typed `StoreError::Unsupported` (the voucher is valid input whose effect is not handled): a
//!   stock journal line with no Source or Destination side; a non-stock kind with items; a post-dated physical count; a physical count below zero, or above the book
//!   quantity where the excess needs a value; a physical count that shares a key with another count,
//!   or with a movement entered after it, on the same date.
//! - `StoreError::Encoding` (stored data does not fit the model): an unknown item, godown, batch,
//!   unit or voucher type; a batch of another item (round s25); allocation quantities or amounts that do not add up to the line; a unit
//!   that cannot be converted to the item's base unit.

use std::collections::BTreeMap;

use ledgerly_core::{
    BatchId, Date, Decimal, GodownId, Paise, Period, Qty, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{
    BaseVoucherKind, InventoryLine, JournalSide, Masters, StockItem, StockMove, UnitKind,
    ValuationMethod, Voucher, VoucherStatus,
};

use crate::load::{in_period, load_all};
use crate::{SqliteStore, StoreError};

/// Carried stock movements of the company (actual and optional), limited to movements dated
/// inside `period` when given, sorted by `(date, voucher)`.
///
/// `load_books(period)?.stock_moves` is the subset with status [`VoucherStatus::Regular`] or
/// [`VoucherStatus::PostDated`].
///
/// # Errors
/// [`StoreError`] on a read failure; [`StoreError::Unsupported`] for a voucher whose stock effect is
/// not handled; [`StoreError::Encoding`] for stored data that does not fit the model (see the module
/// documentation).
pub fn stock_moves(
    store: &SqliteStore,
    period: Option<Period>,
) -> Result<Vec<StockMove>, StoreError> {
    let (_company, replay) = load_all(store)?;
    let moves = moves_from_vouchers(&replay.masters, &replay.vouchers)?;
    Ok(moves
        .into_iter()
        .filter(|m| in_period(m.date, period))
        .collect())
}

/// The pure part of [`stock_moves`]: the carried movements of `vouchers`, sorted by
/// `(date, voucher)`, after checking every physical count against the book quantity.
///
/// Every voucher is needed, not only those in a period, because a book quantity depends on earlier
/// movements.
///
/// # Errors
/// [`StoreError::Unsupported`] and [`StoreError::Encoding`] as in the module documentation.
pub fn moves_from_vouchers(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
) -> Result<Vec<StockMove>, StoreError> {
    let mut carried = Vec::new();
    let mut counts = Vec::new();
    for voucher in vouchers.values() {
        match project(masters, voucher) {
            Ok(Plan::Nothing) => {}
            Ok(Plan::Moves(moves)) => carried.extend(moves),
            Ok(Plan::Count(count)) => counts.push(count),
            Err(Reject::Unsupported(reason)) => {
                return Err(StoreError::Unsupported {
                    voucher: voucher.id,
                    reason,
                });
            }
            Err(Reject::Invalid(message)) => {
                return Err(StoreError::Encoding(format!("stock moves: {message}")));
            }
        }
    }
    // Stable sort: moves of one voucher keep line and allocation order.
    carried.sort_by_key(|m: &StockMove| (m.date, m.voucher));
    let differences = apply_counts(masters, &carried, counts)?;
    if !differences.is_empty() {
        carried.extend(differences);
        carried.sort_by_key(|m: &StockMove| (m.date, m.voucher));
    }
    Ok(carried)
}

/// The movements of one voucher that is not a physical count. `None` when it is one, or when its
/// stock effect cannot be projected ([`moves_from_vouchers`] then says why).
pub(crate) fn plain_moves(masters: &Masters, voucher: &Voucher) -> Option<Vec<StockMove>> {
    match project(masters, voucher) {
        Ok(Plan::Nothing) => Some(Vec::new()),
        Ok(Plan::Moves(moves)) => Some(moves),
        Ok(Plan::Count(_)) | Err(_) => None,
    }
}

/// Which way a voucher kind moves goods.
#[derive(Clone, Copy)]
enum Direction {
    In,
    Out,
}

/// What inventory lines mean on a voucher of this kind.
enum Effect {
    /// Goods move in the given direction.
    Moves(Direction),
    /// Each line moves goods the way its stock journal side says (round s25).
    BySide,
    /// The lines are a physical count of the stock (regular vouchers only).
    Physical,
    /// Inventory lines do not move stock (orders).
    NoMovement,
    /// Out of the books and actual stock, and not carried: the direction is not decided.
    Outside,
    /// Cannot be projected; the text says why.
    Unsupported(&'static str),
}

fn effect_of(kind: BaseVoucherKind) -> Effect {
    match kind {
        BaseVoucherKind::Purchase
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::CreditNote => Effect::Moves(Direction::In),
        BaseVoucherKind::Sales | BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionOut => {
            Effect::Moves(Direction::Out)
        }
        BaseVoucherKind::SalesOrder | BaseVoucherKind::PurchaseOrder => Effect::NoMovement,
        BaseVoucherKind::PhysicalStock => Effect::Physical,
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => Effect::Outside,
        BaseVoucherKind::DebitNote => Effect::Moves(Direction::Out),
        BaseVoucherKind::StockJournal => Effect::BySide,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal => Effect::Unsupported("this voucher kind does not move stock"),
    }
}

/// What one voucher contributes.
enum Plan {
    /// Nothing to carry.
    Nothing,
    /// Movements, each with the voucher's status.
    Moves(Vec<StockMove>),
    /// A physical count, checked against the book quantity by [`check_counts`].
    Count(PhysicalCount),
}

/// Why a voucher cannot be projected.
enum Reject {
    /// Valid input whose effect is not handled; becomes [`StoreError::Unsupported`].
    Unsupported(String),
    /// Stored data that does not fit the model; becomes [`StoreError::Encoding`].
    Invalid(String),
}

/// One physical count (a regular physical-stock voucher).
struct PhysicalCount {
    voucher: VoucherId,
    date: Date,
    lines: Vec<CountLine>,
}

/// One counted allocation, in base units.
struct CountLine {
    item: StockItemId,
    godown: GodownId,
    batch: Option<BatchId>,
    count: Decimal,
}

impl CountLine {
    fn key(&self) -> BookKey {
        (self.item, self.godown, self.batch)
    }
}

impl PhysicalCount {
    /// The count refused for `reason`.
    fn refused(&self, reason: String) -> StoreError {
        StoreError::Unsupported {
            voucher: self.voucher,
            reason,
        }
    }
}

/// Book quantity key: item, godown and batch.
type BookKey = (StockItemId, GodownId, Option<BatchId>);

fn project(masters: &Masters, voucher: &Voucher) -> Result<Plan, Reject> {
    if voucher.inventory_lines.is_empty() {
        return Ok(Plan::Nothing);
    }
    let kind = masters
        .voucher_types
        .get(&voucher.type_id)
        .ok_or_else(|| {
            Reject::Invalid(format!(
                "the voucher with id {} has stock lines but its voucher type no. {} does not exist",
                voucher.id.0, voucher.type_id.0
            ))
        })?
        .base;
    let effect = effect_of(kind);
    if matches!(effect, Effect::NoMovement) {
        return Ok(Plan::Nothing);
    }
    match voucher.status {
        // A cancelled voucher is kept with its number and has no quantity and no value (the
        // Day Book page, https://help.tallysolutions.com/tally/day-book-tally/, read 2026-12-20:
        // the entry is "assigned in your books to the canceled voucher list" with "the original
        // voucher number intact"; the page is silent on stock, so this follows the books of
        // accounts, where a cancelled voucher has no amounts).
        VoucherStatus::Cancelled => return Ok(Plan::Nothing),
        VoucherStatus::Optional => {
            // Carried only when its direction is known; never an error, and never actual stock.
            return match effect {
                Effect::Moves(direction) => {
                    Ok(Plan::Moves(moves_of(masters, voucher, |_| Ok(direction))?))
                }
                // A line stored without a side (before round s25) has no known direction.
                Effect::BySide
                    if voucher
                        .inventory_lines
                        .iter()
                        .any(|l| l.refs.side.is_none()) =>
                {
                    Ok(Plan::Nothing)
                }
                Effect::BySide => Ok(Plan::Moves(moves_of(masters, voucher, side_direction)?)),
                Effect::Physical
                | Effect::NoMovement
                | Effect::Outside
                | Effect::Unsupported(_) => Ok(Plan::Nothing),
            };
        }
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
    }
    match effect {
        Effect::Moves(direction) => Ok(Plan::Moves(moves_of(masters, voucher, |_| Ok(direction))?)),
        Effect::BySide => Ok(Plan::Moves(moves_of(masters, voucher, side_direction)?)),
        Effect::Physical if voucher.status == VoucherStatus::PostDated => Err(Reject::Unsupported(
            "a post-dated physical stock voucher: no page says how a count dated later is applied"
                .to_owned(),
        )),
        Effect::Physical => Ok(Plan::Count(count_of(masters, voucher)?)),
        Effect::NoMovement | Effect::Outside => Ok(Plan::Nothing),
        Effect::Unsupported(reason) => Err(Reject::Unsupported(reason.to_owned())),
    }
}

/// The direction of a stock journal line: Source lines send goods out of their godown and
/// Destination lines bring them in (stock journal page). A line without a side cannot be
/// projected.
fn side_direction(line: &InventoryLine) -> Result<Direction, Reject> {
    match line.refs.side {
        Some(JournalSide::Source) => Ok(Direction::Out),
        Some(JournalSide::Destination) => Ok(Direction::In),
        None => Err(Reject::Unsupported(
            "a stock journal line records neither the Source nor the Destination side".to_owned(),
        )),
    }
}

/// Movements of a voucher whose lines move goods in the direction `direction_of` gives, one per
/// allocation.
fn moves_of(
    masters: &Masters,
    voucher: &Voucher,
    direction_of: impl Fn(&InventoryLine) -> Result<Direction, Reject>,
) -> Result<Vec<StockMove>, Reject> {
    let mut out = Vec::new();
    let kind = masters.voucher_types.get(&voucher.type_id).map(|t| t.base);
    let customer_return = matches!(
        kind,
        Some(BaseVoucherKind::CreditNote | BaseVoucherKind::RejectionIn)
    );
    for (index, line) in voucher.inventory_lines.iter().enumerate() {
        // An invoice line against a tracking number: its goods move with the note (round s25).
        if kind.is_some_and(|k| !line.moves_stock(k)) {
            continue;
        }
        // A debit or credit note line with no quantity changes the price only: it moves no goods.
        if matches!(
            kind,
            Some(BaseVoucherKind::DebitNote | BaseVoucherKind::CreditNote)
        ) && line.qty.0.is_zero()
        {
            continue;
        }
        let direction = direction_of(line)?;
        for alloc in allocations(masters, line).map_err(|m| line_error(voucher, index, &m))? {
            let (qty_in, qty_out) = match direction {
                Direction::In => (Qty(alloc.qty), Qty::ZERO),
                Direction::Out => (Qty::ZERO, Qty(alloc.qty)),
            };
            out.push(StockMove {
                voucher: voucher.id,
                date: voucher.date,
                item: alloc.item,
                godown: alloc.godown,
                batch: alloc.batch,
                qty_in,
                qty_out,
                value: alloc.amount,
                status: voucher.status,
                customer_return,
            });
        }
    }
    Ok(out)
}

/// The counted allocations of a physical-stock voucher.
fn count_of(masters: &Masters, voucher: &Voucher) -> Result<PhysicalCount, Reject> {
    let mut lines = Vec::new();
    for (index, line) in voucher.inventory_lines.iter().enumerate() {
        for alloc in allocations(masters, line).map_err(|m| line_error(voucher, index, &m))? {
            lines.push(CountLine {
                item: alloc.item,
                godown: alloc.godown,
                batch: alloc.batch,
                count: alloc.qty,
            });
        }
    }
    Ok(PhysicalCount {
        voucher: voucher.id,
        date: voucher.date,
        lines,
    })
}

fn line_error(voucher: &Voucher, index: usize, message: &str) -> Reject {
    Reject::Invalid(format!(
        "{} on {}, inventory line {}: {message}",
        voucher.number.as_deref().map_or_else(
            || format!("the voucher with id {}", voucher.id.0),
            |n| format!("voucher {n}"),
        ),
        voucher.date,
        index.saturating_add(1)
    ))
}

/// The book quantity at books-begin: opening stock per item, godown and batch.
fn opening_book(masters: &Masters) -> Result<BTreeMap<BookKey, Decimal>, StoreError> {
    let mut book: BTreeMap<BookKey, Decimal> = BTreeMap::new();
    for item in masters.stock_items.values() {
        for opening in &item.opening {
            add_to(
                &mut book,
                (item.id, opening.godown, opening.batch),
                opening.qty.0,
            )?;
        }
    }
    Ok(book)
}

/// Applies every physical count to the book quantity at its date, returning the outward of each
/// shortage and the inward of each excess.
///
/// The book quantity is opening stock plus the movements dated before the count or entered before
/// it on its date, per item, godown and batch, with each earlier count's quantity in place of the
/// book's (module docs). Two batches of one item are two keys (round s27): the book of one batch
/// does not depend on the order of the other batch's movements that day.
fn apply_counts(
    masters: &Masters,
    carried: &[StockMove],
    mut counts: Vec<PhysicalCount>,
) -> Result<Vec<StockMove>, StoreError> {
    counts.sort_by_key(|c| (c.date, c.voucher));
    let mut per_day: BTreeMap<(Date, BookKey), usize> = BTreeMap::new();
    for count in &counts {
        for line in &count.lines {
            bump(&mut per_day, (count.date, line.key()));
        }
    }
    // Only the books' own movements change the book quantity: an optional voucher is not in the
    // stock, so it is no movement to be before or after. `carried` is sorted by date.
    let regular: Vec<&StockMove> = carried
        .iter()
        .filter(|m| counts_in_books(m.status))
        .collect();
    let mut on_day: BTreeMap<(Date, BookKey), Vec<&StockMove>> = BTreeMap::new();
    for m in &regular {
        let key = (m.date, (m.item, m.godown, m.batch));
        if per_day.contains_key(&key) {
            on_day.entry(key).or_default().push(m);
        }
    }

    let mut book = opening_book(masters)?;
    let mut next = 0_usize;
    let mut found = Vec::new();
    for count in &counts {
        while let Some(m) = regular.get(next) {
            if m.date >= count.date {
                break;
            }
            let delta = m.qty_in.0.checked_sub(m.qty_out.0).ok_or_else(overflow)?;
            add_to(&mut book, (m.item, m.godown, m.batch), delta)?;
            next = next.saturating_add(1);
        }
        for line in &count.lines {
            let key = line.key();
            if per_day.get(&(count.date, key)).copied().unwrap_or(0) > 1 {
                return Err(count.refused("the count shares item and godown with another count on the same date, and no page says which stands".to_owned()));
            }
            if line.count.is_sign_negative() && !line.count.is_zero() {
                return Err(count.refused(format!(
                    "the physical count {} is negative; a physical stock quantity cannot be negative",
                    line.count
                )));
            }
            let day = day_before(
                count,
                on_day
                    .get(&(count.date, key))
                    .map_or(&[][..], Vec::as_slice),
            )?;
            let at_start = book.get(&key).copied().unwrap_or(Decimal::ZERO);
            let book_qty = at_start.checked_add(day).ok_or_else(overflow)?;
            if let Some(m) = difference(masters, &regular, count, line, book_qty)? {
                found.push(m);
                // The day's own movements are added when the loop passes the date, so that the
                // date closes at the count.
                let start = line.count.checked_sub(day).ok_or_else(overflow)?;
                book.insert(key, start);
            }
        }
    }
    Ok(found)
}

/// The net of the day's movements of a counted key entered before the count; one entered after it is refused
/// (module docs).
fn day_before(count: &PhysicalCount, moves: &[&StockMove]) -> Result<Decimal, StoreError> {
    let mut net = Decimal::ZERO;
    for m in moves {
        if m.voucher > count.voucher {
            return Err(count.refused("the count shares item and godown with a movement entered after it on the same date, and no page says whether the count or the movement comes last that day; date the later voucher the next day, or enter the count again after it".to_owned()));
        }
        net = net
            .checked_add(m.qty_in.0)
            .and_then(|n| n.checked_sub(m.qty_out.0))
            .ok_or_else(overflow)?;
    }
    Ok(net)
}

/// The movement that takes the book quantity `book_qty` to the count, `None` when they agree.
fn difference(
    masters: &Masters,
    regular: &[&StockMove],
    count: &PhysicalCount,
    line: &CountLine,
    book_qty: Decimal,
) -> Result<Option<StockMove>, StoreError> {
    if line.count == book_qty {
        return Ok(None);
    }
    let excess = line.count > book_qty;
    if excess {
        check_excess(masters, regular, count, line, book_qty)?;
    }
    let by = line.count.checked_sub(book_qty).ok_or_else(overflow)?.abs();
    let (qty_in, qty_out) = if excess {
        (Qty(by), Qty::ZERO)
    } else {
        (Qty::ZERO, Qty(by))
    };
    Ok(Some(StockMove {
        voucher: count.voucher,
        date: count.date,
        item: line.item,
        godown: line.godown,
        batch: line.batch,
        qty_in,
        qty_out,
        value: Paise::ZERO,
        status: VoucherStatus::Regular,
        customer_return: false,
    }))
}

/// Refuses an excess whose item has no value for it (module docs): at average cost or FIFO, and at
/// last purchase cost with neither a purchase by the count's date nor an opening stock.
fn check_excess(
    masters: &Masters,
    regular: &[&StockMove],
    count: &PhysicalCount,
    line: &CountLine,
    book_qty: Decimal,
) -> Result<(), StoreError> {
    let refuse = |why: &str| {
        Err(count.refused(format!(
            "the physical count {} is an excess over the book quantity {book_qty}; {why}",
            line.count
        )))
    };
    let Some(item) = masters.stock_items.get(&line.item) else {
        return refuse("its item is not in the masters");
    };
    let has_rate = match item.valuation {
        ValuationMethod::AverageCost | ValuationMethod::Fifo => {
            return refuse(
                "no page gives the value of an excess of an item at average cost or FIFO. Record the goods found in a stock journal, on the Destination side with their rate, and then the count",
            );
        }
        ValuationMethod::LastPurchaseCost => {
            item.opening.iter().any(|o| o.qty.0 > Decimal::ZERO)
                || regular.iter().any(|m| {
                    m.item == line.item
                        && m.date <= count.date
                        && m.qty_in.0 > Decimal::ZERO
                        && !m.customer_return
                        && !m.value.is_zero()
                })
        }
        ValuationMethod::StandardCost => true,
    };
    if has_rate {
        Ok(())
    } else {
        refuse(
            "the item is at last purchase cost and nothing was purchased by that date, so the goods found have no rate. Enter the opening stock or the purchase first",
        )
    }
}

/// Whether a movement of a voucher in this status is in the books' stock: a regular voucher's, and
/// a post-dated voucher's from its date (the books show it only once its date is reached).
pub(crate) fn counts_in_books(status: VoucherStatus) -> bool {
    match status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

fn bump<K: Ord>(counter: &mut BTreeMap<K, usize>, key: K) {
    let slot = counter.entry(key).or_insert(0);
    *slot = slot.saturating_add(1);
}

fn add_to(
    book: &mut BTreeMap<BookKey, Decimal>,
    key: BookKey,
    delta: Decimal,
) -> Result<(), StoreError> {
    let slot = book.entry(key).or_insert(Decimal::ZERO);
    *slot = slot.checked_add(delta).ok_or_else(overflow)?;
    Ok(())
}

fn overflow() -> StoreError {
    StoreError::Encoding("stock moves: quantity overflow".to_owned())
}

/// One allocation of an inventory line, with its quantity in base units.
struct Alloc {
    item: StockItemId,
    godown: GodownId,
    batch: Option<BatchId>,
    qty: Decimal,
    amount: Paise,
}

/// Validates the allocations of `line` and converts their quantities to the base unit.
fn allocations(masters: &Masters, line: &InventoryLine) -> Result<Vec<Alloc>, String> {
    let item = masters
        .stock_items
        .get(&line.item)
        .ok_or_else(|| format!("stock item no. {} does not exist", line.item.0))?;
    let factor = base_factor(masters, item, line.unit)?;
    if line.godowns.is_empty() {
        return Err("no godown allocation, so the stock location is unknown".to_owned());
    }
    let mut qty_sum = Decimal::ZERO;
    let mut amount_sum = Paise::new(0);
    let mut out = Vec::with_capacity(line.godowns.len());
    for allocation in &line.godowns {
        if allocation.qty.0.is_sign_negative() || allocation.amount.is_negative() {
            return Err("an allocation has a negative quantity or amount".to_owned());
        }
        if !masters.godowns.contains_key(&allocation.godown) {
            return Err(format!("godown no. {} does not exist", allocation.godown.0));
        }
        if let Some(batch) = allocation.batch {
            let owner = masters
                .batches
                .get(&batch)
                .ok_or_else(|| format!("batch no. {} does not exist", batch.0))?
                .item;
            if owner != line.item {
                return Err(format!(
                    "batch {} belongs to {}, not to {}",
                    masters.batch_name(batch),
                    masters.item_name(owner),
                    item.name
                ));
            }
        }
        qty_sum = qty_sum
            .checked_add(allocation.qty.0)
            .ok_or_else(|| "quantity overflow".to_owned())?;
        amount_sum = amount_sum
            .checked_add(allocation.amount)
            .map_err(|e| format!("amount: {e}"))?;
        let qty = allocation
            .qty
            .0
            .checked_mul(factor)
            .ok_or_else(|| "quantity overflow converting to the base unit".to_owned())?;
        out.push(Alloc {
            item: line.item,
            godown: allocation.godown,
            batch: allocation.batch,
            qty,
            amount: allocation.amount,
        });
    }
    if qty_sum != line.qty.0 {
        return Err(format!(
            "allocation quantities sum to {qty_sum} but the line quantity is {}",
            line.qty.0
        ));
    }
    if amount_sum != line.amount {
        return Err(format!(
            "allocation amounts sum to {} paise but the line amount is {} paise",
            amount_sum.get(),
            line.amount.get()
        ));
    }
    Ok(out)
}

/// Base units in one `unit` of `item`.
fn base_factor(masters: &Masters, item: &StockItem, unit: UnitId) -> Result<Decimal, String> {
    let factor = if unit == item.unit {
        Decimal::ONE
    } else if let Some(alt) = item.alt_unit.filter(|alt| alt.unit == unit) {
        alt.base_per_alt
    } else {
        let master = masters
            .units
            .get(&unit)
            .ok_or_else(|| format!("unit no. {} does not exist", unit.0))?;
        match &master.kind {
            UnitKind::Compound {
                first,
                factor,
                second,
            } if *first == unit && *second == item.unit => *factor,
            UnitKind::Compound { .. } | UnitKind::Simple => {
                return Err(format!(
                    "unit {} is neither the base unit {} of {}, its alternate unit, \
                     nor a compound unit of the base unit, so the quantity cannot be converted",
                    masters.unit_name(unit),
                    masters.unit_name(item.unit),
                    item.name
                ));
            }
        }
    };
    if factor <= Decimal::ZERO {
        return Err(format!(
            "unit {} has a conversion factor that is not positive",
            masters.unit_name(unit)
        ));
    }
    Ok(factor)
}
