//! The draft a saved stock journal opens as for alteration (round s33, mock state
//! `stock-journal.alter`; the rules are in [`crate::screens::stock_alter`]).

use ledgerly_model::{JournalSide, LineRefs, Masters, Voucher};

use super::draft::{JournalDraft, JournalRow, asks_godown};
use crate::screens::stock_alter::{decimal_text, refusal};
use crate::screens::voucher_entry::format_entry_date;

/// What the refusals are for.
pub(super) const WHAT: &str = "altering this stock journal on the stock journal screen";

/// The draft of stored journal `v`, or why the screen's rows cannot hold it. The caller checks
/// that the draft builds `v` back exactly.
///
/// # Errors
/// Why the journal does not open for alteration.
pub(super) fn draft_of(v: &Voucher, masters: &Masters) -> Result<JournalDraft, String> {
    if let Some(why) = refusal(v) {
        return Err(why);
    }
    let mut draft = JournalDraft::new(v.type_id, format_entry_date(v.date));
    draft.source.clear();
    draft.destination.clear();
    for (i, line) in v.inventory_lines.iter().enumerate() {
        let n = i.saturating_add(1);
        let Some(side) = line.refs.side else {
            return Err(format!("line {n} has no Source or Destination side"));
        };
        let only_side = LineRefs {
            side: Some(side),
            ..LineRefs::default()
        };
        if line.refs != only_side {
            return Err(format!(
                "line {n} carries a tracking number, an order or a cost allocation (a \
                 manufacturing journal), which the stock journal's rows do not hold"
            ));
        }
        let [alloc] = line.godowns.as_slice() else {
            return Err(format!(
                "line {n} is spread over {} godown allocations; a row holds one godown",
                line.godowns.len()
            ));
        };
        let item = masters
            .stock_items
            .get(&line.item)
            .ok_or_else(|| format!("line {n}: the item is not in the masters"))?;
        let godown = masters.godowns.get(&alloc.godown);
        let batch = alloc.batch.and_then(|b| masters.batches.get(&b));
        if alloc.batch.is_some() && batch.is_none() {
            return Err(format!("line {n}: the batch is not in the masters"));
        }
        let row = JournalRow {
            item: Some(item.id),
            item_text: item.name.clone(),
            godown: asks_godown(masters).then_some(alloc.godown),
            godown_text: if asks_godown(masters) {
                godown.map_or_else(String::new, |g| g.name.clone())
            } else {
                String::new()
            },
            qty_text: decimal_text(line.qty.0),
            rate_text: decimal_text(line.rate.0),
            batch: batch.map(|b| b.id),
            batch_text: batch.map_or_else(String::new, |b| b.name.clone()),
            mfg_text: String::new(),
            expiry_text: String::new(),
        };
        match side {
            JournalSide::Source => draft.source.push(row),
            JournalSide::Destination => draft.destination.push(row),
        }
    }
    draft.narration.clone_from(&v.narration);
    draft.keep_tails();
    Ok(draft)
}
