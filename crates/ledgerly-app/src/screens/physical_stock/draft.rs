//! A physical stock count as typed, and the voucher it builds (round s25).
//!
//! The head is the date; each row is an item, its godown (asked only when the company has more
//! than one) and the quantity counted. The voucher carries the counted quantity and nothing else:
//! the store values a shortage at the item's costing method and ignores a count's rate and amount
//! (`ledgerly-store` `stock_load`), so the screen asks for neither and sends zero.
//!
//! An item kept in batches is counted batch by batch (round s27; the physical stock page,
//! <https://help.tallysolutions.com/physical-stock/>, read 2026-11-30: "its godown and batch"):
//! each row names one batch that exists, since a count is of stock the books hold.

use crate::screens::godown_spread::SpreadAlloc;
use std::collections::BTreeMap;

use ledgerly_core::{
    BatchId, Date, FinancialYear, GodownId, Paise, Qty, Rate, StockItemId, VoucherTypeId,
};
use ledgerly_model::{
    GodownAllocation, InventoryLine, LineRefs, Masters, StockItem, Voucher, VoucherMode,
    VoucherStatus,
};
use thiserror::Error;

use crate::screens::stock_journal::{asks_godown, number};
use crate::screens::voucher_entry::{UNASSIGNED_VOUCHER_ID, parse_entry_date};

/// One row, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountRow {
    /// The item, once picked.
    pub item: Option<StockItemId>,
    /// The text in the item field.
    pub item_text: String,
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown field.
    pub godown_text: String,
    /// The quantity counted, in the item's unit.
    pub counted_text: String,
    /// The batch, once picked (an item kept in batches; round s27).
    pub batch: Option<BatchId>,
    /// The text in the batch field.
    pub batch_text: String,
    /// The line's further godown allocations, under the row (round s34); the row's own godown,
    /// batch and count are the first.
    pub more: Vec<SpreadAlloc>,
}

impl CountRow {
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
                &self.counted_text,
                &self.batch_text,
            ]
            .iter()
            .all(|t| t.trim().is_empty())
    }

    /// The item of the row, or what is wrong.
    ///
    /// # Errors
    /// No item picked.
    pub fn stock_item<'m>(&self, masters: &'m Masters) -> Result<&'m StockItem, String> {
        let Some(item) = self.item.and_then(|id| masters.stock_items.get(&id)) else {
            let typed = self.item_text.trim();
            return Err(if typed.is_empty() {
                "choose an item".to_owned()
            } else {
                format!(
                    "no item named \"{typed}\". Pick one from the list or create it in Masters."
                )
            });
        };
        Ok(item)
    }

    /// The batch the row counts: `None` for an item not kept in batches; else the batch picked,
    /// or the item's batch of the typed name (case-insensitive).
    ///
    /// # Errors
    /// No batch typed, or no batch of the item by that name.
    pub fn batch_of(&self, masters: &Masters, item: &StockItem) -> Result<Option<BatchId>, String> {
        if !item.batches_enabled {
            return Ok(None);
        }
        if let Some(id) = self
            .batch
            .filter(|id| masters.batches.get(id).is_some_and(|b| b.item == item.id))
        {
            return Ok(Some(id));
        }
        let name = self.batch_text.trim();
        if name.is_empty() {
            return Err("choose a batch".to_owned());
        }
        masters
            .batches
            .values()
            .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
            .map(|b| Some(b.id))
            .ok_or_else(|| format!("no batch named \"{name}\" of '{}'", item.name))
    }

    /// The godown the row counts: the one picked, or the company's only godown.
    ///
    /// # Errors
    /// No godown picked in a company with more than one, or a company with none.
    pub fn godown_of(&self, masters: &Masters) -> Result<GodownId, String> {
        if asks_godown(masters) {
            return self.godown.ok_or_else(|| {
                let typed = self.godown_text.trim();
                if typed.is_empty() {
                    "choose a godown".to_owned()
                } else {
                    format!("no godown named \"{typed}\"")
                }
            });
        }
        masters
            .godowns
            .keys()
            .next()
            .copied()
            .ok_or_else(|| "the company has no godown".to_owned())
    }
}

/// Why the typed count does not build a voucher.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CountError {
    /// The date does not read as a date of the year.
    #[error("date: {0}")]
    Date(String),
    /// A row is incomplete or does not read.
    #[error("line {line}: {reason}")]
    Line {
        /// The line, from 1.
        line: usize,
        /// What is wrong.
        reason: String,
    },
    /// No row is typed.
    #[error("enter at least one item")]
    Empty,
}

/// A physical stock voucher being entered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountDraft {
    /// The voucher type.
    pub type_id: VoucherTypeId,
    /// Date text, `dd-mm-yyyy`.
    pub date_text: String,
    /// The rows; the last is always blank.
    pub rows: Vec<CountRow>,
    /// The narration.
    pub narration: String,
}

impl CountDraft {
    /// An empty count of voucher type `type_id` dated `date_text`.
    #[must_use]
    pub fn new(type_id: VoucherTypeId, date_text: String) -> Self {
        Self {
            type_id,
            date_text,
            rows: vec![CountRow::default()],
            narration: String::new(),
        }
    }

    /// Keeps exactly one blank row at the end.
    pub fn keep_tail(&mut self) {
        while self.rows.len() > 1 && self.rows.iter().rev().take(2).all(CountRow::is_blank) {
            self.rows.pop();
        }
        if self.rows.last().is_none_or(|r| !r.is_blank()) {
            self.rows.push(CountRow::default());
        }
    }

    /// `true` when nothing is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.rows.iter().all(CountRow::is_blank) && self.narration.trim().is_empty()
    }

    /// The voucher to post: id 0 and no number, so the API gives the next number of the series.
    ///
    /// # Errors
    /// [`CountError`] for a bad date, a row that does not build, or no row at all.
    pub fn build(&self, masters: &Masters, fy: FinancialYear) -> Result<Voucher, CountError> {
        let date: Date =
            parse_entry_date(&self.date_text, fy).map_err(|e| CountError::Date(e.to_string()))?;
        let mut lines = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if row.is_blank() {
                continue;
            }
            let line = row_line(masters, row).map_err(|reason| CountError::Line {
                line: i.saturating_add(1),
                reason,
            })?;
            lines.push(line);
        }
        if lines.is_empty() {
            return Err(CountError::Empty);
        }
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
            additional_costs: Vec::new().into(),
        })
    }
}

/// One typed row as an inventory line of the counted quantity.
fn row_line(masters: &Masters, row: &CountRow) -> Result<InventoryLine, String> {
    let item = row.stock_item(masters)?;
    let godown = row.godown_of(masters)?;
    let batch = row.batch_of(masters, item)?;
    let counted = Qty(number("counted quantity", &row.counted_text)?);
    let first = GodownAllocation {
        godown,
        batch,
        qty: counted,
        amount: Paise::ZERO,
    };
    // A count carries no rate: each further godown's count is at a zero rate, so no amount.
    let (godowns, counted, _) = crate::screens::godown_spread::spread_line(
        masters,
        item,
        first,
        &row.more,
        ledgerly_core::Decimal::ZERO,
        true,
    )?;
    Ok(InventoryLine {
        refs: LineRefs::default(),
        item: item.id,
        qty: counted,
        unit: item.unit,
        rate: Rate(ledgerly_core::Decimal::ZERO),
        discount_percent: None,
        amount: Paise::ZERO,
        ledger: None,
        godowns,
    })
}
