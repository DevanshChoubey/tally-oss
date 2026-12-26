//! Stock Item Allocations: the godown and batch split of one stock line (round s25).
//!
//! # What the accounting product documents (read 2026-11-29)
//!
//! * Without more godowns all stock sits in the default godown, Main Location, and voucher entry
//!   shows no godown list (godowns FAQ,
//!   <https://help.tallysolutions.com/tally-prime/godowns-locations/godowns-locations-faq-tally/>).
//!   So a company with one godown keeps the line as it is and the whole quantity goes there.
//! * With more godowns, Enter on the stock item of a sales or purchase line opens the Stock Item
//!   Allocations screen: choose the godown and enter the quantity, then Ctrl+A
//!   (<https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>).
//!   Several godowns can be chosen for one item, each with its quantity, and End of List (Enter
//!   on the first blank field) accepts the allocations and goes back to the invoice (the same
//!   FAQ). The quantities and amounts of the allocations are the line's.
//! * An item set to "Maintain in batches" asks for the batch on each allocation: "Select an
//!   active Batch or create a New Number", with the manufacturing and expiry dates when the item
//!   tracks them, and one line may take several batches
//!   (<https://help.tallysolutions.com/purchase-with-batches/> and
//!   <https://help.tallysolutions.com/sales-with-batches/>).
//!
//! # What Ledgerly does
//!
//! * The panel has one row per allocation, with the columns the line needs: Godown (more than one
//!   godown), Batch (an item kept in batches), Mfg date and Expiry date (when the item tracks
//!   them) and Quantity. Enter on a blank row closes it, the line's quantity becomes the sum of
//!   the rows (exact decimal arithmetic on what was typed) and the keyboard goes on to the rate.
//! * The batch list offers the item's batches whose name contains what was typed, then New
//!   Number. A new batch is created when the invoice is saved, with the dates typed for it; the
//!   dates of an existing batch are shown, not changed here (it is altered as a master).
//! * The line keeps one rate. An allocation's amount is its quantity x the line rate less the
//!   line discount, which must come to whole paise; a line amount typed by hand is not split
//!   across rows, because no source gives a rule for splitting it (refused, not guessed).
//! * Nothing here defaults a godown when the company has several, or a batch: a line with no
//!   allocation is refused with "choose a godown" or "choose a batch".

use super::draft::InvoiceRow;
use super::{InvoiceError, parse_decimal};
use ledgerly_core::{
    BatchId, Date, Decimal, GodownId, MoneyError, Paise, Qty, RoundingRule, round_rupees_to_paise,
};
use ledgerly_model::{Batch, GodownAllocation, Masters, StockItem};

/// One row of a line's allocations, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllocRow {
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown field (the query, or the picked godown's name).
    pub godown_text: String,
    /// Quantity in the item's unit.
    pub qty_text: String,
    /// The existing batch, once picked; `None` with a name in `batch_text` is a new batch.
    pub batch: Option<BatchId>,
    /// The text in the batch field (the query, the picked batch's name or a new batch number).
    pub batch_text: String,
    /// The manufacturing date of a new batch, `DD-MM-YYYY`; empty for none.
    pub mfg_text: String,
    /// The expiry date of a new batch, `DD-MM-YYYY`, or a period after its manufacturing date
    /// (`3 months`); empty for none.
    pub expiry_text: String,
}

impl AllocRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.godown.is_none()
            && self.batch.is_none()
            && [
                &self.godown_text,
                &self.qty_text,
                &self.batch_text,
                &self.mfg_text,
                &self.expiry_text,
            ]
            .iter()
            .all(|t| t.trim().is_empty())
    }
}

/// Which box of an allocation row has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocColumn {
    /// The godown.
    Godown,
    /// The batch.
    Batch,
    /// The manufacturing date of a new batch.
    Mfg,
    /// The expiry date of a new batch.
    Expiry,
    /// The quantity.
    Qty,
}

/// The open Stock Item Allocations panel: the line it belongs to and where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocPanel {
    /// The stock line (0-based).
    pub line: usize,
    /// The allocation row (0-based).
    pub row: usize,
    /// The box in that row.
    pub column: AllocColumn,
    /// The highlighted entry of the godown or batch list.
    pub pick: usize,
}

/// `true` when the company has more than one godown, so a stock line asks for its godowns.
#[must_use]
pub fn asks_godowns(masters: &Masters) -> bool {
    masters.godowns.len() > 1
}

/// `true` when a line of `item` opens Stock Item Allocations: more than one godown, or an item
/// kept in batches.
#[must_use]
pub fn asks_allocations(masters: &Masters, item: &StockItem) -> bool {
    asks_godowns(masters) || item.batches_enabled
}

/// The columns of the panel for a line of `item`, in keyboard order.
#[must_use]
pub fn alloc_columns(masters: &Masters, item: &StockItem) -> Vec<AllocColumn> {
    let mut out = Vec::with_capacity(5);
    if asks_godowns(masters) {
        out.push(AllocColumn::Godown);
    }
    if item.batches_enabled {
        out.push(AllocColumn::Batch);
        if item.track_mfg_date {
            out.push(AllocColumn::Mfg);
        }
        if item.use_expiry_dates {
            out.push(AllocColumn::Expiry);
        }
    }
    out.push(AllocColumn::Qty);
    out
}

/// A godown offered by the list: its id and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodownHit {
    /// The godown.
    pub id: GodownId,
    /// Its name.
    pub name: String,
}

/// Godowns whose name contains `query` (case-insensitive), names starting with it first, then by
/// name. An empty query lists every godown.
#[must_use]
pub fn search_godowns(masters: &Masters, query: &str) -> Vec<GodownHit> {
    ranked(
        masters.godowns.values().map(|g| (g.id, g.name.as_str())),
        query,
    )
    .into_iter()
    .map(|(id, name)| GodownHit { id, name })
    .collect()
}

/// An entry of the batch list: an existing batch of the item, or New Number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchHit {
    /// An existing batch, with its name.
    Existing(BatchId, String),
    /// A new batch number, named by what was typed.
    NewNumber,
}

/// The batch list for `item`: its batches whose name contains `query` (case-insensitive, names
/// starting with it first), then New Number.
#[must_use]
pub fn search_batches(masters: &Masters, item: &StockItem, query: &str) -> Vec<BatchHit> {
    let mut out: Vec<BatchHit> = ranked(
        masters
            .batches
            .values()
            .filter(|b| b.item == item.id)
            .map(|b| (b.id, b.name.as_str())),
        query,
    )
    .into_iter()
    .map(|(id, name)| BatchHit::Existing(id, name))
    .collect();
    out.push(BatchHit::NewNumber);
    out
}

/// Entries whose name contains `query`, those starting with it first, then by name.
fn ranked<'a, K: Copy>(names: impl Iterator<Item = (K, &'a str)>, query: &str) -> Vec<(K, String)> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<(bool, String, K, String)> = names
        .filter_map(|(id, name)| {
            let lower = name.to_lowercase();
            (q.is_empty() || lower.contains(&q))
                .then(|| (!lower.starts_with(&q), lower, id, name.to_owned()))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found
        .into_iter()
        .map(|(_, _, id, name)| (id, name))
        .collect()
}

/// The existing batch of `item` named `name` (case-insensitive), if any.
fn batch_named<'a>(masters: &'a Masters, item: &StockItem, name: &str) -> Option<&'a Batch> {
    let name = name.trim();
    masters
        .batches
        .values()
        .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
}

/// Parses a full date `DD-MM-YYYY` or `DD/MM/YYYY`; empty text is no date.
///
/// # Errors
/// A reason in words for any other text.
pub(crate) fn parse_full_date(text: &str) -> Result<Option<Date>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let bad = || format!("{text} is not a date; type it as DD-MM-YYYY");
    let parts: Vec<&str> = text.split(['-', '/']).collect();
    let [d, m, y] = parts.as_slice() else {
        return Err(bad());
    };
    if y.len() != 4 {
        return Err(bad());
    }
    let day: u8 = d.parse().map_err(|_| bad())?;
    let month: u8 = m.parse().map_err(|_| bad())?;
    let year: i32 = y.parse().map_err(|_| bad())?;
    let month = time::Month::try_from(month).map_err(|_| bad())?;
    Date::from_calendar_date(year, month, day)
        .map(Some)
        .map_err(|_| bad())
}

/// The sum of the typed allocation quantities of a line of `item`, or what is wrong with them.
///
/// # Errors
/// A reason in words when a row has no godown (more than one godown), no batch (an item kept in
/// batches), no quantity, or a quantity that is not a number or is zero.
pub(super) fn allocated_qty(
    masters: &Masters,
    item: &StockItem,
    rows: &[AllocRow],
) -> Result<Option<Decimal>, String> {
    let mut sum: Option<Decimal> = None;
    for (n, row) in rows.iter().enumerate().filter(|(_, r)| !r.is_blank()) {
        let at = n.saturating_add(1);
        if asks_godowns(masters) && !row.godown.is_some_and(|g| masters.godowns.contains_key(&g)) {
            return Err(format!("allocation row {at}: choose a godown"));
        }
        if item.batches_enabled && row.batch.is_none() && row.batch_text.trim().is_empty() {
            return Err(format!("allocation row {at}: choose a batch"));
        }
        if row.qty_text.trim().is_empty() {
            return Err(format!("allocation row {at}: quantity is missing"));
        }
        let qty = parse_decimal(&row.qty_text).map_err(|e| format!("allocation row {at}: {e}"))?;
        if qty.is_zero() {
            return Err(format!(
                "allocation row {at}: quantity must be more than zero"
            ));
        }
        sum = Some(
            sum.unwrap_or(Decimal::ZERO)
                .checked_add(qty)
                .ok_or_else(|| "quantity overflow".to_owned())?,
        );
    }
    Ok(sum)
}

/// The new batches the typed rows name, in line and row order, each once per item, with ids
/// after the last batch the books hold. Saving the invoice creates them before the voucher.
///
/// # Errors
/// [`InvoiceError::Line`] when a new batch's date is not a date, or its expiry is before its
/// manufacturing date.
pub fn planned_batches(masters: &Masters, rows: &[InvoiceRow]) -> Result<Vec<Batch>, InvoiceError> {
    let mut next = masters.batches.keys().next_back().map_or(0, |b| b.0);
    let mut out: Vec<Batch> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let line = index.saturating_add(1);
        let Some(item) = row
            .item
            .and_then(|id| masters.stock_items.get(&id))
            .filter(|i| i.batches_enabled)
        else {
            continue;
        };
        for alloc in row.allocations.iter().filter(|a| !a.is_blank()) {
            let name = alloc.batch_text.trim();
            if alloc.batch.is_some()
                || name.is_empty()
                || batch_named(masters, item, name).is_some()
                || out
                    .iter()
                    .any(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
            {
                continue;
            }
            let bad = |reason: String| InvoiceError::Line { line, reason };
            let mfg = if item.track_mfg_date {
                parse_full_date(&alloc.mfg_text).map_err(|e| bad(format!("Mfg date: {e}")))?
            } else {
                None
            };
            let expiry = if item.use_expiry_dates {
                crate::screens::batch_expiry::expiry_date(&alloc.mfg_text, &alloc.expiry_text)
                    .map_err(|e| bad(format!("Expiry date: {e}")))?
            } else {
                None
            };
            if let (Some(m), Some(e)) = (mfg, expiry)
                && e < m
            {
                return Err(bad(format!(
                    "batch {name}: the expiry date is before the manufacturing date"
                )));
            }
            next = next
                .checked_add(1)
                .ok_or(InvoiceError::Money(MoneyError::Overflow))?;
            out.push(Batch {
                id: BatchId(next),
                item: item.id,
                name: name.to_owned(),
                mfg,
                expiry,
            });
        }
    }
    Ok(out)
}

/// The batch of one allocation row of `item`: the picked batch, the existing batch of that name,
/// or the planned new batch of that name.
fn row_batch(
    masters: &Masters,
    planned: &[Batch],
    item: &StockItem,
    row: &AllocRow,
) -> Result<BatchId, String> {
    if let Some(id) = row
        .batch
        .filter(|id| masters.batches.get(id).is_some_and(|b| b.item == item.id))
    {
        return Ok(id);
    }
    let name = row.batch_text.trim();
    if name.is_empty() {
        return Err("choose a batch".to_owned());
    }
    batch_named(masters, item, name)
        .map(|b| b.id)
        .or_else(|| {
            planned
                .iter()
                .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
                .map(|b| b.id)
        })
        .ok_or_else(|| format!("batch {name} is not one of the item's batches"))
}

/// The allocations of a stock line of `item` whose quantity is `qty` and amount `amount`.
///
/// One godown and no batches: the whole line goes there. No godown: no allocation (the store
/// refuses it on save, as before). Otherwise the typed rows, each worth its quantity x `rate`
/// less `discount` percent, with its godown (the only one when the company has one) and batch.
///
/// # Errors
/// [`InvoiceError::Line`] when a line that asks for allocations has none, when the rows do not
/// add up to the line quantity, when a typed line amount would have to be split, or when an
/// allocation's amount is not whole paise.
#[expect(
    clippy::too_many_arguments,
    reason = "the line's own figures, kept apart so the caller's parsing stays in one place"
)]
pub(super) fn line_allocations(
    masters: &Masters,
    item: &StockItem,
    planned: &[Batch],
    row: &InvoiceRow,
    line: usize,
    qty: Decimal,
    rate: Decimal,
    discount: Decimal,
    amount: Paise,
) -> Result<Vec<GodownAllocation>, InvoiceError> {
    let bad = |reason: String| InvoiceError::Line { line, reason };
    let only_godown = masters.godowns.keys().next().copied();
    if !asks_allocations(masters, item) {
        return Ok(only_godown
            .map(|godown| GodownAllocation {
                godown,
                batch: None,
                qty: Qty(qty),
                amount,
            })
            .into_iter()
            .collect());
    }
    let typed: Vec<&AllocRow> = row.allocations.iter().filter(|r| !r.is_blank()).collect();
    let Some(sum) = allocated_qty(masters, item, &row.allocations).map_err(&bad)? else {
        let what = if asks_godowns(masters) {
            "choose a godown"
        } else {
            "choose a batch"
        };
        return Err(bad(format!(
            "{what}: press Enter on the item to open Stock Item Allocations"
        )));
    };
    let what = if item.batches_enabled {
        "allocated"
    } else {
        "godown"
    };
    if sum != qty {
        return Err(bad(format!(
            "the {what} quantities add up to {sum} but the line quantity is {qty}"
        )));
    }
    if typed.len() > 1 && row.billed(qty).is_ok_and(|b| b.is_some()) {
        return Err(bad(
            "the quantity billed from each allocation is not known when the billed quantity is not the actual one; enter one line per allocation"
                .to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(typed.len());
    for alloc in &typed {
        let godown = if asks_godowns(masters) {
            alloc.godown
        } else {
            only_godown
        }
        .ok_or_else(|| bad("choose a godown".to_owned()))?;
        let batch = if item.batches_enabled {
            Some(row_batch(masters, planned, item, alloc).map_err(&bad)?)
        } else {
            None
        };
        let part = parse_decimal(&alloc.qty_text).map_err(&bad)?;
        let part_amount = if typed.len() == 1 {
            amount
        } else {
            split_amount(row, part, rate, discount).map_err(|e| match e {
                Split::Typed => bad(
                    "a typed line amount cannot be split across allocations; clear it, or enter one line per allocation"
                        .to_owned(),
                ),
                Split::Fraction => bad(format!(
                    "{part} x the rate gives a fraction of a paisa in one allocation; enter one line per allocation with its own amount"
                )),
                Split::Money(m) => InvoiceError::Money(m),
            })?
        };
        out.push(GodownAllocation {
            godown,
            batch,
            qty: Qty(part),
            amount: part_amount,
        });
    }
    check_total(&out, amount, what).map_err(|e| match e {
        Total::Money(m) => InvoiceError::Money(m),
        Total::Differs(reason) => bad(reason),
    })?;
    Ok(out)
}

/// Why the allocations' amounts do not make the line amount.
enum Total {
    /// Arithmetic overflow.
    Money(MoneyError),
    /// They add up to another amount; the text says which.
    Differs(String),
}

/// The allocations' amounts add up to the line amount `amount`.
fn check_total(out: &[GodownAllocation], amount: Paise, what: &str) -> Result<(), Total> {
    let mut total = Paise::ZERO;
    for a in out {
        total = total.checked_add(a.amount).map_err(Total::Money)?;
    }
    if total == amount {
        Ok(())
    } else {
        Err(Total::Differs(format!(
            "the {what} amounts add up to {} paise but the line amount is {} paise",
            total.get(),
            amount.get()
        )))
    }
}

/// Why one allocation's share of the line amount cannot be worked out.
enum Split {
    /// The line amount was typed by hand.
    Typed,
    /// The share is not whole paise.
    Fraction,
    /// Arithmetic overflow.
    Money(MoneyError),
}

/// One allocation's share: its quantity x the rate less the discount, in whole paise.
fn split_amount(
    row: &InvoiceRow,
    part: Decimal,
    rate: Decimal,
    discount: Decimal,
) -> Result<Paise, Split> {
    if !row.amount_text.trim().is_empty() {
        return Err(Split::Typed);
    }
    let exact = Decimal::ONE_HUNDRED
        .checked_sub(discount)
        .and_then(|factor| part.checked_mul(rate)?.checked_mul(factor))
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
        .ok_or(Split::Money(MoneyError::Overflow))?;
    if exact.normalize().scale() > 2 {
        return Err(Split::Fraction);
    }
    round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise).map_err(Split::Money)
}
