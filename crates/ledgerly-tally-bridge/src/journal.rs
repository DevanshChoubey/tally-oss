//! Stock journals from an export or a file (round s111).
//!
//! # What an export writes
//!
//! TallyPrime 7.2, 2026-10-28, the capture `stock_movement_stock_journal_inventory_shape_lab_live` of
//! github.com/ComplyEaze/bridge at `3b34a8dd` (read 2026-12-25), a transfer of 10 Kgs typed on the
//! product's own screen:
//!
//! - `ALLINVENTORYENTRIES.LIST` once per line, with `ISDEEMEDPOSITIVE` Yes for the line that brings
//!   the goods in (Destination) and No for the one that sends them out (Source), each with its godown
//!   and batch;
//! - the same lines again in `INVENTORYENTRIESIN.LIST` and `INVENTORYENTRIESOUT.LIST`, which there have
//!   no godown. They are read only when the first list is absent;
//! - on the Destination line of the transfer, no rate and no amount; the Source line has both.
//!
//! # What is worked out
//!
//! A transfer carries "the same item, quantity, and rate" on both sides
//! (<https://help.tallysolutions.com/inventory-and-manufacturing-faq/>, read 2026-11-29). So a
//! Destination line with no amount, the only one of its item, whose quantity is all that the Source
//! lines of the item send out, takes their amount. Any other line with no amount is refused.
//!
//! An additional cost (a ledger line, or an `ADDLAMOUNT` on an item) is refused: the books work the
//! cost of what is made out of it, and the export's own split was not seen. So is a line in
//! `INVENTORYENTRIESIN.LIST` or `INVENTORYENTRIESOUT.LIST` with no godown when the company has several.

use ledgerly_core::{Decimal, Paise, Rate};
use ledgerly_model::{JournalSide, Masters};
use ledgerly_tally_xml::vouchers::{TInventoryEntry, TQty, TRate, TVoucher, inventory_entry_of};

use crate::alt_unit::says_nothing;
use crate::mapping::MapError;
use crate::quantity::{exact_div, read_qty};
use crate::stock::{
    VoucherStock, Way, inventory_line, is_blank, item_named, read as read_error, same, unknown,
    unsupported,
};

/// The Destination lines of a stock journal, a second time.
const IN_LIST: &str = "INVENTORYENTRIESIN.LIST";
/// The Source lines, a second time.
const OUT_LIST: &str = "INVENTORYENTRIESOUT.LIST";

/// Whether `tag` is one of the two lists only a stock journal has.
pub(crate) fn is_side_list(tag: &str) -> bool {
    tag == IN_LIST || tag == OUT_LIST
}

type Line = (JournalSide, TInventoryEntry);

fn side_of(flag: bool) -> JournalSide {
    if flag {
        JournalSide::Destination
    } else {
        JournalSide::Source
    }
}

/// The lines with their sides, in the export's order.
fn lines_of(label: &str, v: &TVoucher, m: &Masters) -> Result<Vec<Line>, MapError> {
    if !v.inventory_entries.is_empty() {
        return v
            .inventory_entries
            .iter()
            .map(|e| {
                e.is_deemed_positive
                    .map(|flag| (side_of(flag), e.clone()))
                    .ok_or_else(|| {
                        unsupported(
                            format!(
                                "{label}: the line of '{}' has no ISDEEMEDPOSITIVE",
                                e.stock_item
                            ),
                            "which side of the stock journal it is on is not guessed",
                        )
                    })
            })
            .collect();
    }
    let mut out = Vec::new();
    for node in v.extra.iter().filter(|n| is_side_list(&n.name)) {
        let entry = inventory_entry_of(node).map_err(|e| read_error(label, &e))?;
        let side = side_of(node.name == IN_LIST);
        if entry.is_deemed_positive.is_some_and(|f| side_of(f) != side) {
            return Err(unsupported(
                format!(
                    "{label}: the line of '{}' is in <{}> with ISDEEMEDPOSITIVE against it",
                    entry.stock_item, node.name
                ),
                "which side of the stock journal it is on is not guessed",
            ));
        }
        let no_godown =
            entry.batches.is_empty() || entry.batches.iter().any(|b| b.godown.is_none());
        if no_godown && m.godowns.len() > 1 {
            return Err(unsupported(
                format!(
                    "{label}: the line of '{}' names no godown",
                    entry.stock_item
                ),
                "the company has several godowns and the goods are not placed in one by guess",
            ));
        }
        out.push((side, entry));
    }
    Ok(out)
}

/// The quantity of `entry` in its item's own unit.
fn base_qty(label: &str, entry: &TInventoryEntry, m: &Masters) -> Result<Decimal, MapError> {
    let item = item_named(m, &entry.stock_item)
        .ok_or_else(|| unknown(label, "stock item", &entry.stock_item))?;
    let written: &TQty = entry
        .billed_qty
        .as_ref()
        .or(entry.actual_qty.as_ref())
        .ok_or_else(|| {
            unsupported(
                format!("{label}: stock item '{}' has no quantity", entry.stock_item),
                "the quantity is not guessed",
            )
        })?;
    read_qty(written, item, m).map(|q| q.base).map_err(|why| {
        unsupported(
            format!("{label}: stock item '{}': {why}", entry.stock_item),
            "a quantity is converted only when the result is exact",
        )
    })
}

/// The rate and amount of Destination line `at`, which has none, from the Source lines of its item
/// (see the module docs).
fn from_the_source(
    label: &str,
    lines: &[Line],
    at: &TInventoryEntry,
    m: &Masters,
) -> Result<(TRate, Paise), MapError> {
    let refuse = |why: &str| {
        unsupported(
            format!(
                "{label}: the Destination line of '{}' has no amount",
                at.stock_item
            ),
            why,
        )
    };
    let of_item = |side: JournalSide| {
        lines
            .iter()
            .filter(move |(s, e)| *s == side && same(&e.stock_item, &at.stock_item))
            .map(|(_, e)| e)
    };
    if of_item(JournalSide::Destination).count() != 1 {
        return Err(refuse(
            "the item arrives in several lines, and what each is worth is not guessed",
        ));
    }
    let qty = base_qty(label, at, m)?;
    let mut sent = Decimal::ZERO;
    let mut amount = Paise::ZERO;
    for source in of_item(JournalSide::Source) {
        sent = sent
            .checked_add(base_qty(label, source, m)?)
            .ok_or_else(|| refuse("the quantities are too large"))?;
        let worth = source
            .amount
            .ok_or_else(|| refuse("the Source line of the item has none either"))?;
        amount = amount
            .checked_add(worth)
            .map_err(|e| refuse(&e.to_string()))?;
    }
    if sent != qty || qty.is_zero() {
        return Err(refuse(
            "it is not a transfer of the whole quantity the Source lines send out, so its value is \
             not known",
        ));
    }
    let rate = exact_div(Decimal::new(amount.get(), 2), qty).ok_or_else(|| {
        refuse("its amount is not an exact rate for its quantity, and a rate is not rounded")
    })?;
    let amount = amount.checked_neg().map_err(|e| refuse(&e.to_string()))?;
    // The rate is per the item's own unit, whichever unit the quantity is written in.
    let own = item_named(m, &at.stock_item).and_then(|i| m.units.get(&i.unit));
    let rate = TRate {
        rate: Rate(rate),
        unit: own.map_or_else(String::new, |u| u.symbol.clone()),
    };
    Ok((rate, amount))
}

/// Refuses what a stock journal has beyond its lines and the books would lose.
fn refuse_costs(label: &str, v: &TVoucher, lines: &[Line]) -> Result<(), MapError> {
    let added = |e: &TInventoryEntry| {
        e.extra.iter().any(|n| {
            n.name == "ADDLAMOUNT"
                && !says_nothing(&n.text)
                && n.text.trim().chars().any(|c| ('1'..='9').contains(&c))
        })
    };
    if !v.ledger_entries.is_empty() || lines.iter().any(|(_, e)| added(e)) {
        return Err(unsupported(
            format!("{label} has an additional cost"),
            "the additional cost of a stock journal is not imported yet (pending)",
        ));
    }
    Ok(())
}

/// Reads the lines of stock journal `v` into `out`.
///
/// # Errors
/// [`MapError`] for a line whose side, godown, quantity, rate or amount is not known, and for an
/// additional cost.
pub(crate) fn read(
    label: &str,
    v: &TVoucher,
    m: &Masters,
    first_batch: u64,
    out: &mut VoucherStock,
) -> Result<(), MapError> {
    let lines = lines_of(label, v, m)?;
    refuse_costs(label, v, &lines)?;
    let mut next_batch = first_batch;
    for (side, entry) in &lines {
        let mut entry = entry.clone();
        let way = match side {
            JournalSide::Source => Way::Out,
            JournalSide::Destination => Way::In,
        };
        if way == Way::In && entry.amount.is_none() {
            let (rate, amount) = from_the_source(label, &lines, &entry, m)?;
            entry.rate = Some(rate);
            entry.amount = Some(amount);
        }
        let of_places = entry.batches.iter().flat_map(|b| &b.extra);
        let numbers = of_places.filter(|n| n.name == crate::tracked::TAG);
        for node in entry.extra.iter().chain(numbers).filter(|n| !is_blank(n)) {
            out.dropped.push(format!(
                "<{}> on stock item '{}' is not imported",
                node.name, entry.stock_item
            ));
        }
        let mut line = inventory_line(label, &entry, way, None, m, out, &mut next_batch)?;
        line.refs.side = Some(*side);
        out.inventory.push(line);
    }
    Ok(())
}
