//! The stock journal as typed, and the voucher it builds (round s25).
//!
//! Each side is a list of rows: an item, its godown (asked only when the company has more than
//! one), a quantity and a rate. A row's amount is its quantity at its rate; that is arithmetic on
//! what was typed, as on the item invoice. The totals of the sides come from the model
//! ([`ledgerly_model::validate::JournalTotals`]), and the engine checks the voucher again when it
//! posts it (rule C4).
//!
//! An item kept in batches takes its batch on the row (round s27; the Stock Journal page,
//! <https://help.tallysolutions.com/docs/te9rel55/Voucher_Entry/Inventory_Vouchers/Stock_Journal_Voucher.htm>,
//! read 2026-11-30: each side's item with its godown and batch). The Source names a batch that
//! exists; the Destination may name a new batch number, created when the journal is saved
//! ([`crate::screens::batch_line`]).

use std::collections::BTreeMap;

use ledgerly_core::{
    BatchId, Date, Decimal, FinancialYear, GodownId, Paise, Qty, Rate, RoundingRule, StockItemId,
    VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::{
    Batch, GodownAllocation, InventoryLine, JournalSide, LineRefs, Masters, StockItem, Voucher,
    VoucherMode, VoucherStatus,
};

use crate::screens::batch_line;
use crate::screens::godown_spread::SpreadAlloc;
use thiserror::Error;

use crate::screens::voucher_entry::{UNASSIGNED_VOUCHER_ID, parse_entry_date};

/// One row of a side, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JournalRow {
    /// The item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the item field (the query, or the picked item's name).
    pub item_text: String,
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown field.
    pub godown_text: String,
    /// The quantity, in the item's unit.
    pub qty_text: String,
    /// The rate per unit, in rupees.
    pub rate_text: String,
    /// The existing batch, once picked; `None` with a name in `batch_text` is a new batch
    /// (round s27).
    pub batch: Option<BatchId>,
    /// The text in the batch field.
    pub batch_text: String,
    /// A new batch's manufacturing date, `dd-mm-yyyy`; empty for none.
    pub mfg_text: String,
    /// A new batch's expiry date, `dd-mm-yyyy`; empty for none.
    pub expiry_text: String,
    /// The line's further godown allocations, under the row (round s34); the row's own godown,
    /// batch and quantity are the first.
    pub more: Vec<SpreadAlloc>,
    /// The % of Cost Allocation of a co-product, by-product or scrap row on the Destination of a
    /// manufacturing journal (round s34); empty for the primary item and every other row.
    pub cost_text: String,
}

impl JournalRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.godown.is_none()
            && self.batch.is_none()
            && self.more.is_empty()
            && [
                &self.item_text,
                &self.godown_text,
                &self.qty_text,
                &self.rate_text,
                &self.batch_text,
                &self.mfg_text,
                &self.expiry_text,
                &self.cost_text,
            ]
            .iter()
            .all(|t| t.trim().is_empty())
    }
}

/// Why the typed journal does not build a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum JournalError {
    /// The date does not read as a date of the year.
    #[error("date: {0}")]
    Date(String),
    /// A row is incomplete or does not read.
    #[error("{side} line {line}: {reason}")]
    Line {
        /// The side, in words.
        side: &'static str,
        /// The line, from 1.
        line: usize,
        /// What is wrong.
        reason: String,
    },
    /// Neither side has a line.
    #[error("enter at least one item on the Source or the Destination side")]
    Empty,
    /// An additional cost row of a manufacturing journal in alteration does not read (round s34).
    #[error("{0}")]
    Additional(String),
}

/// The side's name as the screen writes it.
#[must_use]
pub fn side_label(side: JournalSide) -> &'static str {
    match side {
        JournalSide::Source => "Source (Consumption)",
        JournalSide::Destination => "Destination (Production)",
    }
}

/// A stock journal being entered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalDraft {
    /// The voucher type.
    pub type_id: VoucherTypeId,
    /// Date text, `dd-mm-yyyy`.
    pub date_text: String,
    /// The Source (Consumption) rows; the last is always blank.
    pub source: Vec<JournalRow>,
    /// The Destination (Production) rows; the last is always blank.
    pub destination: Vec<JournalRow>,
    /// The narration.
    pub narration: String,
    /// A saved manufacturing journal with a co-product, by-product or scrap line, open for
    /// alteration (round s34): the Destination's amounts and rates are the engine's, worked out
    /// again from the Source and each row's % of Cost when it is saved.
    pub worked_out: bool,
    /// The additional cost rows of such a journal (round s34, mock
    /// `stock-journal.alter-mfg-additional`): each a ledger and an amount added to the Effective
    /// Cost; the last is always blank while `worked_out`, and there are none otherwise.
    pub additional: Vec<super::manufacture::AddRow>,
}

impl JournalDraft {
    /// An empty journal of `type_id` dated `date_text`.
    #[must_use]
    pub fn new(type_id: VoucherTypeId, date_text: String) -> Self {
        Self {
            type_id,
            date_text,
            source: vec![JournalRow::default()],
            destination: vec![JournalRow::default()],
            narration: String::new(),
            worked_out: false,
            additional: Vec::new(),
        }
    }

    /// The rows of `side`.
    #[must_use]
    pub fn rows(&self, side: JournalSide) -> &[JournalRow] {
        match side {
            JournalSide::Source => &self.source,
            JournalSide::Destination => &self.destination,
        }
    }

    /// The rows of `side`, to change.
    pub fn rows_mut(&mut self, side: JournalSide) -> &mut Vec<JournalRow> {
        match side {
            JournalSide::Source => &mut self.source,
            JournalSide::Destination => &mut self.destination,
        }
    }

    /// Keeps exactly one blank row at the end of each side.
    pub fn keep_tails(&mut self) {
        for side in [JournalSide::Source, JournalSide::Destination] {
            let rows = self.rows_mut(side);
            while rows.len() > 1 && rows.iter().rev().take(2).all(JournalRow::is_blank) {
                rows.pop();
            }
            if rows.last().is_none_or(|r| !r.is_blank()) {
                rows.push(JournalRow::default());
            }
        }
        if self.worked_out {
            super::manufacture::keep_cost_tail(&mut self.additional);
        }
    }

    /// `true` when no row and no narration is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.source.iter().all(JournalRow::is_blank)
            && self.destination.iter().all(JournalRow::is_blank)
            && self.narration.trim().is_empty()
            && self
                .additional
                .iter()
                .all(super::manufacture::AddRow::is_blank)
    }

    /// What row `i` of `side` reads in its batch cell while it is not being typed in, when the
    /// row names a new batch number: "HS-02 · New Number" (mock `stock-journal.batch`). `None` for
    /// an existing batch, an empty batch, a row whose item is not kept in batches, and the Source.
    #[must_use]
    pub fn new_number_label(
        &self,
        masters: &Masters,
        side: JournalSide,
        i: usize,
    ) -> Option<String> {
        let row = self.rows(side).get(i)?;
        let item = batch_item(masters, row)?;
        let allow_new = match side {
            JournalSide::Destination => true,
            JournalSide::Source => false,
        };
        batch_line::new_number_label(masters, item, row.batch, &row.batch_text, allow_new)
    }

    /// The new batch numbers the Destination rows name, in row order, each once per item, with
    /// ids after the last batch the books hold. Saving creates them before the voucher (round
    /// s27).
    ///
    /// # Errors
    /// [`JournalError::Line`] when a new batch's date is not a date, or its expiry is before its
    /// manufacturing date.
    pub fn planned_batches(&self, masters: &Masters) -> Result<Vec<Batch>, JournalError> {
        let side = JournalSide::Destination;
        let mut out: Vec<Batch> = Vec::new();
        for (i, row) in self.rows(side).iter().enumerate() {
            let Some(item) = batch_item(masters, row) else {
                continue;
            };
            if !batch_line::is_unplanned(masters, &out, item, row.batch, &row.batch_text) {
                continue;
            }
            let bad = |reason: String| JournalError::Line {
                side: side_label(side),
                line: i.saturating_add(1),
                reason,
            };
            let id = batch_line::next_id(masters, &out).map_err(bad)?;
            let batch =
                batch_line::new_batch(item, id, &row.batch_text, &row.mfg_text, &row.expiry_text)
                    .map_err(bad)?;
            out.push(batch);
        }
        Ok(out)
    }

    /// The typed rows of both sides as inventory lines, Source first. Blank rows are skipped.
    ///
    /// # Errors
    /// [`JournalError::Line`] for the first row that does not build.
    pub fn lines(&self, masters: &Masters) -> Result<Vec<InventoryLine>, JournalError> {
        let planned = self.planned_batches(masters)?;
        let mut out = Vec::new();
        for side in [JournalSide::Source, JournalSide::Destination] {
            for (i, row) in self.rows(side).iter().enumerate() {
                if row.is_blank() {
                    continue;
                }
                let line =
                    row_line(masters, &planned, row, side, self.worked_out).map_err(|reason| {
                        JournalError::Line {
                            side: side_label(side),
                            line: i.saturating_add(1),
                            reason,
                        }
                    })?;
                out.push(line);
            }
        }
        Ok(out)
    }

    /// The voucher to post: id 0 and no number, so the API gives the next number of the series.
    ///
    /// # Errors
    /// [`JournalError`] for a bad date, a row that does not build, or no row at all.
    pub fn build(&self, masters: &Masters, fy: FinancialYear) -> Result<Voucher, JournalError> {
        let date: Date =
            parse_entry_date(&self.date_text, fy).map_err(|e| JournalError::Date(e.to_string()))?;
        let lines = self.lines(masters)?;
        if lines.is_empty() {
            return Err(JournalError::Empty);
        }
        let additional = super::manufacture::additional_costs(&self.additional)
            .map_err(JournalError::Additional)?;
        Ok(Voucher {
            id: UNASSIGNED_VOUCHER_ID,
            type_id: self.type_id,
            number: None,
            series: None,
            date,
            supply_date: None,
            payment_date: None,
            status: VoucherStatus::Regular,
            mode: VoucherMode::ItemInvoice,
            party: None,
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: self.narration.trim().to_owned().into(),
            ledger_lines: Vec::new(),
            inventory_lines: lines.into(),
            gst: None,
            tally: None,
            extra: BTreeMap::new().into(),
            price_level: None,
            forex: Vec::new().into(),
            additional_costs: additional.into(),
        })
    }
}

/// `true` when the company has more than one godown, so each row names its godown.
#[must_use]
pub fn asks_godown(masters: &Masters) -> bool {
    masters.godowns.len() > 1
}

/// Reads a plain non-negative number: digits and at most one decimal point (also the stock
/// note's, round s25).
pub(crate) fn number(label: &str, text: &str) -> Result<Decimal, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(format!("{label} is missing"));
    }
    let plain = t.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !plain || t == "." || t.matches('.').count() > 1 || t.chars().count() > 24 {
        return Err(format!(
            "{label}: '{t}' is not a plain number; use digits and one decimal point"
        ));
    }
    let mut s = t.to_owned();
    if s.starts_with('.') {
        s.insert(0, '0');
    }
    if s.ends_with('.') {
        s.push('0');
    }
    s.parse::<Decimal>()
        .map_err(|_| format!("{label}: '{t}' is not a number"))
}

/// The item of a row, or what is wrong.
fn row_item<'m>(masters: &'m Masters, row: &JournalRow) -> Result<&'m StockItem, String> {
    let Some(id) = row.item else {
        let typed = row.item_text.trim();
        return Err(if typed.is_empty() {
            "choose an item".to_owned()
        } else {
            format!("no item named \"{typed}\". Pick one from the list or create it in Masters.")
        });
    };
    masters
        .stock_items
        .get(&id)
        .ok_or_else(|| "the item is not in the masters".to_owned())
}

/// The amount of a row: its quantity at its rate, to the paisa. A product that needs more than
/// two decimals is refused rather than rounded, since no page says how a stock journal rounds.
///
/// # Errors
/// What is missing or does not read.
pub fn row_amount(masters: &Masters, row: &JournalRow) -> Result<Paise, String> {
    let item = row_item(masters, row)?;
    let unit = masters
        .units
        .get(&item.unit)
        .ok_or_else(|| format!("unit of '{}' is not in the masters", item.name))?;
    let qty = number("quantity", &row.qty_text)?;
    if qty.is_zero() {
        return Err("quantity must be more than zero".to_owned());
    }
    if qty.normalize().scale() > u32::from(unit.decimals) {
        return Err(format!(
            "unit '{}' allows {} decimal places",
            unit.symbol, unit.decimals
        ));
    }
    let rate = number("rate", &row.rate_text)?;
    let exact = qty
        .checked_mul(rate)
        .ok_or_else(|| "the amount is too large".to_owned())?;
    if exact.normalize().scale() > 2 {
        return Err("quantity times rate is not a whole number of paise".to_owned());
    }
    round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise).map_err(|e| e.to_string())
}

/// The row's item when it is kept in batches.
#[must_use]
pub(super) fn batch_item<'m>(masters: &'m Masters, row: &JournalRow) -> Option<&'m StockItem> {
    row.item
        .and_then(|id| masters.stock_items.get(&id))
        .filter(|i| i.batches_enabled)
}

/// One typed row as an inventory line on `side`.
fn row_line(
    masters: &Masters,
    planned: &[Batch],
    row: &JournalRow,
    side: JournalSide,
    worked_out: bool,
) -> Result<InventoryLine, String> {
    let item = row_item(masters, row)?;
    let qty = number("quantity", &row.qty_text)?;
    // A manufacturing journal's Destination is the engine's to work out (round s34): its rate
    // and amounts go in as zero with the row's % of Cost, and the engine fills them on saving.
    let made = worked_out && side == JournalSide::Destination;
    let (amount, rate) = if made {
        if qty.is_zero() {
            return Err("quantity must be more than zero".to_owned());
        }
        (Paise::ZERO, Decimal::ZERO)
    } else {
        (row_amount(masters, row)?, number("rate", &row.rate_text)?)
    };
    let cost_allocation = if made && !row.cost_text.trim().is_empty() {
        Some(Rate(number("% of Cost", &row.cost_text)?))
    } else {
        None
    };
    let godown = if asks_godown(masters) {
        row.godown.ok_or_else(|| {
            let typed = row.godown_text.trim();
            if typed.is_empty() {
                "choose a godown".to_owned()
            } else {
                format!("no godown named \"{typed}\"")
            }
        })?
    } else {
        *masters
            .godowns
            .keys()
            .next()
            .ok_or_else(|| "the company has no godown".to_owned())?
    };
    let batch = if item.batches_enabled {
        Some(batch_line::resolve(
            masters,
            planned,
            item,
            row.batch,
            &row.batch_text,
            side == JournalSide::Destination,
        )?)
    } else {
        None
    };
    let first = GodownAllocation {
        godown,
        batch,
        qty: Qty(qty),
        amount,
    };
    let (godowns, qty, amount) =
        crate::screens::godown_spread::spread_line(masters, item, first, &row.more, rate, false)?;
    Ok(InventoryLine {
        refs: LineRefs {
            side: Some(side),
            tracking: None,
            cost_allocation,
            ..LineRefs::default()
        },
        item: item.id,
        qty,
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: None,
        amount,
        ledger: None,
        godowns,
    })
}
