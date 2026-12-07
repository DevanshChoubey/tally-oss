//! Drawing the stock journal used for manufacturing to the mock's `mfgRender`: the head with the
//! date, the Name of Product, the Name of BOM, the godown and the quantity; the Source
//! (Consumption) table of the BOM's components with a rate box each and the Cost of Components;
//! the additional costs with the additional cost and the Effective Cost; and the Destination
//! (Production) table. Every amount, rate and total is the engine's [`Manufactured`]; without it the
//! cells stay empty.

use egui::{Id, Ui};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Paise, Qty, Rate};
use ledgerly_model::{BomLineKind, JournalSide, Masters};

use super::draft::asks_godown;
use super::draw::{Cx, cell_text, date_cell, field};
use super::manufacture::{
    AddRow, Manufactured, MfgDraft, MfgField, MfgInputs, Worked, search_products,
};
use super::{JournalField, JournalNotice, StockJournalScreen};
use crate::screens::voucher_sheet::{self as sheet, Col, Total};
use crate::theme::TEXT_H2;
use crate::ui::prov::ProvKind;
use crate::ui::{bold_font, tokens};

const SOURCE: [Col; 6] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Godown", 170.0),
    Col::num("Quantity", 130.0),
    Col::num("Rate", 130.0),
    Col::num("Amount", 150.0),
];

const ADDITIONAL: [Col; 3] = [
    Col::text("#", 36.0),
    Col::rest("Ledger"),
    Col::num("Amount", 150.0),
];

const DESTINATION: [Col; 7] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Godown", 170.0),
    Col::num("Quantity", 130.0),
    Col::num("% of Cost Allocation", 130.0),
    Col::num("Rate", 130.0),
    Col::num("Amount", 150.0),
];

/// A rate as the screen writes it: two decimals at least, every decimal the rate has, never
/// rounded.
fn rate_text(r: Rate) -> String {
    let s = r.0.normalize().to_string();
    crate::ui::format::grouped_text(&s).unwrap_or(s)
}

fn qty_text(masters: &Masters, item: ledgerly_core::StockItemId, q: Qty) -> String {
    let unit = masters
        .stock_items
        .get(&item)
        .and_then(|i| masters.units.get(&i.unit))
        .map_or("", |u| u.symbol.as_str());
    format!("{} {unit}", q.0.normalize()).trim().to_owned()
}

fn item_name(masters: &Masters, id: ledgerly_core::StockItemId) -> String {
    masters
        .stock_items
        .get(&id)
        .map_or_else(String::new, |i| i.name.clone())
}

fn godown_name(masters: &Masters, id: ledgerly_core::GodownId) -> String {
    masters
        .godowns
        .get(&id)
        .map_or_else(String::new, |g| g.name.clone())
}

/// A box of the head: its name, its field, how many columns it spans, and its look.
struct HeadBox<'a> {
    name: &'static str,
    field: MfgField,
    span: u8,
    numeric: bool,
    hint: Option<&'a str>,
}

impl HeadBox<'_> {
    const fn new(name: &'static str, field: MfgField, span: u8) -> Self {
        Self {
            name,
            field,
            span,
            numeric: false,
            hint: None,
        }
    }
}

/// One box of the head with its caption and, under it, its hint.
fn head_box(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    (total, base): (f32, Id),
    b: &HeadBox<'_>,
    text: &mut String,
) {
    sheet::fld(
        ui,
        total,
        b.span,
        |ui| sheet::caption(ui, &crate::i18n::lit(b.name), None),
        |ui| {
            field(
                ui,
                cx,
                base.with(("mfg", b.name)),
                JournalField::Mfg(b.field),
                text,
                (b.name, ""),
                b.numeric,
            );
            if let Some(h) = b.hint {
                sheet::hint(ui, h);
            }
        },
    );
}

/// Picks the highlighted product, or keeps the one picked, and fills its first BOM's name.
fn pick_product(d: &mut MfgDraft, masters: &Masters, pick: usize) -> Result<(), String> {
    if d.product.is_some() {
        return Ok(());
    }
    let hits = search_products(masters, &d.product_text);
    let Some((id, name)) = hits.get(pick).or_else(|| hits.first()).cloned() else {
        return Err(format!(
            "No item with a bill of materials named \"{}\".",
            d.product_text.trim()
        ));
    };
    d.product = Some(id);
    d.product_text = name;
    d.rates.clear();
    d.bom_text = masters
        .stock_items
        .get(&id)
        .and_then(|i| i.boms.first())
        .map_or_else(String::new, |b| b.name.clone());
    Ok(())
}

/// Picks the highlighted godown, or keeps the one picked.
fn pick_godown(d: &mut MfgDraft, masters: &Masters, pick: usize) -> Result<(), String> {
    if d.godown.is_some() {
        return Ok(());
    }
    let hits = crate::screens::item_invoice::search_godowns(masters, &d.godown_text);
    let Some(hit) = hits.get(pick).or_else(|| hits.first()) else {
        return Err(format!("No godown named \"{}\".", d.godown_text.trim()));
    };
    d.godown = Some(hit.id);
    d.godown_text.clone_from(&hit.name);
    Ok(())
}

/// One destination row as shown: item, godown, quantity, % and, when worked out, rate and amount.
struct Made {
    item: String,
    godown: String,
    qty: String,
    percent: String,
    rate: String,
    amount: String,
}

impl StockJournalScreen {
    /// Enter on a box of the manufacturing journal: the next box, or `None` to stay.
    pub(super) fn submit_mfg(&mut self, masters: &Masters, f: MfgField) -> Option<JournalField> {
        let pick = self.pick;
        let inputs = self.manufacture_inputs(masters).ok().flatten();
        let m = self.mfg.as_mut()?;
        let components = m.components(inputs.as_ref()).len();
        let next = match f {
            MfgField::Product => {
                if let Err(why) = pick_product(&mut m.draft, masters, pick) {
                    self.notice = Some(JournalNotice::Error(why));
                    return None;
                }
                MfgField::Bom
            }
            MfgField::Bom => {
                if asks_godown(masters) {
                    MfgField::Godown
                } else {
                    MfgField::Qty
                }
            }
            MfgField::Godown => {
                if let Err(why) = pick_godown(&mut m.draft, masters, pick) {
                    self.notice = Some(JournalNotice::Error(why));
                    return None;
                }
                MfgField::Qty
            }
            MfgField::Qty => {
                if components > 0 {
                    MfgField::Rate(0)
                } else {
                    MfgField::Qty
                }
            }
            MfgField::Rate(i) => {
                if i.saturating_add(1) < components {
                    MfgField::Rate(i.saturating_add(1))
                } else {
                    MfgField::AddLedger(0)
                }
            }
            MfgField::AddLedger(i) => {
                let Some(row) = m.draft.additional.get_mut(i) else {
                    return Some(JournalField::Narration);
                };
                if row.is_blank() {
                    return Some(JournalField::Narration);
                }
                if let Err(why) = super::manufacture::pick_cost_ledger(row, masters, pick) {
                    self.notice = Some(JournalNotice::Error(why));
                    return None;
                }
                MfgField::AddAmount(i)
            }
            MfgField::AddAmount(i) => MfgField::AddLedger(i.saturating_add(1)),
        };
        m.draft.keep_tail();
        Some(JournalField::Mfg(next))
    }

    /// The list under a box of the manufacturing journal.
    pub(super) fn mfg_labels(&self, masters: &Masters, f: MfgField) -> Vec<String> {
        let Some(m) = self.mfg.as_ref() else {
            return Vec::new();
        };
        match f {
            MfgField::Product
                if m.draft.product.is_none() && !m.draft.product_text.trim().is_empty() =>
            {
                search_products(masters, &m.draft.product_text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect()
            }
            MfgField::Godown if m.draft.godown.is_none() => {
                crate::screens::item_invoice::search_godowns(masters, &m.draft.godown_text)
                    .into_iter()
                    .map(|h| h.name)
                    .collect()
            }
            MfgField::AddLedger(i) => {
                super::manufacture::cost_ledger_labels(m.draft.additional.get(i), masters)
            }
            MfgField::Product
            | MfgField::Bom
            | MfgField::Godown
            | MfgField::Qty
            | MfgField::Rate(_)
            | MfgField::AddAmount(_) => Vec::new(),
        }
    }

    /// Typing in a box forgets what was picked there; a new product forgets its BOM and rates.
    pub(super) fn mfg_forget(&mut self, f: MfgField) {
        let Some(m) = self.mfg.as_mut() else {
            return;
        };
        match f {
            MfgField::Product => {
                m.draft.product = None;
                m.draft.bom_text.clear();
                m.draft.rates.clear();
            }
            MfgField::Godown => m.draft.godown = None,
            MfgField::AddLedger(i) => {
                if let Some(r) = m.draft.additional.get_mut(i) {
                    r.ledger = None;
                }
            }
            MfgField::Bom | MfgField::Qty | MfgField::Rate(_) | MfgField::AddAmount(_) => {}
        }
        m.draft.keep_tail();
    }

    /// The body of the sheet in manufacturing mode, below nothing and above the foot.
    pub(super) fn draw_mfg(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let inputs = self.manufacture_inputs(masters).ok().flatten();
        self.draw_mfg_head(ui, base, masters, cx);
        let Some(m) = self.mfg.as_ref() else {
            return;
        };
        let made: Option<Manufactured> = match m.worked_for(inputs.as_ref()) {
            Some(Worked::Made(made)) => Some((**made).clone()),
            Some(Worked::Waiting | Worked::Unsupported(_) | Worked::Failed(_)) | None => None,
        };
        let refused = matches!(
            m.worked_for(inputs.as_ref()),
            Some(Worked::Unsupported(_) | Worked::Failed(_))
        );
        let components = m.components(inputs.as_ref());
        let destination = self.made_rows(masters, inputs.as_ref(), made.as_ref());
        self.draw_mfg_source(ui, base, masters, cx, &components, made.as_ref());
        let total = |p: Option<Paise>| match p {
            Some(p) => format_inr(p),
            None if refused => crate::ui::format::EMPTY.to_owned(),
            None => String::new(),
        };
        totals(
            ui,
            &[(
                "Cost of Components",
                total(made.as_ref().map(|m| m.cost_of_components)),
            )],
            made.is_some(),
        );
        self.draw_mfg_additional(ui, base, cx);
        totals(
            ui,
            &[
                (
                    "Additional cost",
                    total(made.as_ref().map(|m| m.additional_cost)),
                ),
                (
                    "Effective Cost",
                    total(made.as_ref().map(|m| m.effective_cost)),
                ),
            ],
            made.is_some(),
        );
        draw_destination(ui, &destination);
    }

    fn draw_mfg_head(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let godown = asks_godown(masters);
        let fy = self.fy;
        let date = &mut self.draft.date_text;
        let Some(m) = self.mfg.as_mut() else {
            return;
        };
        let unit = m
            .draft
            .product
            .and_then(|id| masters.stock_items.get(&id))
            .and_then(|i| masters.units.get(&i.unit))
            .map(|u| u.symbol.clone());
        let d = &mut m.draft;
        sheet::head(ui, |ui, total| {
            // The mock's head is one row of six columns: Date, Name of Product (two), Name of
            // BOM, Godown and Quantity. The sheet's grid has four, so the row is laid out on a
            // width whose quarter is a sixth of this one.
            let total = 4.0 * (total - 5.0 * sheet::COLUMN_GAP) / 6.0 + 3.0 * sheet::COLUMN_GAP;
            sheet::head_row(ui, |ui| {
                let at = (total, base);
                date_cell(ui, at, cx, date, fy);
                head_box(
                    ui,
                    cx,
                    at,
                    &HeadBox::new("Name of Product", MfgField::Product, 2),
                    &mut d.product_text,
                );
                head_box(
                    ui,
                    cx,
                    at,
                    &HeadBox::new("Name of BOM", MfgField::Bom, 1),
                    &mut d.bom_text,
                );
                if godown {
                    head_box(
                        ui,
                        cx,
                        at,
                        &HeadBox::new("Godown", MfgField::Godown, 1),
                        &mut d.godown_text,
                    );
                }
                let qty = HeadBox {
                    numeric: true,
                    hint: unit.as_deref(),
                    ..HeadBox::new("Quantity", MfgField::Qty, 1)
                };
                head_box(ui, cx, at, &qty, &mut d.qty_text);
            });
        });
    }

    fn draw_mfg_source(
        &mut self,
        ui: &mut Ui,
        base: Id,
        masters: &Masters,
        cx: &mut Cx<'_>,
        components: &[super::manufacture::BomFill],
        made: Option<&Manufactured>,
    ) {
        side_title(ui, super::side_label(JournalSide::Source));
        let amounts: Vec<String> = made.map_or_else(Vec::new, |m| {
            m.voucher
                .inventory_lines
                .iter()
                .filter(|l| l.refs.side == Some(JournalSide::Source))
                .map(|l| format_inr(l.amount))
                .collect()
        });
        let focused = match cx.focus {
            JournalField::Mfg(MfgField::Rate(i)) => Some(i),
            JournalField::Mfg(_)
            | JournalField::Date
            | JournalField::Number
            | JournalField::Item(..)
            | JournalField::Godown(..)
            | JournalField::Batch(..)
            | JournalField::BatchMfg(..)
            | JournalField::BatchExpiry(..)
            | JournalField::Qty(..)
            | JournalField::Rate(..)
            | JournalField::Cost(..)
            | JournalField::SpreadGodown(..)
            | JournalField::SpreadQty(..)
            | JournalField::SpreadRate(..)
            | JournalField::AddLedger(_)
            | JournalField::AddAmount(_)
            | JournalField::Narration => None,
        };
        let Some(m) = self.mfg.as_mut() else {
            return;
        };
        sheet::lines(
            ui,
            &SOURCE,
            components.len(),
            |r| focused == Some(r),
            |ui, r, c| {
                let Some(line) = components.get(r) else {
                    return;
                };
                match c {
                    0 => cell_text(ui, &r.saturating_add(1).to_string()),
                    1 => cell_text(ui, &item_name(masters, line.item)),
                    2 => cell_text(ui, &godown_name(masters, line.godown)),
                    3 => cell_text(ui, &qty_text(masters, line.item, line.qty)),
                    4 => {
                        let text = m.draft.rates.entry(line.item).or_default();
                        let name = format!("Rate, {}", item_name(masters, line.item));
                        field(
                            ui,
                            cx,
                            base.with(("mfg-rate", r)),
                            JournalField::Mfg(MfgField::Rate(r)),
                            text,
                            (&name, ""),
                            true,
                        );
                    }
                    _amount => cell_text(ui, amounts.get(r).map_or("", String::as_str)),
                }
            },
        );
    }

    fn draw_mfg_additional(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
        side_title(ui, "Additional Cost");
        let focused = match cx.focus {
            JournalField::Mfg(MfgField::AddLedger(i) | MfgField::AddAmount(i)) => Some(i),
            JournalField::Mfg(_)
            | JournalField::Date
            | JournalField::Number
            | JournalField::Item(..)
            | JournalField::Godown(..)
            | JournalField::Batch(..)
            | JournalField::BatchMfg(..)
            | JournalField::BatchExpiry(..)
            | JournalField::Qty(..)
            | JournalField::Rate(..)
            | JournalField::Cost(..)
            | JournalField::SpreadGodown(..)
            | JournalField::SpreadQty(..)
            | JournalField::SpreadRate(..)
            | JournalField::AddLedger(_)
            | JournalField::AddAmount(_)
            | JournalField::Narration => None,
        };
        let Some(m) = self.mfg.as_mut() else {
            return;
        };
        cost_rows(
            ui,
            cx,
            (base, "mfg"),
            &mut m.draft.additional,
            focused,
            |r| JournalField::Mfg(MfgField::AddLedger(r)),
            |r| JournalField::Mfg(MfgField::AddAmount(r)),
        );
    }

    /// The destination rows: the engine's lines when worked out; otherwise the product and the
    /// BOM's lines made, with their quantities and % and no rate or amount.
    fn made_rows(
        &self,
        masters: &Masters,
        inputs: Option<&MfgInputs>,
        made: Option<&Manufactured>,
    ) -> Vec<Made> {
        let percent = |r: Option<Rate>| r.map_or_else(String::new, |r| r.0.normalize().to_string());
        if let Some(m) = made {
            return m
                .voucher
                .inventory_lines
                .iter()
                .filter(|l| l.refs.side == Some(JournalSide::Destination))
                .map(|l| Made {
                    item: item_name(masters, l.item),
                    godown: l
                        .godowns
                        .first()
                        .map_or_else(String::new, |g| godown_name(masters, g.godown)),
                    qty: qty_text(masters, l.item, l.qty),
                    percent: percent(l.refs.cost_allocation),
                    rate: rate_text(l.rate),
                    amount: format_inr(l.amount),
                })
                .collect();
        }
        let Some(inputs) = inputs else {
            return Vec::new();
        };
        let Some(state) = self.mfg.as_ref() else {
            return Vec::new();
        };
        let Some(Ok(fill)) = state.fill_for(Some(inputs)) else {
            return Vec::new();
        };
        let godown = inputs
            .godown
            .or_else(|| masters.godowns.keys().next().copied())
            .map_or_else(String::new, |g| godown_name(masters, g));
        let mut rows = vec![Made {
            item: item_name(masters, inputs.item),
            godown,
            qty: qty_text(masters, inputs.item, inputs.qty),
            percent: String::new(),
            rate: String::new(),
            amount: String::new(),
        }];
        for f in fill {
            let p = match f.kind {
                BomLineKind::Component => continue,
                BomLineKind::CoProduct { cost_percent }
                | BomLineKind::ByProduct { cost_percent }
                | BomLineKind::Scrap { cost_percent } => cost_percent,
            };
            rows.push(Made {
                item: item_name(masters, f.item),
                godown: godown_name(masters, f.godown),
                qty: qty_text(masters, f.item, f.qty),
                percent: percent(Some(p)),
                rate: String::new(),
                amount: String::new(),
            });
        }
        rows
    }

    /// Whether the engine did not work out the journal on the screen, so Save is off.
    pub(super) fn mfg_refused(&self, masters: &Masters) -> bool {
        let inputs = self.manufacture_inputs(masters).ok().flatten();
        self.mfg.as_ref().is_some_and(|m| {
            matches!(
                m.worked_for(inputs.as_ref()),
                Some(Worked::Unsupported(_) | Worked::Failed(_))
            )
        })
    }

    /// The note in the foot in manufacturing mode: the screen's notice, else why the engine did
    /// not work the journal out, else the hint.
    pub(super) fn mfg_note(&self, masters: &Masters) -> Option<(bool, String)> {
        let m = self.mfg.as_ref()?;
        let inputs = match self.manufacture_inputs(masters) {
            Ok(i) => i,
            Err(e) => return Some((true, e)),
        };
        Some(match m.worked_for(inputs.as_ref()) {
            Some(Worked::Unsupported(reason) | Worked::Failed(reason)) => {
                (true, format!("Not worked out: {reason}"))
            }
            Some(Worked::Made(_) | Worked::Waiting) | None => match m.fill_for(inputs.as_ref()) {
                Some(Err(reason)) => (true, format!("Not worked out: {reason}")),
                Some(Ok(_)) | None => (
                    false,
                    crate::i18n::lit(
                        "The components leave at the rates typed; each co-product, by-product or \
                         scrap line takes its % of the Effective Cost and the product the rest. No \
                         account changes.",
                    ),
                ),
            },
        })
    }
}

pub(super) fn side_title(ui: &mut Ui, title: &str) {
    let t = tokens(ui);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(sheet::PAD);
        ui.label(
            egui::RichText::new(crate::i18n::lit(title))
                .font(bold_font(ui, TEXT_H2))
                .color(t.text),
        );
    });
    ui.add_space(6.0);
}

/// Engine totals in a box on the right: every row but the last plain, the last as the total.
/// The engine's tag goes on the total only while it is a figure (`figured`).
fn totals(ui: &mut Ui, rows: &[(&str, String)], figured: bool) {
    let Some(((label, value), first)) = rows.split_last() else {
        return;
    };
    let plain: Vec<(String, String)> = first
        .iter()
        .map(|(l, v)| (crate::i18n::lit(l), v.clone()))
        .collect();
    let label = crate::i18n::lit(label);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let room = (ui.available_width() - sheet::FOOT_BOX_WIDTH - sheet::PAD).max(0.0);
        ui.add_space(room);
        ui.vertical(|ui| {
            ui.set_width(sheet::FOOT_BOX_WIDTH);
            sheet::taxbox(
                ui,
                &plain,
                Some(&Total {
                    label: &label,
                    value,
                    tag: figured.then_some(ProvKind::Engine),
                    bad: false,
                }),
            );
        });
    });
    ui.add_space(8.0);
}

fn draw_destination(ui: &mut Ui, rows: &[Made]) {
    side_title(ui, super::side_label(JournalSide::Destination));
    sheet::lines(
        ui,
        &DESTINATION,
        rows.len(),
        |_| false,
        |ui, r, c| {
            let Some(row) = rows.get(r) else {
                return;
            };
            let text = match c {
                0 => r.saturating_add(1).to_string(),
                1 => row.item.clone(),
                2 => row.godown.clone(),
                3 => row.qty.clone(),
                4 => row.percent.clone(),
                5 => row.rate.clone(),
                _amount => row.amount.clone(),
            };
            cell_text(ui, &text);
        },
    );
    ui.add_space(8.0);
}

/// The additional cost rows: each a ledger box and an amount box, `focused` the row the keyboard
/// is on, `ledger_at` and `amount_at` the boxes of row `r` (the manufacturing form's, or a
/// manufacturing journal's in alteration, round s34).
pub(super) fn cost_rows(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    (base, key): (Id, &str),
    rows: &mut [AddRow],
    focused: Option<usize>,
    ledger_at: impl Fn(usize) -> JournalField,
    amount_at: impl Fn(usize) -> JournalField,
) {
    let count = rows.len();
    sheet::lines(
        ui,
        &ADDITIONAL,
        count,
        |r| focused == Some(r),
        |ui, r, c| {
            let Some(row) = rows.get_mut(r) else {
                return;
            };
            let n = r.saturating_add(1);
            match c {
                0 => cell_text(ui, &n.to_string()),
                1 => {
                    let hint = if row.is_blank() {
                        "Next ledger, or Enter on empty to end the list"
                    } else {
                        ""
                    };
                    field(
                        ui,
                        cx,
                        base.with((key, "ledger", r)),
                        ledger_at(r),
                        &mut row.ledger_text,
                        (&format!("Ledger, row {n}"), hint),
                        false,
                    );
                }
                _amount => {
                    // Not being typed, the amount is written as the mock writes it, `800.00`
                    // (round s53); the row keeps the typed text, which the parser reads.
                    let at = amount_at(r);
                    match crate::ui::format::grouped_text(&row.amount_text) {
                        Some(mut copy) if cx.focus != at => field(
                            ui,
                            cx,
                            base.with((key, "amount", r)),
                            at,
                            &mut copy,
                            (&format!("Amount, row {n}"), ""),
                            true,
                        ),
                        Some(_) | None => field(
                            ui,
                            cx,
                            base.with((key, "amount", r)),
                            at,
                            &mut row.amount_text,
                            (&format!("Amount, row {n}"), ""),
                            true,
                        ),
                    };
                }
            }
        },
    );
}
