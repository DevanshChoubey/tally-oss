//! Stock journals in the import form (round s111), as [`crate::journal`] reads them: one
//! `ALLINVENTORYENTRIES.LIST` per line, `ISDEEMEDPOSITIVE` Yes on the Destination side with its amount
//! negative, No on the Source side (the sources are in that module's docs).
//!
//! A stock journal the import would refuse, or read with another value, is left out with the
//! reason: one used for manufacturing (its additional costs and cost shares have no field here), and
//! one that takes goods out of a batch the file has not brought in by then. Every other voucher
//! with inventory lines is left out as before (pending).

use std::collections::BTreeSet;

use ledgerly_core::BatchId;
use ledgerly_model::{
    BaseVoucherKind, Books, GodownAllocation, InventoryLine, JournalSide, LineRefs, Masters,
    StockItem, Voucher, VoucherMode,
};
use ledgerly_tally_xml::vouchers::{TBatchAllocation, TInventoryEntry, TQty, TRate};

use crate::file_export::{LeftOut, node};
use crate::file_export_stock::{batch_dates, item_blocker};

/// The batches the file has brought in so far: in an opening, then on a Destination line.
pub(crate) struct WrittenBatches(BTreeSet<BatchId>);

impl WrittenBatches {
    /// The batches the stock items of the file open with.
    pub(crate) fn of_openings(m: &Masters) -> Self {
        Self(
            m.stock_items
                .values()
                .filter(|i| item_blocker(m, i).is_none())
                .flat_map(|i| i.opening.iter().filter_map(|o| o.batch))
                .collect(),
        )
    }

    /// Lists each batch the file does not bring in.
    pub(crate) fn left_out(&self, m: &Masters, out: &mut Vec<LeftOut>) {
        for b in m.batches.values().filter(|b| !self.0.contains(&b.id)) {
            out.push(LeftOut {
                object: format!("batch '{}' of '{}'", b.name, m.item_name(b.item)),
                reason: "a batch goes out with the opening stock or the stock journal that brings \
                         it in, and this one is in neither"
                    .to_owned(),
            });
        }
    }
}

fn batch_of<'m>(
    m: &'m Masters,
    a: &GodownAllocation,
) -> Result<Option<&'m ledgerly_model::Batch>, String> {
    a.batch
        .map(|id| {
            m.batches
                .get(&id)
                .ok_or_else(|| "it names a batch that is not in the books".to_owned())
        })
        .transpose()
}

fn allocation(
    m: &Masters,
    a: &GodownAllocation,
    unit: &str,
    side: JournalSide,
    seen: &mut BTreeSet<BatchId>,
) -> Result<TBatchAllocation, String> {
    let godown = m
        .godowns
        .get(&a.godown)
        .ok_or("it names a godown that is not in the books")?;
    let batch = batch_of(m, a)?;
    if let Some(b) = batch {
        match side {
            JournalSide::Destination => {
                seen.insert(b.id);
            }
            JournalSide::Source if !seen.contains(&b.id) => {
                return Err(format!(
                    "it takes goods out of batch '{}', which came in by a voucher that is not \
                     exported",
                    b.name
                ));
            }
            JournalSide::Source => {}
        }
    }
    let qty = TQty {
        qty: a.qty,
        unit: unit.to_owned(),
    };
    Ok(TBatchAllocation {
        godown: Some(godown.name.clone()),
        batch: batch.map(|b| b.name.clone()),
        amount: Some(signed(a.amount, side)?),
        billed_qty: Some(qty.clone()),
        actual_qty: Some(qty),
        extra: batch
            .into_iter()
            .flat_map(batch_dates)
            .map(|(tag, date)| node(tag, &date))
            .collect(),
    })
}

/// An amount as the file has it: what comes in is negative.
fn signed(amount: ledgerly_core::Paise, side: JournalSide) -> Result<ledgerly_core::Paise, String> {
    match side {
        JournalSide::Source => Ok(amount),
        JournalSide::Destination => amount.checked_neg().map_err(|e| e.to_string()),
    }
}

fn item_of<'m>(m: &'m Masters, line: &InventoryLine) -> Result<&'m StockItem, String> {
    let item = m
        .stock_items
        .get(&line.item)
        .ok_or("it names a stock item that is not in the books")?;
    if item_blocker(m, item).is_some() {
        return Err(format!("its stock item '{}' is left out", item.name));
    }
    Ok(item)
}

fn entry(
    m: &Masters,
    line: &InventoryLine,
    seen: &mut BTreeSet<BatchId>,
) -> Result<TInventoryEntry, String> {
    let item = item_of(m, line)?;
    let side = line.refs.side.ok_or("a line of it has no side")?;
    let only_side = LineRefs {
        side: line.refs.side,
        ..LineRefs::default()
    };
    if line.refs != only_side || line.discount_percent.is_some() || line.ledger.is_some() {
        return Err(
            "a line of it has a share of the cost or another detail that the import form has no \
             field for yet"
                .to_owned(),
        );
    }
    let unit = &m
        .units
        .get(&line.unit)
        .ok_or("a unit of it is not in the books")?
        .symbol;
    let qty = TQty {
        qty: line.qty,
        unit: unit.clone(),
    };
    Ok(TInventoryEntry {
        stock_item: item.name.clone(),
        is_deemed_positive: Some(side == JournalSide::Destination),
        rate: Some(TRate {
            rate: line.rate,
            unit: unit.clone(),
        }),
        billed_qty: Some(qty.clone()),
        actual_qty: Some(qty),
        amount: Some(signed(line.amount, side)?),
        batches: line
            .godowns
            .iter()
            .map(|a| allocation(m, a, unit, side, seen))
            .collect::<Result<_, _>>()?,
        extra: Vec::new(),
    })
}

/// The inventory lines of `v` for the file, none when it has none; `batches` gains the ones it
/// brings in.
///
/// # Errors
/// Why the voucher cannot be written so that it reads back.
pub(crate) fn entries(
    books: &Books,
    v: &Voucher,
    batches: &mut WrittenBatches,
) -> Result<Vec<TInventoryEntry>, String> {
    if v.inventory_lines.is_empty() && v.mode != VoucherMode::ItemInvoice {
        return Ok(Vec::new());
    }
    let m = &books.masters;
    let journal = m
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::StockJournal);
    if !journal {
        return Err(
            "it has inventory lines, which are exported for a stock journal only yet (pending)"
                .to_owned(),
        );
    }
    if !v.rare.additional_costs.is_empty() || !v.ledger_lines.is_empty() {
        return Err(
            "it is a manufacturing journal, whose additional costs the import form has no field \
             for yet"
                .to_owned(),
        );
    }
    let mut seen = batches.0.clone();
    let out = v
        .inventory_lines
        .iter()
        .map(|line| entry(m, line, &mut seen))
        .collect::<Result<Vec<_>, _>>()?;
    batches.0 = seen;
    Ok(out)
}
