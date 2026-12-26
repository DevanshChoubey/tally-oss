//! The Stock Item Allocations panel on the screen (round s25): its keys and its drawing. The
//! rules are in the `allocation` module.

use super::allocation::{
    AllocColumn, AllocPanel, AllocRow, BatchHit, alloc_columns, allocated_qty, asks_allocations,
    search_batches, search_godowns,
};
use super::create::CreateFor;
use super::{Field, InvoiceKind, ItemInvoiceScreen, Step, parse_decimal};
use crate::screens::batch_expiry;
use crate::screens::voucher_entry::parse_entry_date;
use crate::screens::voucher_sheet::{self as sheet, InputSpec, Look};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_2};
use crate::ui::keycap::keycap;
use crate::ui::{bold_font, kind, para_text, tokens};
use egui::{Area, Frame, Id, Key, Margin, Order, RichText, Stroke, Ui, pos2};
use ledgerly_model::{Masters, StockItem};

/// The column after `current` in a row, skipping the dates of an existing batch; `None` after
/// the last.
fn next_column(
    columns: &[AllocColumn],
    current: AllocColumn,
    existing_batch: bool,
) -> Option<AllocColumn> {
    let at = columns.iter().position(|c| *c == current)?;
    columns
        .iter()
        .skip(at.saturating_add(1))
        .copied()
        .find(|c| !(existing_batch && matches!(c, AllocColumn::Mfg | AllocColumn::Expiry)))
}

/// What the list under the box being typed offers: its labels and caption.
struct ListOffer {
    caption: String,
    labels: Vec<String>,
}

impl ItemInvoiceScreen {
    /// The open Stock Item Allocations panel, if any.
    #[must_use]
    pub fn allocating(&self) -> Option<AllocPanel> {
        self.alloc
    }

    /// The stock item of line `line`, if one is chosen.
    fn line_item<'a>(&self, masters: &'a Masters, line: usize) -> Option<&'a StockItem> {
        self.draft
            .rows
            .get(line)
            .and_then(|r| r.item)
            .and_then(|id| masters.stock_items.get(&id))
    }

    /// `true` when line `line` opens Stock Item Allocations (more than one godown, or an item
    /// kept in batches).
    pub(super) fn line_asks_allocations(&self, masters: &Masters, line: usize) -> bool {
        self.line_item(masters, line)
            .is_some_and(|item| asks_allocations(masters, item))
    }

    /// Opens the panel for stock line `line` when it asks for allocations; else the keyboard
    /// goes on as before.
    pub(super) fn open_allocation(&mut self, masters: &Masters, line: usize) -> Step {
        let Some(item) = self.line_item(masters, line) else {
            return Step::Next;
        };
        if !asks_allocations(masters, item) {
            return Step::Next;
        }
        let first = alloc_columns(masters, item)
            .first()
            .copied()
            .unwrap_or(AllocColumn::Qty);
        let Some(row) = self.draft.rows.get_mut(line) else {
            return Step::Stay;
        };
        if row.allocations.last().is_none_or(|r| !r.is_blank()) {
            row.allocations.push(AllocRow::default());
        }
        self.alloc = Some(AllocPanel {
            line,
            row: 0,
            column: first,
            pick: 0,
        });
        self.focus_pending = true;
        Step::Stay
    }

    /// Enter in the panel: picks the godown or batch, takes a date or the quantity, or ends the
    /// list on a blank row. Returns where the invoice's keyboard goes when the panel closes.
    pub(super) fn submit_alloc(&mut self, masters: &Masters) -> Step {
        let Some(panel) = self.alloc else {
            return Step::Stay;
        };
        let Some(item) = self.line_item(masters, panel.line) else {
            self.alloc = None;
            return Step::Stay;
        };
        let columns = alloc_columns(masters, item);
        let Some(alloc) = self
            .draft
            .rows
            .get(panel.line)
            .and_then(|r| r.allocations.get(panel.row))
            .cloned()
        else {
            self.alloc = None;
            return Step::Stay;
        };
        if alloc.is_blank() && columns.first() == Some(&panel.column) {
            return self.alloc_end_of_list(masters, panel);
        }
        let done = match panel.column {
            AllocColumn::Godown => self.alloc_pick_godown(masters, panel, &alloc),
            AllocColumn::Batch => self.alloc_pick_batch(masters, item, panel, &alloc),
            AllocColumn::Mfg => check_date(&alloc.mfg_text, "Mfg date"),
            AllocColumn::Expiry => {
                let read = batch_expiry::expiry_date(&alloc.mfg_text, &alloc.expiry_text);
                if let Some(a) = self.alloc_row_mut(panel) {
                    batch_expiry::settle(&alloc.mfg_text, &mut a.expiry_text);
                }
                read.map(|_| ())
                    .map_err(|e| format!("Expiry date: {}", crate::i18n::stopped(&e)))
            }
            AllocColumn::Qty => parse_decimal(&alloc.qty_text)
                .map(|_| ())
                .map_err(|e| format!("Quantity: {}", crate::i18n::stopped(&e))),
        };
        if let Err(message) = done {
            self.fail(message);
            return Step::Stay;
        }
        let existing = self
            .draft
            .rows
            .get(panel.line)
            .and_then(|r| r.allocations.get(panel.row))
            .is_some_and(|a| a.batch.is_some());
        if let Some(column) = next_column(&columns, panel.column, existing) {
            self.alloc = Some(AllocPanel {
                column,
                pick: 0,
                ..panel
            });
        } else {
            let next = panel.row.saturating_add(1);
            if let Some(row) = self.draft.rows.get_mut(panel.line)
                && next >= row.allocations.len()
            {
                row.allocations.push(AllocRow::default());
            }
            self.alloc = Some(AllocPanel {
                row: next,
                column: columns.first().copied().unwrap_or(AllocColumn::Qty),
                pick: 0,
                ..panel
            });
        }
        self.focus_pending = true;
        Step::Stay
    }

    /// Enter in the godown box: the typed godown, or the highlighted one in the list.
    fn alloc_pick_godown(
        &mut self,
        masters: &Masters,
        panel: AllocPanel,
        alloc: &AllocRow,
    ) -> Result<(), String> {
        let kept = alloc.godown.filter(|g| {
            masters
                .godowns
                .get(g)
                .is_some_and(|m| m.name == alloc.godown_text)
        });
        let hit = match kept {
            Some(id) => Some((id, alloc.godown_text.clone())),
            None => search_godowns(masters, &alloc.godown_text)
                .into_iter()
                .nth(panel.pick)
                .map(|h| (h.id, h.name)),
        };
        let (id, name) =
            hit.ok_or_else(|| "No godown matches. Press Alt+C to create it.".to_owned())?;
        if let Some(a) = self.alloc_row_mut(panel) {
            a.godown = Some(id);
            a.godown_text = name;
        }
        Ok(())
    }

    /// Enter in the batch box: the highlighted batch, or New Number with the typed name.
    fn alloc_pick_batch(
        &mut self,
        masters: &Masters,
        item: &StockItem,
        panel: AllocPanel,
        alloc: &AllocRow,
    ) -> Result<(), String> {
        let kept = alloc.batch.filter(|b| {
            masters
                .batches
                .get(b)
                .is_some_and(|m| m.item == item.id && m.name == alloc.batch_text)
        });
        let choice = match kept {
            Some(id) => BatchHit::Existing(id, alloc.batch_text.clone()),
            None => search_batches(masters, item, &alloc.batch_text)
                .into_iter()
                .nth(panel.pick)
                .unwrap_or(BatchHit::NewNumber),
        };
        let name = alloc.batch_text.trim().to_owned();
        let picked = match choice {
            BatchHit::Existing(id, name) => (Some(id), name),
            BatchHit::NewNumber if name.is_empty() => {
                return Err(crate::i18n::t("s111.alloc.batch_first"));
            }
            BatchHit::NewNumber => match masters
                .batches
                .values()
                .find(|b| b.item == item.id && b.name.eq_ignore_ascii_case(&name))
            {
                Some(b) => (Some(b.id), b.name.clone()),
                None => (None, name),
            },
        };
        if let Some(a) = self.alloc_row_mut(panel) {
            a.batch = picked.0;
            a.batch_text = picked.1;
            if a.batch.is_some() {
                a.mfg_text.clear();
                a.expiry_text.clear();
            }
        }
        Ok(())
    }

    /// What to say of the batches line `line` of a sales invoice sells from, when the expiry date
    /// recorded for one is before the invoice's date. Nothing on any other invoice.
    fn sold_past_expiry(&self, masters: &Masters, line: usize) -> Vec<String> {
        let (InvoiceKind::Sales, Ok(on), Some(row)) = (
            self.draft.kind,
            parse_entry_date(&self.draft.date_text, self.fy),
            self.draft.rows.get(line),
        ) else {
            return Vec::new();
        };
        batch_expiry::past_expiry(masters, row.allocations.iter().filter_map(|a| a.batch), on)
    }

    /// The allocation row the panel points at.
    fn alloc_row_mut(&mut self, panel: AllocPanel) -> Option<&mut AllocRow> {
        self.draft
            .rows
            .get_mut(panel.line)
            .and_then(|r| r.allocations.get_mut(panel.row))
    }

    /// Enter on a blank row (End of List): the line's quantity becomes the sum of the rows and
    /// the keyboard goes on to the rate, or the screen says what is wrong.
    fn alloc_end_of_list(&mut self, masters: &Masters, panel: AllocPanel) -> Step {
        let Some(item) = self.line_item(masters, panel.line).cloned() else {
            self.alloc = None;
            return Step::Stay;
        };
        let Some(row) = self.draft.rows.get_mut(panel.line) else {
            self.alloc = None;
            return Step::Stay;
        };
        match allocated_qty(masters, &item, &row.allocations) {
            Err(reason) => {
                self.fail(format!(
                    "Line {}: {}.",
                    panel.line.saturating_add(1),
                    crate::i18n::unstopped(&reason)
                ));
                Step::Stay
            }
            Ok(None) => {
                self.fail(crate::i18n::t("s111.alloc.none"));
                Step::Stay
            }
            Ok(Some(sum)) => {
                row.allocations.retain(|r| !r.is_blank());
                row.qty_text = sum.normalize().to_string();
                self.alloc = None;
                Step::Goto(self.after_quantity(panel.line))
            }
        }
    }

    /// Esc in the panel: closes it and keeps what was typed; the keyboard goes back to the item.
    pub(super) fn close_alloc(&mut self) {
        if let Some(panel) = self.alloc.take() {
            self.move_to(Field::Item(panel.line));
        }
    }

    /// Typing in the godown or batch box un-picks what was picked there.
    fn alloc_typed(&mut self, panel: AllocPanel, column: AllocColumn) {
        if let Some(a) = self.alloc_row_mut(panel) {
            match column {
                AllocColumn::Godown => a.godown = None,
                AllocColumn::Batch => a.batch = None,
                AllocColumn::Mfg | AllocColumn::Expiry | AllocColumn::Qty => {}
            }
        }
        self.alloc = Some(AllocPanel { pick: 0, ..panel });
    }

    /// What the list under the box being typed offers, if anything.
    fn alloc_offer(&self, masters: &Masters, panel: AllocPanel) -> Option<ListOffer> {
        let tr = crate::i18n::current();
        let alloc = self
            .draft
            .rows
            .get(panel.line)
            .and_then(|r| r.allocations.get(panel.row))?;
        match panel.column {
            AllocColumn::Godown if alloc.godown.is_none() => Some(ListOffer {
                caption: tr.lit("Godowns"),
                labels: search_godowns(masters, &alloc.godown_text)
                    .into_iter()
                    .map(|h| h.name)
                    .collect(),
            }),
            AllocColumn::Batch if alloc.batch.is_none() => {
                let item = self.line_item(masters, panel.line)?;
                Some(ListOffer {
                    caption: tr.lit("Batches"),
                    labels: search_batches(masters, item, &alloc.batch_text)
                        .into_iter()
                        .map(|h| match h {
                            BatchHit::Existing(_, name) => name,
                            BatchHit::NewNumber => tr.lit("New Number"),
                        })
                        .collect(),
                })
            }
            AllocColumn::Godown
            | AllocColumn::Batch
            | AllocColumn::Mfg
            | AllocColumn::Expiry
            | AllocColumn::Qty => None,
        }
    }

    /// Up and Down move the highlight in the list.
    fn alloc_arrows(&mut self, ui: &Ui, panel: AllocPanel, hits: usize) {
        let (down, up) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            )
        });
        if down || up {
            let last = hits.saturating_sub(1);
            let pick = if down {
                panel.pick.saturating_add(1).min(last)
            } else {
                panel.pick.saturating_sub(1)
            };
            self.alloc = Some(AllocPanel { pick, ..panel });
        }
    }

    /// Draws the panel over the sheet and takes its keys. Nothing else on the screen takes keys
    /// while it is open (`draw` checks [`ItemInvoiceScreen::allocating`]).
    pub(super) fn draw_allocation(&mut self, ui: &Ui, masters: &Masters) {
        let Some(panel) = self.alloc else {
            return;
        };
        let Some(item) = self.line_item(masters, panel.line).cloned() else {
            self.alloc = None;
            return;
        };
        let tr = &crate::i18n::current();
        let columns = alloc_columns(masters, &item);
        let unit = masters
            .units
            .get(&item.unit)
            .map_or_else(String::new, |u| u.symbol.clone());
        let width = if columns.len() > 2 { 640.0 } else { 480.0 };
        let anchor = self.shown.sheet.map_or(pos2(320.0, 220.0), |s| {
            pos2(s.right() - width - 40.0, s.top() + 150.0)
        });
        let offer = self.alloc_offer(masters, panel);
        self.alloc_arrows(ui, panel, offer.as_ref().map_or(0, |o| o.labels.len()));
        let panel = self.alloc.unwrap_or(panel);
        let want_focus = std::mem::take(&mut self.focus_pending);
        let base = Id::unique("stock-item-allocations");
        let mut events = GridEvents::default();
        let tok = tokens(ui);
        let look = kind(ui);
        Area::new(base)
            .order(Order::Foreground)
            .fade_in(false)
            .fixed_pos(anchor)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(tok.surface)
                    .stroke(Stroke::new(border_width(look), tok.border_strong))
                    .corner_radius(RADIUS_M)
                    .shadow(shadow_2(look))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        alloc_heading(ui, &item.name);
                        let batched = columns.contains(&AllocColumn::Batch);
                        let (help, end) = if batched {
                            ("invoice.alloc.help_batches", "invoice.alloc.end_batches")
                        } else {
                            ("invoice.alloc.help", "invoice.alloc.end")
                        };
                        ui.label(para_text(&tr.t(help), TEXT_META, tok.text_2));
                        ui.add_space(8.0);
                        egui::Grid::new(base.with("grid"))
                            .num_columns(columns.len())
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                for column in &columns {
                                    ui.label(para_text(
                                        &column_heading(*column, &unit),
                                        TEXT_META,
                                        tok.text_2,
                                    ));
                                }
                                ui.end_row();
                                let wide = columns.len() > 2;
                                self.alloc_rows(
                                    ui,
                                    masters,
                                    base,
                                    panel,
                                    &columns,
                                    want_focus,
                                    wide,
                                    &mut events,
                                );
                            });
                        batch_expiry::draw(ui, &self.sold_past_expiry(masters, panel.line));
                        ui.add_space(6.0);
                        ui.label(para_text(&tr.t(end), TEXT_META, tok.text_3));
                    });
            });
        self.alloc_settle(ui, masters, panel, base, offer.as_ref(), events);
    }

    /// The input rows of the panel, one per allocation.
    #[expect(
        clippy::too_many_arguments,
        reason = "the frame's drawing state, passed down from draw_allocation"
    )]
    fn alloc_rows(
        &mut self,
        ui: &mut Ui,
        masters: &Masters,
        base: Id,
        panel: AllocPanel,
        columns: &[AllocColumn],
        want_focus: bool,
        wide: bool,
        events: &mut GridEvents,
    ) {
        let rows_len = self
            .draft
            .rows
            .get(panel.line)
            .map_or(0, |r| r.allocations.len());
        for n in 0..rows_len {
            let Some(alloc) = self
                .draft
                .rows
                .get_mut(panel.line)
                .and_then(|r| r.allocations.get_mut(n))
            else {
                continue;
            };
            let existing = alloc.batch.and_then(|b| masters.batches.get(&b));
            for column in columns {
                let here = n == panel.row && *column == panel.column;
                let shown_date = match (column, existing) {
                    (AllocColumn::Mfg, Some(b)) => Some(b.mfg),
                    (AllocColumn::Expiry, Some(b)) => Some(b.expiry),
                    _ => None,
                };
                if let Some(date) = shown_date {
                    let tok = tokens(ui);
                    let text = date.map_or_else(String::new, crate::ui::format::date);
                    ui.label(para_text(&text, TEXT_META, tok.text_2));
                    continue;
                }
                let (text, label) = match column {
                    AllocColumn::Godown => (&mut alloc.godown_text, "Godown"),
                    AllocColumn::Batch => (&mut alloc.batch_text, "Batch"),
                    AllocColumn::Mfg => (&mut alloc.mfg_text, "Mfg date"),
                    AllocColumn::Expiry => (&mut alloc.expiry_text, "Expiry date"),
                    AllocColumn::Qty => (&mut alloc.qty_text, "Quantity"),
                };
                let resp = alloc_input(ui, base.with((label, n)), text, *column, wide);
                crate::ui::a11y::name(
                    ui,
                    &resp,
                    egui::Role::TextInput,
                    &format!("{label} {}", n.saturating_add(1)),
                );
                if want_focus && here {
                    resp.request_focus();
                }
                if here && matches!(column, AllocColumn::Godown | AllocColumn::Batch) {
                    events.list_rect = Some(resp.rect);
                }
                if resp.changed() && matches!(column, AllocColumn::Godown | AllocColumn::Batch) {
                    events.typed = Some(*column);
                }
                if resp.gained_focus() {
                    events.focus_to = Some((n, *column));
                }
                let enter = ui.ctx().input(|i| i.key_pressed(Key::Enter));
                if resp.lost_focus() && enter {
                    events.submit = true;
                }
            }
            ui.end_row();
        }
    }

    /// Applies what happened in the panel this frame: focus moves, the list, Esc and Enter.
    fn alloc_settle(
        &mut self,
        ui: &Ui,
        masters: &Masters,
        panel: AllocPanel,
        base: Id,
        offer: Option<&ListOffer>,
        mut events: GridEvents,
    ) {
        if let Some((row, column)) = events.focus_to {
            self.alloc = Some(AllocPanel {
                row,
                column,
                ..panel
            });
        }
        if let (Some(column), Some(open)) = (events.typed, self.alloc) {
            self.alloc_typed(open, column);
        }
        if let (Some(rect), Some(offer)) = (events.list_rect, offer)
            && !offer.labels.is_empty()
        {
            let pick = self.alloc.map_or(0, |open| open.pick);
            let (_, clicked) = sheet::type_ahead(
                ui,
                base.with("list"),
                rect,
                &offer.caption,
                &offer.labels,
                pick,
            );
            if let (Some(j), Some(open)) = (clicked, self.alloc) {
                self.alloc = Some(AllocPanel { pick: j, ..open });
                events.submit = true;
            }
        }
        // Alt+C in the godown box: the godown's own form, on top (round s110).
        if let Some(open) = self.alloc
            && open.column == AllocColumn::Godown
            && ui
                .ctx()
                .input_mut(|i| super::consume_exact(i, Key::C, egui::Modifiers::ALT))
        {
            self.begin_create_for(CreateFor::Godown {
                line: open.line,
                row: open.row,
            });
            ui.ctx().request_repaint();
            return;
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.close_alloc();
            return;
        }
        if events.submit {
            self.notice = None;
            if let Step::Goto(field) = self.submit_alloc(masters) {
                self.move_to(field);
            }
        }
        ui.ctx().request_repaint();
    }
}

/// A typed date is empty or a real date in DD-MM-YYYY (the same check the save makes).
fn check_date(text: &str, label: &str) -> Result<(), String> {
    super::allocation::parse_full_date(text)
        .map(|_| ())
        .map_err(|e| format!("{label}: {}", crate::i18n::stopped(&e)))
}

/// The heading of a panel column.
fn column_heading(column: AllocColumn, unit: &str) -> String {
    let tr = crate::i18n::current();
    match column {
        AllocColumn::Godown => tr.lit("Godown"),
        AllocColumn::Batch => tr.lit("Batch"),
        AllocColumn::Mfg => tr.lit("Mfg date"),
        AllocColumn::Expiry => tr.lit("Expiry date"),
        AllocColumn::Qty => format!("{} ({unit})", tr.lit("Quantity")),
    }
}

/// What the panel's rows reported this frame.
#[derive(Default)]
struct GridEvents {
    submit: bool,
    typed: Option<AllocColumn>,
    focus_to: Option<(usize, AllocColumn)>,
    list_rect: Option<egui::Rect>,
}

/// The panel's title with its Esc key.
fn alloc_heading(ui: &mut Ui, item_name: &str) {
    let tok = tokens(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::tf(
                "invoice.alloc.title",
                &[("item", item_name)],
            ))
            .font(bold_font(ui, TEXT_BODY))
            .color(tok.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            keycap(ui, "Esc");
        });
    });
}

/// One boxed input of the panel. With two columns: 300 px for the godown, 140 px for the
/// quantity; with more: 170 px for a name, 110 px for a date or a quantity.
fn alloc_input(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    column: AllocColumn,
    wide: bool,
) -> egui::Response {
    let numeric = column == AllocColumn::Qty;
    let width = match (column, wide) {
        (AllocColumn::Godown | AllocColumn::Batch, false) => 300.0,
        (AllocColumn::Godown | AllocColumn::Batch, true) => 170.0,
        (AllocColumn::Mfg | AllocColumn::Expiry | AllocColumn::Qty, false) => 140.0,
        (AllocColumn::Mfg | AllocColumn::Expiry | AllocColumn::Qty, true) => 110.0,
    };
    sheet::input(
        ui,
        text,
        &InputSpec {
            id,
            hint: "",
            look: Look::Boxed,
            numeric,
            invalid: false,
            bad_ink: false,
            width: Some(width),
        },
    )
}
