//! The stock journal used for manufacturing (round s25, mock `stock-journal.manufacture*`).
//!
//! Source: the manufacturing journal page (<https://help.tallysolutions.com/manufacturing-journal/>,
//! read 2026-11-29): Ctrl+H (Change Mode) > Use for Manufacturing Journal; the Name of Product,
//! Name of BOM, Godown and Quantity; the BOM fills the Components (Consumption) side and the
//! rates are entered; additional costs are entered by ledger and amount.
//!
//! The screen works out no figure (rule C4). It reads what was typed into [`MfgInputs`]; the
//! worker fills the BOM ([`ledgerly_api::Api::bom_fill`]), builds the journal
//! ([`ledgerly_api::Api::bom_journal`]) and works out its amounts
//! ([`ledgerly_api::Api::manufacture`]). A work-out is shown only while the inputs it was made from
//! are the ones on the screen, and saving works the journal out again from the inputs of that
//! moment and posts it in the same job, so a figure shown or posted is never one of an earlier
//! entry.

use std::collections::BTreeMap;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Date, FinancialYear, GodownId, LedgerId, Outcome, Qty, Rate, RoundingRule, StockItemId,
    round_rupees_to_paise,
};
use ledgerly_model::{AdditionalCost, BomLineKind, Masters, Voucher};

use super::draft::{asks_godown, number};
use crate::screens::voucher_entry::parse_entry_date;
use crate::shell::stand::draft_on_newest;
use crate::shell::submit::{CommandReply, note_changed, note_saved};

pub use ledgerly_api::{BomFill, Manufactured};

/// A box of the manufacturing header, a component's rate or an additional cost row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MfgField {
    /// The Name of Product.
    Product,
    /// The Name of BOM.
    Bom,
    /// The godown the product is made into (a company with more than one godown).
    Godown,
    /// The quantity made.
    Qty,
    /// The rate of the component on the given line of the fill.
    Rate(usize),
    /// The ledger of an additional cost row.
    AddLedger(usize),
    /// The amount of an additional cost row.
    AddAmount(usize),
}

/// One additional cost row as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddRow {
    /// The ledger, once picked.
    pub ledger: Option<LedgerId>,
    /// The text in the ledger box.
    pub ledger_text: String,
    /// The amount, in rupees.
    pub amount_text: String,
}

impl AddRow {
    /// `true` when nothing is typed in the row.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.ledger.is_none()
            && self.ledger_text.trim().is_empty()
            && self.amount_text.trim().is_empty()
    }
}

/// The manufacturing header and rows as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MfgDraft {
    /// The product, once picked.
    pub product: Option<StockItemId>,
    /// The text in the Name of Product box.
    pub product_text: String,
    /// The Name of BOM.
    pub bom_text: String,
    /// The godown, once picked.
    pub godown: Option<GodownId>,
    /// The text in the godown box.
    pub godown_text: String,
    /// The quantity made.
    pub qty_text: String,
    /// The rate typed for each component item.
    pub rates: BTreeMap<StockItemId, String>,
    /// The additional cost rows; the last is always blank.
    pub additional: Vec<AddRow>,
}

/// What the worker is asked: everything the journal is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MfgInputs {
    /// The product.
    pub item: StockItemId,
    /// The Name of BOM.
    pub bom: String,
    /// The quantity made.
    pub qty: Qty,
    /// The godown the product is made into; `None` in a company with one godown.
    pub godown: Option<GodownId>,
    /// Whether the company asks a godown, so `None` above is not yet chosen.
    pub needs_godown: bool,
    /// The typed rate of each component item.
    pub rates: BTreeMap<StockItemId, Rate>,
    /// The additional costs.
    pub additional: Vec<AdditionalCost>,
    /// The voucher date.
    pub date: Date,
}

impl MfgInputs {
    /// The part of the inputs the BOM fill depends on.
    #[must_use]
    pub fn fill_key(&self) -> (StockItemId, String, Qty) {
        (self.item, self.bom.clone(), self.qty)
    }
}

/// What the worker answers for a set of inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Worked {
    /// The engine's work-out.
    Made(Box<Manufactured>),
    /// A component has no rate yet, or the godown is not chosen: nothing to work out.
    Waiting,
    /// The engine does not work this journal out; the reason.
    Unsupported(String),
    /// The engine refused the journal; the reason.
    Failed(String),
}

/// The worker's answer: the BOM fill (or why there is none) and the work-out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MfgReply {
    /// The BOM's lines scaled to the quantity, or why there are none.
    pub fill: Result<Vec<BomFill>, String>,
    /// The work-out.
    pub worked: Worked,
}

impl MfgDraft {
    /// Whether anything is typed in the manufacturing boxes.
    #[must_use]
    pub fn is_typed(&self) -> bool {
        self.product.is_some()
            || !self.product_text.trim().is_empty()
            || !self.bom_text.trim().is_empty()
            || !self.qty_text.trim().is_empty()
            || self.rates.values().any(|r| !r.trim().is_empty())
            || self.additional.iter().any(|r| !r.is_blank())
    }

    /// Keeps exactly one blank additional cost row at the end.
    pub fn keep_tail(&mut self) {
        keep_cost_tail(&mut self.additional);
    }

    /// The inputs as typed, `Ok(None)` while the product, BOM or quantity is still blank.
    ///
    /// # Errors
    /// What does not read: the date, the quantity, a rate or an additional cost.
    pub fn inputs(
        &self,
        masters: &Masters,
        date_text: &str,
        fy: FinancialYear,
    ) -> Result<Option<MfgInputs>, String> {
        let Some(item) = self.product else {
            return Ok(None);
        };
        if self.bom_text.trim().is_empty() || self.qty_text.trim().is_empty() {
            return Ok(None);
        }
        let date = parse_entry_date(date_text, fy).map_err(|e| format!("date: {e}"))?;
        let qty = Qty(number("quantity", &self.qty_text)?);
        let mut rates = BTreeMap::new();
        for (id, text) in &self.rates {
            if text.trim().is_empty() {
                continue;
            }
            let name = masters
                .stock_items
                .get(id)
                .map_or_else(String::new, |i| i.name.clone());
            rates.insert(*id, Rate(number(&format!("{name}: rate"), text)?));
        }
        let additional = additional_costs(&self.additional)?;
        Ok(Some(MfgInputs {
            item,
            bom: self.bom_text.trim().to_owned(),
            qty,
            godown: self.godown,
            needs_godown: asks_godown(masters),
            rates,
            additional,
            date,
        }))
    }
}

/// Fills the BOM and works the journal out on the worker.
#[must_use]
pub fn work(api: &Api, inputs: &MfgInputs) -> MfgReply {
    let fill = match api.bom_fill(inputs.item, &inputs.bom, inputs.qty) {
        Ok(Outcome::Value(f)) => f,
        Ok(Outcome::Unsupported(u)) => {
            return MfgReply {
                fill: Err(u.reason.clone()),
                worked: Worked::Unsupported(u.reason),
            };
        }
        Err(e) => {
            return MfgReply {
                fill: Err(e.to_string()),
                worked: Worked::Failed(e.to_string()),
            };
        }
    };
    let rated = fill
        .iter()
        .filter(|f| matches!(f.kind, BomLineKind::Component))
        .all(|f| inputs.rates.contains_key(&f.item));
    if !rated || (inputs.needs_godown && inputs.godown.is_none()) {
        return MfgReply {
            fill: Ok(fill),
            worked: Worked::Waiting,
        };
    }
    let worked = match api.bom_journal(
        inputs.item,
        &inputs.bom,
        inputs.qty,
        inputs.godown,
        inputs.rates.clone(),
        inputs.additional.clone(),
        inputs.date,
    ) {
        Ok(Outcome::Value(v)) => match api.manufacture(&v) {
            Ok(Outcome::Value(m)) => Worked::Made(Box::new(m)),
            Ok(Outcome::Unsupported(u)) => Worked::Unsupported(u.reason),
            Err(e) => Worked::Failed(e.to_string()),
        },
        Ok(Outcome::Unsupported(u)) => Worked::Unsupported(u.reason),
        Err(e) => Worked::Failed(e.to_string()),
    };
    MfgReply {
        fill: Ok(fill),
        worked,
    }
}

/// Works the journal out again from `inputs` on the newest books and posts it with `narration`, in
/// one job; nothing is posted when it is not the journal `shown` any more (round s110).
pub fn save(
    api: &mut Api,
    inputs: &MfgInputs,
    narration: String,
    shown: Option<&Voucher>,
) -> CommandReply {
    let made = draft_on_newest(api, shown, |api| match work(api, inputs).worked {
        Worked::Made(m) => Ok(m.voucher),
        Worked::Waiting => {
            Err("type the rate of every component (and choose the godown) first".to_owned())
        }
        Worked::Unsupported(reason) => Err(format!("the journal is not worked out: {reason}")),
        Worked::Failed(reason) => Err(reason),
    });
    let mut v = match made {
        Ok(v) => v,
        Err(reason) => return CommandReply::Failed(reason),
    };
    v.narration = narration.into();
    match api.execute(Command::PostVoucher(v)) {
        Ok(Outcome::Value(result)) => {
            if result.receipt.is_some() {
                note_changed();
            }
            if let Some(voucher) = &result.posted {
                note_saved(api, voucher.id);
            }
            CommandReply::Booked(Box::new(result))
        }
        Ok(Outcome::Unsupported(u)) => CommandReply::Unsupported(u),
        Err(e) => CommandReply::Failed(e.to_string()),
    }
}

/// The stock items with a BOM whose names match `query`, for the Name of Product list.
#[must_use]
pub fn search_products(masters: &Masters, query: &str) -> Vec<(StockItemId, String)> {
    crate::screens::item_invoice::search_items(masters, query)
        .into_iter()
        .filter(|h| {
            masters
                .stock_items
                .get(&h.id)
                .is_some_and(|i| !i.boms.is_empty())
        })
        .map(|h| (h.id, h.name))
        .collect()
}

/// Keeps exactly one blank additional cost row at the end of `rows`.
pub(super) fn keep_cost_tail(rows: &mut Vec<AddRow>) {
    while rows.len() > 1 && rows.iter().rev().take(2).all(AddRow::is_blank) {
        rows.pop();
    }
    if rows.last().is_none_or(|r| !r.is_blank()) {
        rows.push(AddRow::default());
    }
}

/// The additional costs typed in `rows`, blank rows skipped.
///
/// # Errors
/// "additional cost N: ..." for the first row with no ledger or an amount that does not read.
pub(super) fn additional_costs(rows: &[AddRow]) -> Result<Vec<AdditionalCost>, String> {
    let mut additional = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.is_blank() {
            continue;
        }
        let at = |why: String| format!("additional cost {}: {why}", i.saturating_add(1));
        let ledger = row.ledger.ok_or_else(|| at("choose a ledger".to_owned()))?;
        let rupees = number("amount", &row.amount_text).map_err(at)?;
        if rupees.normalize().scale() > 2 {
            return Err(at("the amount is not a whole number of paise".to_owned()));
        }
        let amount = round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)
            .map_err(|e| at(e.to_string()))?;
        additional.push(AdditionalCost { ledger, amount });
    }
    Ok(additional)
}

/// Enter on an additional cost row's ledger box: picks entry `pick` of the list (or the first)
/// when no ledger is picked yet.
///
/// # Errors
/// "No ledger named ..." when nothing matches the text.
pub(super) fn pick_cost_ledger(
    row: &mut AddRow,
    masters: &Masters,
    pick: usize,
) -> Result<(), String> {
    if row.ledger.is_some() {
        return Ok(());
    }
    let hits = search_cost_ledgers(masters, &row.ledger_text);
    let Some((id, name)) = hits.get(pick).or_else(|| hits.first()).cloned() else {
        return Err(format!("No ledger named \"{}\".", row.ledger_text.trim()));
    };
    row.ledger = Some(id);
    row.ledger_text = name;
    Ok(())
}

/// The list under an additional cost row's ledger box: the matching ledgers while one is typed
/// and not yet picked.
#[must_use]
pub(super) fn cost_ledger_labels(row: Option<&AddRow>, masters: &Masters) -> Vec<String> {
    match row {
        Some(r) if r.ledger.is_none() && !r.ledger_text.trim().is_empty() => {
            search_cost_ledgers(masters, &r.ledger_text)
                .into_iter()
                .map(|(_, n)| n)
                .collect()
        }
        Some(_) | None => Vec::new(),
    }
}

/// The ledgers whose names match `query`, for an additional cost row.
#[must_use]
pub fn search_cost_ledgers(masters: &Masters, query: &str) -> Vec<(LedgerId, String)> {
    crate::screens::voucher_entry::search_ledgers(masters, query, &[], &BTreeMap::new())
        .into_iter()
        .filter_map(|p| match p {
            crate::screens::voucher_entry::PickerItem::Ledger(h) => Some((h.id, h.name)),
            crate::screens::voucher_entry::PickerItem::Create { .. } => None,
        })
        .collect()
}
