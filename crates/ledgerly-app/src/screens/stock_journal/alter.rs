//! The draft a saved stock journal opens as for alteration (round s33, mock state
//! `stock-journal.alter`; the rules are in [`crate::screens::stock_alter`]).

use ledgerly_core::Outcome;
use ledgerly_model::{JournalSide, LineRefs, Masters, Voucher};

use crate::shell::submit::{self, CommandReply};

use super::draft::{JournalDraft, JournalRow, asks_godown};
use crate::screens::godown_spread::spread_of;
use crate::screens::stock_alter::{decimal_text, refusal_but_costs};
use crate::screens::voucher_entry::format_entry_date;

/// What the refusals are for.
pub(super) const WHAT: &str = "altering this stock journal on the stock journal screen";

/// The draft of stored journal `v`, or why the screen's rows cannot hold it. The caller checks
/// that the draft builds `v` back exactly.
///
/// # Errors
/// Why the journal does not open for alteration.
pub(super) fn draft_of(v: &Voucher, masters: &Masters) -> Result<JournalDraft, String> {
    if let Some(why) = refusal_but_costs(v) {
        return Err(why);
    }
    let mut draft = JournalDraft::new(v.type_id, format_entry_date(v.date));
    draft.source.clear();
    draft.destination.clear();
    // A manufacturing journal's additional costs (round s34): the Destination is the engine's to
    // work out again with them.
    draft.additional = cost_rows_of(v, masters)?;
    draft.worked_out = !draft.additional.is_empty();
    for (i, line) in v.inventory_lines.iter().enumerate() {
        let n = i.saturating_add(1);
        let Some(side) = line.refs.side else {
            return Err(format!("line {n} has no Source or Destination side"));
        };
        // A Destination line of a manufacturing journal may carry its % of Cost Allocation
        // (round s34); the stock journal's rows hold nothing else beyond the side.
        let cost = match side {
            JournalSide::Destination => line.refs.cost_allocation,
            JournalSide::Source => None,
        };
        let expected = LineRefs {
            side: Some(side),
            cost_allocation: cost,
            ..LineRefs::default()
        };
        if line.refs != expected {
            return Err(format!(
                "line {n} carries a tracking number, an order or a % of Cost Allocation on its \
                 Source, which the stock journal's rows do not hold"
            ));
        }
        if cost.is_some() {
            draft.worked_out = true;
        }
        let Some(alloc) = line.godowns.first() else {
            return Err(format!("line {n} has no godown allocation"));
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
            qty_text: decimal_text(alloc.qty.0),
            rate_text: decimal_text(line.rate.0),
            batch: batch.map(|b| b.id),
            batch_text: batch.map_or_else(String::new, |b| b.name.clone()),
            mfg_text: String::new(),
            expiry_text: String::new(),
            more: spread_of(masters, &line.godowns, Some(line.rate.0)),
            cost_text: cost.map_or_else(String::new, |c| decimal_text(c.0)),
        };
        match side {
            JournalSide::Source => draft.source.push(row),
            JournalSide::Destination => draft.destination.push(row),
        }
    }
    (*v.narration).clone_into(&mut draft.narration);
    draft.keep_tails();
    Ok(draft)
}

/// The additional cost rows of stored journal `v` (round s34): each a ledger and an amount.
fn cost_rows_of(v: &Voucher, masters: &Masters) -> Result<Vec<super::manufacture::AddRow>, String> {
    v.rare
        .additional_costs
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let ledger = masters.ledgers.get(&a.ledger).ok_or_else(|| {
                format!(
                    "additional cost {}: the ledger is not in the masters",
                    i.saturating_add(1)
                )
            })?;
            Ok(super::manufacture::AddRow {
                ledger: Some(ledger.id),
                ledger_text: ledger.name.clone(),
                amount_text: decimal_text(a.amount.to_rupees()),
            })
        })
        .collect()
}

/// The inputs of saved manufacturing journal `v` (round s34): the voucher with each Destination
/// line's rate and amounts cleared, the figures the engine works out
/// ([`ledgerly_api::Api::manufacture`]).
#[must_use]
pub(super) fn inputs_of(v: &Voucher) -> Voucher {
    let mut out = v.clone();
    let lines: Vec<ledgerly_model::InventoryLine> = out
        .inventory_lines
        .iter()
        .cloned()
        .map(|mut line| {
            if line.refs.side == Some(JournalSide::Destination) {
                line.rate = ledgerly_core::Rate(ledgerly_core::Decimal::ZERO);
                line.amount = ledgerly_core::Paise::ZERO;
                for g in &mut line.godowns {
                    g.amount = ledgerly_core::Paise::ZERO;
                }
            }
            line
        })
        .collect();
    out.inventory_lines = lines.into();
    out
}

/// The job that saves an altered manufacturing journal (round s34): the engine works out the
/// Destination of `inputs` again ([`ledgerly_api::Api::manufacture`]) and the voucher is altered.
/// Refused when `stored` is not the engine's own working of its inputs (an import that priced the
/// lines apart): working it out again would change figures nobody touched.
pub(super) fn save_worked(
    api: &mut ledgerly_api::Api,
    stored: &Voucher,
    inputs: &Voucher,
    before: &mut std::collections::VecDeque<ledgerly_api::Command>,
    saving: &crate::shell::stand::Saving,
) -> CommandReply {
    if let Err(held) = saving.look_again(api, inputs) {
        return held;
    }
    let refuse = |reason: String| {
        CommandReply::Unsupported(ledgerly_core::Unsupported {
            what: WHAT.to_owned(),
            reason,
        })
    };
    match api.manufacture(&inputs_of(stored)) {
        Ok(Outcome::Value(m)) if m.voucher == *stored => {}
        Ok(Outcome::Value(_)) => {
            return refuse(
                "the journal as saved is not the engine's working of its quantities, rates and % \
                 of Cost, so working it out again would change figures nobody touched"
                    .to_owned(),
            );
        }
        Ok(Outcome::Unsupported(u)) => return refuse(u.reason),
        Err(e) => return CommandReply::Failed(e.to_string()),
    }
    let worked = match api.manufacture(inputs) {
        Ok(Outcome::Value(m)) => m.voucher,
        Ok(Outcome::Unsupported(u)) => {
            return refuse(format!("the journal is not worked out: {}", u.reason));
        }
        Err(e) => return CommandReply::Failed(e.to_string()),
    };
    submit::alteration_job(api, before, worked, saving)
}
