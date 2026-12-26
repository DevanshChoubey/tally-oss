//! The purchases returned goods can have come from, and the ways to place several returns
//! ([`crate::returns`] has the readings and the argument that nothing is left out).
//!
//! A **code** says how many returns of each kind have been placed: a number in mixed radix with
//! one digit for each kind. Two returns are of one kind when they take the same quantity and
//! amount and the same purchases can have held them, so swapping them changes no figure.

use ledgerly_core::{BatchId, Date, Decimal, MoneyError, Paise, VoucherId};
use ledgerly_model::{StockItem, StockMove};

use crate::StockError;
use crate::fifo::opening_layer;

/// The most steps spent on one item. A step is one way to take returns off one purchase, or one
/// movement replayed over a purchase that is partly issued.
const MAX_STEPS: usize = 500_000;

/// Why the readings of one item could not all be worked out.
#[derive(Debug)]
pub(crate) enum Stop {
    /// More than [`MAX_STEPS`].
    TooMany,
    /// A valuation error.
    Error(StockError),
}

impl From<StockError> for Stop {
    fn from(e: StockError) -> Self {
        Stop::Error(e)
    }
}

impl From<MoneyError> for Stop {
    fn from(e: MoneyError) -> Self {
        Stop::Error(StockError::Money(e))
    }
}

pub(crate) fn overflow() -> StockError {
    StockError::Money(MoneyError::Overflow)
}

pub(crate) fn plus(a: Decimal, b: Decimal) -> Result<Decimal, StockError> {
    a.checked_add(b).ok_or_else(overflow)
}

pub(crate) fn minus(a: Decimal, b: Decimal) -> Result<Decimal, StockError> {
    a.checked_sub(b).ok_or_else(overflow)
}

/// The steps left for one item.
pub(crate) struct Budget(usize);

impl Budget {
    pub(crate) fn new() -> Self {
        Self(MAX_STEPS)
    }

    pub(crate) fn spend(&mut self, steps: usize) -> Result<(), Stop> {
        self.0 = self.0.checked_sub(steps).ok_or(Stop::TooMany)?;
        Ok(())
    }
}

/// Goods that came in: an opening stock row or a receipt.
#[derive(Debug, Clone)]
pub(crate) struct Lot {
    pub(crate) qty: Decimal,
    pub(crate) value: Paise,
    /// When it came in; `None` for opening stock.
    pub(crate) rank: Option<(Date, VoucherId)>,
    batch: Option<BatchId>,
    /// Returned goods can have come from it: opening stock, a purchase or a receipt note.
    purchase: bool,
}

/// The item's lots in the order FIFO takes them: the opening rows with a quantity, then the
/// receipts. Goods customers returned are no lot. `moves` are sorted by `(date, voucher)`.
pub(crate) fn lots(
    item: &StockItem,
    moves: &[StockMove],
    purchase: impl Fn(VoucherId) -> bool,
) -> Result<Vec<Lot>, StockError> {
    let mut out = Vec::new();
    for row in &item.opening {
        if let Some(layer) = opening_layer(row)? {
            out.push(Lot {
                qty: layer.qty,
                value: layer.value.unwrap_or(Paise::ZERO),
                rank: None,
                batch: row.batch,
                purchase: true,
            });
        }
    }
    for m in moves
        .iter()
        .filter(|m| !m.qty_in.0.is_zero() && !m.customer_return)
    {
        out.push(Lot {
            qty: m.qty_in.0,
            value: m.value,
            rank: Some((m.date, m.voucher)),
            batch: m.batch,
            purchase: purchase(m.voucher),
        });
    }
    Ok(out)
}

/// What comes off one lot: a return, or a price cut (no quantity).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Off {
    pub(crate) qty: Decimal,
    pub(crate) value: Paise,
    /// The lots at an index below this came in before it.
    before: usize,
    /// One more lot it can come off, whenever that came in (a price cut's first purchase).
    also: Option<usize>,
    batch: Option<BatchId>,
    /// How many alike there are.
    pub(crate) count: u64,
}

/// The number of lots that came in before `rank`; opening stock came before everything.
fn before(lots: &[Lot], rank: (Date, VoucherId)) -> usize {
    lots.partition_point(|l| l.rank.is_none_or(|r| r < rank))
}

/// A return, as what comes off a lot.
pub(crate) fn off_of_return(lots: &[Lot], back: &StockMove) -> Off {
    Off {
        qty: back.qty_out.0,
        value: back.value,
        before: before(lots, (back.date, back.voucher)),
        also: None,
        batch: back.batch,
        count: 1,
    }
}

/// A price cut, as what comes off a lot: any that came in before the note, and the first purchase
/// whenever it came in. With no date it can come off any.
pub(crate) fn off_of_cut(lots: &[Lot], value: Paise, on: Option<(Date, VoucherId)>) -> Off {
    Off {
        qty: Decimal::ZERO,
        value,
        before: on.map_or(lots.len(), |rank| before(lots, rank)),
        also: lots.iter().position(|l| l.purchase && l.rank.is_some()),
        batch: None,
        count: 1,
    }
}

/// A way to take returns off one lot: what it adds to the code, and what comes off in all.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Choice {
    pub(crate) code: u64,
    pub(crate) qty: Decimal,
    pub(crate) value: Paise,
}

impl Choice {
    pub(crate) const NONE: Choice = Choice {
        code: 0,
        qty: Decimal::ZERO,
        value: Paise::ZERO,
    };
}

/// The lots of an item and what is to be placed on them.
pub(crate) struct Places<'a> {
    pub(crate) lots: &'a [Lot],
    /// One entry for each kind.
    pub(crate) offs: Vec<Off>,
}

impl<'a> Places<'a> {
    pub(crate) fn new(lots: &'a [Lot], all: Vec<Off>) -> Self {
        let mut offs: Vec<Off> = Vec::new();
        for off in all {
            match offs.iter_mut().find(|o| {
                Off {
                    count: 1,
                    ..(*o).clone()
                } == off
            }) {
                Some(same) => same.count = same.count.saturating_add(1),
                None => offs.push(off),
            }
        }
        Self { lots, offs }
    }

    /// Whether `off` can have come off the lot at `index`, whatever else came off it.
    pub(crate) fn reaches(&self, off: &Off, index: usize) -> bool {
        self.lots.get(index).is_some_and(|lot| {
            (index < off.before || off.also == Some(index))
                && lot.purchase
                && (off.batch.is_none() || lot.batch == off.batch)
        })
    }

    fn holds(&self, off: &Off, index: usize) -> bool {
        self.reaches(off, index) && self.lots.get(index).is_some_and(|lot| lot.qty >= off.qty)
    }

    /// The last lot that can hold each kind; `None` when one kind has none.
    pub(crate) fn last_holders(&self) -> Option<Vec<usize>> {
        self.offs
            .iter()
            .map(|off| (0..self.lots.len()).rev().find(|i| self.holds(off, *i)))
            .collect()
    }

    /// A kind no single lot can hold, with the quantity its lots hold together.
    pub(crate) fn homeless(&self) -> Result<Option<(&Off, Decimal)>, StockError> {
        for off in &self.offs {
            if (0..self.lots.len()).any(|i| self.holds(off, i)) {
                continue;
            }
            let mut held = Decimal::ZERO;
            for (i, lot) in self.lots.iter().enumerate() {
                if self.reaches(off, i) {
                    held = plus(held, lot.qty)?;
                }
            }
            return Ok(Some((off, held)));
        }
        Ok(None)
    }

    /// Whether the lots can have held every return when a return may have come from several of
    /// them. `false` when no way is found within the step limit.
    pub(crate) fn fit_in_parts(&self) -> Result<bool, StockError> {
        if self.offs.len().saturating_mul(self.lots.len()) > MAX_STEPS {
            return Ok(false);
        }
        let mut left: Vec<Decimal> = self.lots.iter().map(|l| l.qty).collect();
        let mut order: Vec<&Off> = self.offs.iter().collect();
        // A return of a batch has fewer lots, and an earlier one has fewer still; each takes the
        // latest lots it can, which leaves the earlier ones to those that can take no other.
        order.sort_by_key(|o| (o.batch.is_none(), o.before));
        for off in order {
            let mut need = off
                .qty
                .checked_mul(Decimal::from(off.count))
                .ok_or_else(overflow)?;
            let mut reached = false;
            for (i, free) in left.iter_mut().enumerate().rev() {
                if self.reaches(off, i) {
                    reached = true;
                    let part = need.min(*free);
                    *free = minus(*free, part)?;
                    need = minus(need, part)?;
                }
            }
            if !reached || need > Decimal::ZERO {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// One reading: each return whole off the latest (or the earliest) lot with room for it. What
    /// comes off each lot; `None` when this order leaves a return without a place.
    pub(crate) fn one_plan(&self, latest: bool) -> Result<Option<Vec<Choice>>, StockError> {
        let returns: u64 = self.offs.iter().map(|o| o.count).sum();
        let returns = usize::try_from(returns).unwrap_or(usize::MAX);
        if returns.saturating_mul(self.lots.len()) > MAX_STEPS {
            return Ok(None);
        }
        let mut plan = vec![Choice::NONE; self.lots.len()];
        let mut order: Vec<&Off> = self.offs.iter().collect();
        order.sort_by_key(|o| o.before);
        for off in order {
            for _ in 0..off.count {
                let mut place = None;
                for (i, (lot, taken)) in self.lots.iter().zip(&plan).enumerate() {
                    if self.reaches(off, i) && minus(lot.qty, taken.qty)? >= off.qty {
                        place = Some(i);
                        if !latest {
                            break;
                        }
                    }
                }
                let Some(taken) = place.and_then(|i| plan.get_mut(i)) else {
                    return Ok(None);
                };
                taken.qty = plus(taken.qty, off.qty)?;
                taken.value = taken.value.checked_add(off.value)?;
            }
        }
        Ok(Some(plan))
    }
}

/// The codes of a set of returns (module docs).
pub(crate) struct Codes {
    /// The value of one of each kind in the code.
    strides: Vec<u64>,
    /// Everything placed.
    pub(crate) full: u64,
}

impl Codes {
    /// `None` when the codes do not fit a `u64`: far more than could ever be tried.
    pub(crate) fn new(offs: &[Off]) -> Option<Self> {
        let mut strides = Vec::with_capacity(offs.len());
        let mut radix: u64 = 1;
        for off in offs {
            strides.push(radix);
            radix = radix.checked_mul(off.count.checked_add(1)?)?;
        }
        Some(Self {
            strides,
            full: radix.checked_sub(1)?,
        })
    }

    /// How many of kind `kind` the code `taken` has placed.
    pub(crate) fn placed(&self, places: &Places<'_>, taken: u64, kind: usize) -> u64 {
        match (self.strides.get(kind), places.offs.get(kind)) {
            (Some(stride), Some(off)) => taken
                .checked_div(*stride)
                .and_then(|n| n.checked_rem(off.count.saturating_add(1)))
                .unwrap_or(0),
            (None, _) | (_, None) => 0,
        }
    }

    /// Every way to take returns not yet in `taken` off the lot at `index`, none of them first.
    pub(crate) fn choices(
        &self,
        places: &Places<'_>,
        index: usize,
        taken: u64,
        budget: &mut Budget,
    ) -> Result<Vec<Choice>, Stop> {
        budget.spend(1)?;
        let mut out = vec![Choice::NONE];
        let Some(lot) = places.lots.get(index) else {
            return Ok(out);
        };
        for (kind, off) in places.offs.iter().enumerate() {
            if !places.holds(off, index) {
                continue;
            }
            let stride = self.strides.get(kind).copied().unwrap_or(0);
            let left = off.count.saturating_sub(self.placed(places, taken, kind));
            for base in out.clone() {
                let mut at = base;
                for _ in 0..left {
                    at.qty = plus(at.qty, off.qty)?;
                    if at.qty > lot.qty {
                        break;
                    }
                    at.value = at.value.checked_add(off.value)?;
                    at.code = at.code.saturating_add(stride);
                    budget.spend(1)?;
                    out.push(at);
                }
            }
        }
        Ok(out)
    }
}

/// What is left of a lot after a choice came off it.
pub(crate) enum Left {
    /// Quantity and value.
    Lot(Decimal, Paise),
    /// The amount cannot come off: it is more than the lot cost, or it leaves an amount with no
    /// quantity. The quantity left.
    NoCost(Decimal),
}

/// What `choice` leaves of `lot`.
pub(crate) fn left_of(lot: &Lot, choice: Choice) -> Result<Left, StockError> {
    let qty = minus(lot.qty, choice.qty)?;
    let value = lot.value.checked_sub(choice.value)?;
    Ok(
        if value.is_negative() || (qty.is_zero() && !value.is_zero()) {
            Left::NoCost(qty)
        } else {
            Left::Lot(qty, value)
        },
    )
}

/// A reading that has no figure: the lot, and what would come off it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bad {
    pub(crate) lot: usize,
    pub(crate) qty: Decimal,
    pub(crate) value: Paise,
}

/// The closing values over all readings.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Spread {
    /// The least and the greatest; `None` when no reading has a figure.
    pub(crate) range: Option<(Paise, Paise)>,
    /// A reading that has no figure.
    pub(crate) bad: Option<Bad>,
}

impl Spread {
    pub(crate) fn add(&mut self, low: Paise, high: Paise) {
        self.range = Some(match self.range {
            Some((a, b)) => (a.min(low), b.max(high)),
            None => (low, high),
        });
    }

    pub(crate) fn join(&mut self, other: Spread) {
        if let Some((low, high)) = other.range {
            self.add(low, high);
        }
        self.bad = self.bad.or(other.bad);
    }
}
