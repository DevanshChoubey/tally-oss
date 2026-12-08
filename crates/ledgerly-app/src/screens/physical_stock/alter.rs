//! The draft a saved physical stock voucher opens as for alteration (round s33, mock state
//! `physical-stock.alter`; the rules are in [`crate::screens::stock_alter`]).

use crate::screens::godown_spread::spread_of;
use ledgerly_model::{Masters, Voucher};

use super::draft::{CountDraft, CountRow};
use crate::screens::stock_alter::{decimal_text, refusal};
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_entry::format_entry_date;

/// What the refusals are for.
pub(super) const WHAT: &str = "altering this voucher on the physical stock screen";

/// The draft of stored count `v`, or why the screen's rows cannot hold it. The caller checks that
/// the draft builds `v` back exactly.
///
/// # Errors
/// Why the count does not open for alteration.
pub(super) fn draft_of(v: &Voucher, masters: &Masters) -> Result<CountDraft, String> {
    if let Some(why) = refusal(v) {
        return Err(why);
    }
    let mut draft = CountDraft::new(v.type_id, format_entry_date(v.date));
    draft.rows.clear();
    for (i, line) in v.inventory_lines.iter().enumerate() {
        let n = i.saturating_add(1);
        let item = masters
            .stock_items
            .get(&line.item)
            .ok_or_else(|| format!("line {n}: the item is not in the masters"))?;
        let Some(alloc) = line.godowns.first() else {
            return Err(format!("line {n} has no godown allocation"));
        };
        let batch = match alloc.batch {
            Some(b) => Some(
                masters
                    .batches
                    .get(&b)
                    .ok_or_else(|| format!("line {n}: the batch is not in the masters"))?,
            ),
            None => None,
        };
        let asks = asks_godown(masters);
        draft.rows.push(CountRow {
            item: Some(item.id),
            item_text: item.name.clone(),
            godown: asks.then_some(alloc.godown),
            godown_text: if asks {
                masters
                    .godowns
                    .get(&alloc.godown)
                    .map_or_else(String::new, |g| g.name.clone())
            } else {
                String::new()
            },
            counted_text: decimal_text(alloc.qty.0),
            batch: batch.map(|b| b.id),
            batch_text: batch.map_or_else(String::new, |b| b.name.clone()),
            more: spread_of(masters, &line.godowns, None),
        });
    }
    (*v.narration).clone_into(&mut draft.narration);
    draft.keep_tail();
    Ok(draft)
}
