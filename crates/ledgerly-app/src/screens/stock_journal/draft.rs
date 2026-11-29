//! The stock journal as typed, and the voucher it builds (round s25).
//!
//! Each side is a list of rows: an item, its godown (asked only when the company has more than
//! one), a quantity and a rate. A row's amount is its quantity at its rate; that is arithmetic on
//! what was typed, as on the item invoice. The totals of the sides come from the model
//! ([`ledgerly_model::validate::JournalTotals`]), and the engine checks the voucher again when it
//! posts it (rule C4).

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, FinancialYear, GodownId, Paise, Qty, Rate, RoundingRule, StockItemId,
    VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::{
    GodownAllocation, InventoryLine, JournalSide, LineRefs, Masters, StockItem, Voucher,
    VoucherMode, VoucherStatus,
};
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
}

impl JournalRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.godown.is_none()
            && [
                &self.item_text,
                &self.godown_text,
                &self.qty_text,
                &self.rate_text,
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
    }

    /// `true` when no row and no narration is typed.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.source.iter().all(JournalRow::is_blank)
            && self.destination.iter().all(JournalRow::is_blank)
            && self.narration.trim().is_empty()
    }

    /// The typed rows of both sides as inventory lines, Source first. Blank rows are skipped.
    ///
    /// # Errors
    /// [`JournalError::Line`] for the first row that does not build.
    pub fn lines(&self, masters: &Masters) -> Result<Vec<InventoryLine>, JournalError> {
        let mut out = Vec::new();
        for side in [JournalSide::Source, JournalSide::Destination] {
            for (i, row) in self.rows(side).iter().enumerate() {
                if row.is_blank() {
                    continue;
                }
                let line = row_line(masters, row, side).map_err(|reason| JournalError::Line {
                    side: side_label(side),
                    line: i.saturating_add(1),
                    reason,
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
            narration: self.narration.trim().to_owned(),
            ledger_lines: Vec::new(),
            inventory_lines: lines,
            gst: None,
            tally: None,
            extra: BTreeMap::new(),
            price_level: None,
            forex: Vec::new(),
            additional_costs: Vec::new(),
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

/// One typed row as an inventory line on `side`.
fn row_line(
    masters: &Masters,
    row: &JournalRow,
    side: JournalSide,
) -> Result<InventoryLine, String> {
    let amount = row_amount(masters, row)?;
    let item = row_item(masters, row)?;
    let qty = number("quantity", &row.qty_text)?;
    let rate = number("rate", &row.rate_text)?;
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
    Ok(InventoryLine {
        refs: LineRefs {
            side: Some(side),
            tracking: None,
            ..LineRefs::default()
        },
        item: item.id,
        qty: Qty(qty),
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch: None,
            qty: Qty(qty),
            amount,
        }],
    })
}
