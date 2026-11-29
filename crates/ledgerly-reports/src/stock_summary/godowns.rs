//! Godown summary (round s25): the stock summary's figures arranged by godown.
//!
//! # What the accounting product documents (read 2026-11-29)
//!
//! The Godown Summary (<https://help.tallysolutions.com/godown-summary-tally/> and
//! <https://help.tallysolutions.com/godowns/>) shows, per godown, the opening and closing balance
//! and the inward and outward movement of the stock items in it. Its detailed view consolidates
//! quantity, rate and value only for items that share a unit of measure; with different units it
//! shows only the value. Godowns with no stock and no movement are left out unless the report is
//! configured to show them.
//!
//! # What Ledgerly computes
//!
//! * One row per godown (depth 0) that has an item with stock or movement up to the period end,
//!   in godown order, and under it (detailed view) one row per item held there (depth 1), with
//!   the nine stock summary columns. The item rows are the stock summary's godown rows
//!   ([`super::stock_summary`] with [`Detail::Detailed`]): the same quantities, and the same
//!   values, which are the item's own when it is held in that one godown and `Unsupported`
//!   otherwise (stock is valued per item across godowns; no source gives a value of an item in
//!   one of several godowns).
//! * A godown row's quantities are the sum of its items' quantities when every item there has the
//!   same unit, and empty otherwise. Its values are the sum of its items' values, provisional when
//!   any is and `Unsupported` when any is. Its rate is empty.
//! * Totals are the stock summary's totals: the sum of every item's own values (across all its
//!   godowns), so they are the same figures as the stock summary's.
//! * Parameters as in the stock summary; [`Detail::Condensed`] shows the godown rows alone.

use std::collections::BTreeMap;

use ledgerly_core::{Decimal, GodownId, Outcome, Qty, StockItemId, UnitId};
use ledgerly_model::Books;
use ledgerly_stock::StockValuation;

use super::{GodownPart, Vals, collect, column_headers, total_cell, totals};
use crate::{
    Cell, Detail, DrillKey, Report, ReportError, ReportKind, ReportParams, ReportRow, RowKind,
};

/// Note shown under every godown summary.
const GODOWN_NOTE: &str = "Stock is valued per item across godowns: an item held in more than one godown has no value of its own in each, so those values are not shown.";

/// Builds the godown summary for `params.period` (module docs). `valuations` is as for
/// [`super::stock_summary`].
///
/// # Errors
/// As [`super::stock_summary`], and [`ReportError::Invalid`] when `params.kind` is not the godown
/// summary.
pub fn godown_summary(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::GodownSummary {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the godown summary engine only runs the godown summary".to_owned(),
        });
    }
    let collected = match collect(books, params, valuations, Detail::Detailed)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut by_godown: BTreeMap<GodownId, Vec<(StockItemId, GodownPart)>> = BTreeMap::new();
    let mut shown: Vec<Vals> = Vec::new();
    for built in collected.items {
        let Some(DrillKey::Item(item)) = built.row.key else {
            continue;
        };
        shown.push(built.vals);
        for part in built.godown_rows {
            by_godown.entry(part.godown).or_default().push((item, part));
        }
    }
    let mut rows = Vec::new();
    for (godown, parts) in by_godown {
        let name = books
            .masters
            .godowns
            .get(&godown)
            .map(|g| g.name.clone())
            .ok_or_else(|| ReportError::NotFound {
                what: format!("godown {}", godown.0),
            })?;
        rows.push(ReportRow {
            key: None,
            label: name,
            depth: 0,
            kind: RowKind::Group,
            cells: godown_cells(books, &parts)?,
        });
        for (item, part) in parts {
            let label = books
                .masters
                .stock_items
                .get(&item)
                .map(|i| i.name.clone())
                .ok_or_else(|| ReportError::NotFound {
                    what: format!("stock item {}", item.0),
                })?;
            if params.detail == Detail::Detailed {
                rows.push(ReportRow { label, ..part.row });
            }
        }
    }
    let mut notes = collected.notes;
    if let Some(first) = notes.first_mut() {
        GODOWN_NOTE.clone_into(first);
    }
    Ok(Outcome::Value(Report {
        title: "Godown Summary".to_owned(),
        params: params.clone(),
        columns: column_headers(),
        rows,
        totals: totals(&shown)?,
        notes,
    }))
}

/// The cells of a godown row: summed quantities when its items share one unit, summed values.
fn godown_cells(
    books: &Books,
    parts: &[(StockItemId, GodownPart)],
) -> Result<Vec<Cell>, ReportError> {
    let units: Vec<Option<UnitId>> = parts
        .iter()
        .map(|(item, _)| books.masters.stock_items.get(item).map(|i| i.unit))
        .collect();
    let one_unit = units
        .first()
        .is_some_and(|first| first.is_some() && units.iter().all(|u| u == first));
    let qty_column = |index: usize| -> Result<Cell, ReportError> {
        if !one_unit {
            return Ok(Cell::Empty);
        }
        let mut sum = Decimal::ZERO;
        for (_, part) in parts {
            let Some(Cell::Qty(q)) = part.row.cells.get(index) else {
                return Ok(Cell::Empty);
            };
            sum = sum.checked_add(q.0).ok_or_else(|| ReportError::Invalid {
                field: "quantity".to_owned(),
                reason: "decimal overflow".to_owned(),
            })?;
        }
        Ok(Cell::Qty(Qty(sum)))
    };
    Ok(vec![
        qty_column(0)?,
        total_cell(parts.iter().map(|(_, p)| &p.vals.opening))?,
        qty_column(2)?,
        total_cell(parts.iter().map(|(_, p)| &p.vals.inwards))?,
        qty_column(4)?,
        total_cell(parts.iter().map(|(_, p)| &p.vals.outwards))?,
        qty_column(6)?,
        total_cell(parts.iter().map(|(_, p)| &p.vals.closing))?,
        Cell::Empty,
    ])
}
