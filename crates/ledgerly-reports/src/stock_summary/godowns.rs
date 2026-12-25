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
//! The release 6.5 Godown Summary page
//! (<https://help.tallysolutions.com/docs/te9rel65/Creating_Masters/Inventory_Info/godown-summary.htm>,
//! read 2026-11-30) shows the godowns "as per the hierarchy created": a parent godown's line
//! summarises the stock of the godowns under it, and Shift+Enter shows the next level.
//!
//! # What Ledgerly computes
//!
//! * Godowns nest as their masters do (round s27): a godown with no parent is a top row (depth
//!   0), and each sub-godown is listed under its parent one level down. A godown is shown when it
//!   or a godown under it has an item with stock or movement up to the period end, in godown
//!   order. A godown's row sums the items of its whole hierarchy (its own and its sub-godowns').
//!   Under it (detailed view) come one row per item held in the godown itself, then its
//!   sub-godowns. A hierarchy that loops is an error. Each item row carries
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
//! * An item that cannot be valued ([`godown_summary_by_item`], round s111) keeps its quantities;
//!   its value cells give the reason, and so does the row of every godown that holds it or is above
//!   one that does, and every total that would include it. The other godowns' figures are shown.
//! * Parameters as in the stock summary; [`Detail::Condensed`] shows the godown rows alone.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Decimal, GodownId, Outcome, Qty, StockItemId, UnitId};
use ledgerly_model::Books;
use ledgerly_stock::StockValuation;

use super::{GodownPart, RefusedValuation, Vals, collect, column_headers, total_cell, totals};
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
    godown_summary_by_item(books, params, valuations, &[])
}

/// [`godown_summary`] where the items in `refused` have no value, as in
/// [`super::stock_summary_by_item`]: they keep their quantities, and each value, godown row and
/// total that would include one of them says why it is not shown.
///
/// # Errors
/// As [`godown_summary`] and [`super::stock_summary_by_item`].
pub fn godown_summary_by_item(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
    refused: &[RefusedValuation],
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::GodownSummary {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the godown summary engine only runs the godown summary".to_owned(),
        });
    }
    let collected = match collect(books, params, valuations, refused, Detail::Detailed)? {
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
    let tree = Hierarchy::new(books, &by_godown)?;
    let mut rows = Vec::new();
    for root in tree.roots() {
        tree.emit(books, params.detail, &by_godown, root, 0, &mut rows)?;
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

/// The godowns shown and how they nest: every godown with stock or movement and each godown
/// above one (a parent heads its sub-godowns even with no stock of its own).
struct Hierarchy {
    /// The godowns shown under each shown godown, in godown order.
    children: BTreeMap<GodownId, Vec<GodownId>>,
    /// The shown godowns with no shown parent, in godown order.
    roots: Vec<GodownId>,
}

impl Hierarchy {
    fn new(
        books: &Books,
        by_godown: &BTreeMap<GodownId, Vec<(StockItemId, GodownPart)>>,
    ) -> Result<Self, ReportError> {
        let mut shown: BTreeSet<GodownId> = BTreeSet::new();
        for godown in by_godown.keys() {
            let mut at = Some(*godown);
            let mut seen = BTreeSet::new();
            while let Some(id) = at {
                if !seen.insert(id) {
                    return Err(ReportError::Invalid {
                        field: "godown".to_owned(),
                        reason: format!(
                            "godown {} is under itself, so the hierarchy has no top",
                            id.0
                        ),
                    });
                }
                shown.insert(id);
                at = godown_of(books, id)?.parent;
            }
        }
        let mut children: BTreeMap<GodownId, Vec<GodownId>> = BTreeMap::new();
        let mut roots = Vec::new();
        for id in &shown {
            match godown_of(books, *id)?.parent {
                Some(parent) => children.entry(parent).or_default().push(*id),
                None => roots.push(*id),
            }
        }
        Ok(Self { children, roots })
    }

    fn roots(&self) -> Vec<GodownId> {
        self.roots.clone()
    }

    /// The parts held in `godown` and in every godown under it.
    fn subtree_parts<'a>(
        &self,
        by_godown: &'a BTreeMap<GodownId, Vec<(StockItemId, GodownPart)>>,
        godown: GodownId,
        out: &mut Vec<&'a (StockItemId, GodownPart)>,
    ) {
        if let Some(own) = by_godown.get(&godown) {
            out.extend(own.iter());
        }
        for child in self.children.get(&godown).into_iter().flatten() {
            self.subtree_parts(by_godown, *child, out);
        }
    }

    /// Pushes `godown`'s row at `depth` (its hierarchy summed), its own items under it when the
    /// report is detailed, then its sub-godowns one level down.
    fn emit(
        &self,
        books: &Books,
        detail: Detail,
        by_godown: &BTreeMap<GodownId, Vec<(StockItemId, GodownPart)>>,
        godown: GodownId,
        depth: u8,
        rows: &mut Vec<ReportRow>,
    ) -> Result<(), ReportError> {
        let below = depth.checked_add(1).ok_or_else(|| ReportError::Invalid {
            field: "godown".to_owned(),
            reason: "the godown hierarchy is deeper than the report can show".to_owned(),
        })?;
        let mut parts = Vec::new();
        self.subtree_parts(by_godown, godown, &mut parts);
        rows.push(ReportRow {
            key: None,
            label: godown_of(books, godown)?.name.clone(),
            depth,
            kind: RowKind::Group,
            cells: godown_cells(books, &parts)?,
        });
        if detail == Detail::Detailed {
            for (item, part) in by_godown.get(&godown).into_iter().flatten() {
                let label = books
                    .masters
                    .stock_items
                    .get(item)
                    .map(|i| i.name.clone())
                    .ok_or_else(|| ReportError::NotFound {
                        what: format!("stock item {}", item.0),
                    })?;
                rows.push(ReportRow {
                    label,
                    depth: below,
                    ..part.row.clone()
                });
            }
        }
        for child in self.children.get(&godown).into_iter().flatten() {
            self.emit(books, detail, by_godown, *child, below, rows)?;
        }
        Ok(())
    }
}

fn godown_of(books: &Books, id: GodownId) -> Result<&ledgerly_model::Godown, ReportError> {
    books
        .masters
        .godowns
        .get(&id)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("godown {}", id.0),
        })
}

/// The cells of a godown row: summed quantities when its items share one unit, summed values.
fn godown_cells(
    books: &Books,
    parts: &[&(StockItemId, GodownPart)],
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
