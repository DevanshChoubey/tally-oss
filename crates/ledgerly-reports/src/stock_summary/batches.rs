//! Batch summary (round s25): the stock summary's figures of the items kept in batches, batch by
//! batch.
//!
//! # What the accounting product documents (read 2026-11-29)
//!
//! An item set to "Maintain in batches" has each inward and outward line allocated to batches
//! (<https://help.tallysolutions.com/batches-setup/>). The Batch Summary
//! (<https://help.tallysolutions.com/batch-summary/>) shows each batch's inward and outward
//! quantities and its closing quantity, with rate and value per batch; options add the
//! manufacturing and expiry dates.
//!
//! # What Ledgerly computes
//!
//! * One row per item kept in batches that has stock or movement up to the period end (depth 0),
//!   with the stock summary's nine figures for the item, and under it one row per batch (depth 1)
//!   in batch order, labelled with the batch name; stock with no batch is labelled "No batch".
//! * A batch row's quantities are the movements allocated to that batch (opening, inwards,
//!   outwards, closing), and its inwards value the voucher values of its receiving movements. A
//!   batch that received a stock journal transfer from another batch has no inwards value, as a
//!   godown that received one has none; goods that only changed godown are in neither column.
//! * Stock is valued per item (spec 6.4), not per batch: when the item is held in one batch only,
//!   the batch row repeats the item's values; otherwise its opening, outwards and closing values
//!   and its rate are `Unsupported`, because no source gives the value of one batch of an item
//!   valued at average cost or FIFO across its batches.
//! * Totals are the sum of the shown items' own values, as in the stock summary.
//! * An item that cannot be valued ([`batch_summary_by_item`], round s111) keeps its quantities;
//!   its value cells and every total that would include it give the reason.
//! * Parameters as in the stock summary; the detail setting is not used (the batches are the
//!   report).
//!
//! The product's batch summary asks for one item; this one lists every item kept in batches, so
//! it opens without a picker (DELIBERATE, design/PARITY-GAPS.md).

use ledgerly_core::{BatchId, Outcome, Unsupported};
use ledgerly_model::{Books, StockItem};
use ledgerly_stock::StockValuation;

use super::{
    Flow, ItemFlow, RefusedValuation, Val, Vals, collect, collect_flows, column_headers,
    inwards_value, row_cells, totals,
};
use crate::{
    Cell, Detail, DrillKey, Report, ReportError, ReportKind, ReportParams, ReportRow, RowKind,
};

/// Note shown under every batch summary.
const BATCH_NOTE: &str = "Stock is valued per item across its batches: an item held in more than one batch has no value of its own in each, so those values are not shown.";

/// Label of the row for stock that has no batch.
const NO_BATCH: &str = "No batch";

/// Builds the batch summary for `params.period` (module docs). `valuations` is as for
/// [`super::stock_summary`].
///
/// # Errors
/// As [`super::stock_summary`], [`ReportError::NotFound`] for a batch the books do not hold, and
/// [`ReportError::Invalid`] when `params.kind` is not the batch summary.
pub fn batch_summary(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
) -> Result<Outcome<Report>, ReportError> {
    batch_summary_by_item(books, params, valuations, &[])
}

/// [`batch_summary`] where the items in `refused` have no value, as in
/// [`super::stock_summary_by_item`]: they keep their quantities, and each value and total that
/// would include one of them says why it is not shown.
///
/// # Errors
/// As [`batch_summary`] and [`super::stock_summary_by_item`].
pub fn batch_summary_by_item(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
    refused: &[RefusedValuation],
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::BatchSummary {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the batch summary engine only runs the batch summary".to_owned(),
        });
    }
    let collected = match collect(books, params, valuations, refused, Detail::Condensed)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let flows = collect_flows(books, params)?;
    let empty = ItemFlow::default();
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    for built in collected.items {
        let Some(DrillKey::Item(id)) = built.row.key else {
            continue;
        };
        let Some(item) = books
            .masters
            .stock_items
            .get(&id)
            .filter(|i| i.batches_enabled)
        else {
            continue;
        };
        let flow = flows.get(&id).unwrap_or(&empty);
        let batch_rows = batch_rows(books, item, flow, &built.vals)?;
        rows.push(built.row);
        rows.extend(batch_rows);
        shown.push(built.vals);
    }
    let mut notes = collected.notes;
    if let Some(first) = notes.first_mut() {
        BATCH_NOTE.clone_into(first);
    }
    Ok(Outcome::Value(Report {
        title: "Batch Summary".to_owned(),
        params: params.clone(),
        columns: column_headers(),
        rows,
        totals: totals(&shown)?,
        notes,
    }))
}

/// The batch rows of one item (module docs).
fn batch_rows(
    books: &Books,
    item: &StockItem,
    flow: &ItemFlow,
    item_vals: &Vals,
) -> Result<Vec<ReportRow>, ReportError> {
    let single = flow.by_batch.len() == 1;
    let mut rows = Vec::with_capacity(flow.by_batch.len());
    for (batch, part) in &flow.by_batch {
        let label = batch_label(books, *batch)?;
        let vals = if single {
            item_vals.clone()
        } else {
            split_vals(
                item,
                &label,
                part,
                flow.has_transfer() || flow.transfer_batches.contains(batch),
                flow.unvalued(),
            )
        };
        rows.push(ReportRow {
            key: Some(DrillKey::Item(item.id)),
            label,
            depth: 1,
            kind: RowKind::Item,
            cells: row_cells(part, &vals)?,
        });
    }
    Ok(rows)
}

/// The name of a batch, or [`NO_BATCH`].
fn batch_label(books: &Books, batch: Option<BatchId>) -> Result<String, ReportError> {
    match batch {
        None => Ok(NO_BATCH.to_owned()),
        Some(id) => books
            .masters
            .batches
            .get(&id)
            .map(|b| b.name.clone())
            .ok_or_else(|| ReportError::NotFound {
                what: format!("batch {}", id.0),
            }),
    }
}

/// The values of one batch of an item held in several batches: only the inwards value is its own.
fn split_vals(
    item: &StockItem,
    batch: &str,
    part: &Flow,
    transfer: bool,
    unvalued: Option<&'static str>,
) -> Vals {
    let by_item = |which: &str| {
        Val::unsupported(
            format!(
                "batch summary: {which} value of {} in batch {batch}",
                item.name
            ),
            "stock is valued per item across its batches, so a batch has no value of its own",
        )
    };
    Vals {
        opening: by_item("opening"),
        inwards: inwards_value(&item.name, part.in_value, transfer, unvalued),
        outwards: by_item("outwards"),
        closing: by_item("closing"),
        rate: Cell::Unsupported(Unsupported {
            what: format!(
                "batch summary: closing rate of {} in batch {batch}",
                item.name
            ),
            reason:
                "stock is valued per item across its batches, so a batch has no rate of its own"
                    .to_owned(),
        }),
    }
}
