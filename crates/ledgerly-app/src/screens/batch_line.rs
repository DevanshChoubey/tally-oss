//! The batch of one row of a note or a stock journal (round s27): the rules the screens share.
//!
//! Sources, read 2026-11-30: sales with batches (<https://help.tallysolutions.com/sales-with-batches/>)
//! and purchase with batches (<https://help.tallysolutions.com/purchase-with-batches/>): "Select an
//! active Batch or create a New Number", with the manufacturing and expiry dates when the item
//! tracks them. Goods going out leave a batch that exists; only goods coming in may name a new
//! batch number, which is created when the voucher is saved. An existing batch's dates are its
//! master's, shown and not typed here.

use ledgerly_core::BatchId;
use ledgerly_model::{Batch, Masters, StockItem};

use crate::screens::item_invoice::{BatchHit, parse_full_date, search_batches};

/// One entry of the batch list: an existing batch, or a New Number with the typed name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchChoice {
    /// What the list shows.
    pub label: String,
    /// The existing batch; `None` for a New Number.
    pub id: Option<BatchId>,
    /// The batch's name, or the new number.
    pub name: String,
}

/// The existing batch of `item` a row names: the one picked, or the one of the typed name
/// (case-insensitive).
#[must_use]
pub fn existing<'m>(
    masters: &'m Masters,
    item: &StockItem,
    picked: Option<BatchId>,
    typed: &str,
) -> Option<&'m Batch> {
    if let Some(b) = picked
        .and_then(|id| masters.batches.get(&id))
        .filter(|b| b.item == item.id)
    {
        return Some(b);
    }
    let name = typed.trim();
    if name.is_empty() {
        return None;
    }
    masters
        .batches
        .values()
        .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
}

/// The batch list for `item` filtered by `typed`: the item's batches whose name contains it
/// (names starting with it first), each with its Mfg date from the master, then New Number with
/// the typed name when `allow_new` holds and something is typed.
#[must_use]
pub fn choices(
    masters: &Masters,
    item: &StockItem,
    typed: &str,
    allow_new: bool,
) -> Vec<BatchChoice> {
    let typed = typed.trim();
    let mut out = Vec::new();
    for hit in search_batches(masters, item, typed) {
        match hit {
            BatchHit::Existing(id, name) => {
                let mfg = masters
                    .batches
                    .get(&id)
                    .and_then(|b| b.mfg)
                    .map_or_else(String::new, |d| {
                        format!("   \u{b7} mfg {}", crate::ui::format::date(d))
                    });
                out.push(BatchChoice {
                    label: format!("{name}{mfg}"),
                    id: Some(id),
                    name,
                });
            }
            BatchHit::NewNumber => {
                if allow_new && !typed.is_empty() {
                    out.push(BatchChoice {
                        label: format!("{typed}   \u{b7} New Number"),
                        id: None,
                        name: typed.to_owned(),
                    });
                }
            }
        }
    }
    out
}

/// What a batch cell reads while it is not being typed in, when the row names a new batch
/// number: the number with " · New Number" (mocks `stock-note.batch-new` and
/// `stock-journal.batch`), so the line says the batch is created when the voucher is saved.
/// `None` when nothing is typed, when the row names a batch the books hold, and when the row may
/// not name a new number (`allow_new` false: goods going out).
#[must_use]
pub fn new_number_label(
    masters: &Masters,
    item: &StockItem,
    picked: Option<BatchId>,
    typed: &str,
    allow_new: bool,
) -> Option<String> {
    let name = typed.trim();
    if !allow_new || name.is_empty() || existing(masters, item, picked, typed).is_some() {
        return None;
    }
    Some(format!("{name} \u{b7} {}", crate::i18n::lit("New Number")))
}

/// The reason shown when nothing in the list fits what is typed.
#[must_use]
pub fn no_choice(typed: &str) -> String {
    let typed = typed.trim();
    if typed.is_empty() {
        crate::i18n::lit("Choose a batch.")
    } else {
        format!("No batch named \"{typed}\". Pick one from the list.")
    }
}

/// A new batch `name` of `item` with id `id` and the dates typed for it (only those the item
/// tracks).
///
/// # Errors
/// A date that does not read, or an expiry before the manufacturing date.
pub fn new_batch(
    item: &StockItem,
    id: BatchId,
    name: &str,
    mfg_text: &str,
    expiry_text: &str,
) -> Result<Batch, String> {
    let mfg = if item.track_mfg_date {
        parse_full_date(mfg_text).map_err(|e| format!("Mfg date: {e}"))?
    } else {
        None
    };
    let expiry = if item.use_expiry_dates {
        crate::screens::batch_expiry::expiry_date(mfg_text, expiry_text)
            .map_err(|e| format!("Expiry date: {e}"))?
    } else {
        None
    };
    if let (Some(m), Some(e)) = (mfg, expiry)
        && e < m
    {
        return Err(format!(
            "batch {name}: the expiry date is before the manufacturing date"
        ));
    }
    Ok(Batch {
        id,
        item: item.id,
        name: name.trim().to_owned(),
        mfg,
        expiry,
    })
}

/// The batch of a row of `item`: an existing batch, or (when `allow_new`) the planned new batch
/// of the typed name.
///
/// # Errors
/// No batch typed, or no batch of that name.
pub fn resolve(
    masters: &Masters,
    planned: &[Batch],
    item: &StockItem,
    picked: Option<BatchId>,
    typed: &str,
    allow_new: bool,
) -> Result<BatchId, String> {
    if let Some(b) = existing(masters, item, picked, typed) {
        return Ok(b.id);
    }
    let name = typed.trim();
    if name.is_empty() {
        return Err("choose a batch".to_owned());
    }
    if allow_new
        && let Some(b) = planned
            .iter()
            .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
    {
        return Ok(b.id);
    }
    Err(format!("no batch named \"{name}\" of '{}'", item.name))
}

/// `true` when a row of `item` naming `typed` (picked `picked`) is a new batch still to plan:
/// something typed, no existing batch of that name, and none already in `planned`.
#[must_use]
pub fn is_unplanned(
    masters: &Masters,
    planned: &[Batch],
    item: &StockItem,
    picked: Option<BatchId>,
    typed: &str,
) -> bool {
    let name = typed.trim();
    !name.is_empty()
        && existing(masters, item, picked, typed).is_none()
        && !planned
            .iter()
            .any(|b| b.item == item.id && b.name.eq_ignore_ascii_case(name))
}

/// The id after the last batch the books hold, and after `planned`.
///
/// # Errors
/// The ids run out.
pub fn next_id(masters: &Masters, planned: &[Batch]) -> Result<BatchId, String> {
    let last = planned
        .iter()
        .map(|b| b.id.0)
        .chain(masters.batches.keys().next_back().map(|b| b.0))
        .max()
        .unwrap_or(0);
    last.checked_add(1)
        .map(BatchId)
        .ok_or_else(|| "too many batches".to_owned())
}
