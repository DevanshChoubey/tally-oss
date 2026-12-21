//! Drawing the stock journal to the mock's `SCREENS['stock-journal']`: the page head, then one
//! sheet with the date, the Source (Consumption) table and its total, the Destination
//! (Production) table and its total, and the foot with the narration and the notice.

use egui::{Id, Key, Modifiers, Rect, Ui};
use ledgerly_core::format::format_inr;
use ledgerly_model::validate::JournalTotals;
use ledgerly_model::{JournalSide, Masters};

use super::draft::{asks_godown, row_amount, side_label};
use super::manufacture::MfgField;
use super::{JournalField, JournalNotice, StockJournalScreen};
use crate::ScreenAction;
use crate::keymap::Action;
use crate::screens::save_gate::{Gate, save_button};
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look, Total};
use crate::theme::{TEXT_BODY, TEXT_H2};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::ProvKind;
use crate::ui::{bold_font, para_text, tokens};

/// What one column of a side's table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Number,
    Item,
    Godown,
    Batch,
    Mfg,
    Expiry,
    Qty,
    Cost,
    Rate,
    Amount,
}

/// The columns of a side: the item, the godown (a company with more than one godown), the batch
/// with the Mfg and Expiry dates when a row's item is kept in batches and tracks them (round
/// s27), the quantity, rate and amount.
fn columns(godown: bool, (batch, mfg, expiry): (bool, bool, bool), cost: bool) -> Vec<(Col, Cell)> {
    let mut cols = vec![
        (Col::text("#", 36.0), Cell::Number),
        (Col::rest("Item"), Cell::Item),
    ];
    if godown {
        cols.push((Col::text("Godown", 170.0), Cell::Godown));
    }
    if batch {
        cols.push((Col::text("Batch", 205.0), Cell::Batch));
    }
    if mfg {
        cols.push((Col::text("Mfg date", 130.0), Cell::Mfg));
    }
    if expiry {
        cols.push((Col::text("Expiry date", 130.0), Cell::Expiry));
    }
    cols.push((Col::num("Quantity", 130.0), Cell::Qty));
    if cost {
        cols.push((Col::num("% of Cost", 110.0), Cell::Cost));
    }
    cols.push((Col::num("Rate", 130.0), Cell::Rate));
    cols.push((Col::num("Amount", 150.0), Cell::Amount));
    cols
}

/// What the empty row at the end of a side says.
const NEXT_ITEM_HINT: &str = "Next item, or Enter on empty to end the list";

/// What the widgets reported this frame, applied after drawing.
pub(super) enum Event {
    Focus(JournalField),
    Typed,
    Submit(JournalField),
    Pick(usize),
}

/// The state shared by the fields of one frame.
pub(super) struct Cx<'a> {
    want: Option<JournalField>,
    pub(super) focus: JournalField,
    events: &'a mut Vec<Event>,
    anchor: &'a mut Option<Rect>,
}

/// One text box of the sheet.
pub(super) fn field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    id: Id,
    at: JournalField,
    text: &mut String,
    (name, hint): (&str, &str),
    numeric: bool,
) -> egui::Response {
    let response = sheet::input(
        ui,
        text,
        &InputSpec {
            id,
            hint,
            look: Look::Cell,
            numeric,
            invalid: false,
            bad_ink: false,
            width: None,
        },
    );
    crate::ui::a11y::name(ui, &response, egui::accesskit::Role::TextInput, name);
    if cx.want == Some(at) {
        response.request_focus();
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        cx.events.push(Event::Focus(at));
    }
    if cx.focus == at {
        *cx.anchor = Some(response.rect);
    }
    if response.lost_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter)) {
        cx.events.push(Event::Submit(at));
    }
    if response.changed() {
        cx.events.push(Event::Typed);
    }
    response
}

/// A cell of further allocation `k` of row `r`'s line: its godown and quantity are typed, its
/// batch is kept as saved, the rate is the line's (round s34, mock `stock-journal.alter-godowns`).
fn spread_cell(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    base: Id,
    (side, r, k, made): (JournalSide, usize, usize, bool),
    row: &mut super::JournalRow,
    cell: Cell,
    unit: Option<&String>,
) {
    let rate = row.rate_text.clone();
    let Some(a) = row.more.get_mut(k) else {
        return;
    };
    let id = |what: &str| base.with((what, side_index(side), r, k));
    match cell {
        Cell::Number | Cell::Mfg | Cell::Expiry | Cell::Batch | Cell::Cost => {}
        Cell::Item => cell_text(
            ui,
            &crate::i18n::lit("allocation of line {n}")
                .replace("{n}", &r.saturating_add(1).to_string()),
        ),
        Cell::Godown => {
            field(
                ui,
                cx,
                id("spread-godown"),
                JournalField::SpreadGodown(side, r, k),
                &mut a.godown_text,
                ("Godown", ""),
                false,
            );
        }
        Cell::Qty => {
            if let Some(unit) = unit.filter(|u| !u.is_empty()) {
                cell_text(ui, unit);
            }
            field(
                ui,
                cx,
                id("spread-qty"),
                JournalField::SpreadQty(side, r, k),
                &mut a.qty_text,
                ("Quantity", ""),
                true,
            );
        }
        // A manufacturing journal's Destination rate is the engine's, not typed.
        Cell::Rate if made => cell_text(ui, &rate),
        // The allocation's own rate (round s34, mock `stock-journal.alter-alloc-rate`): empty
        // reads the line's rate, shown as the box's hint.
        Cell::Rate => {
            rate_field(
                ui,
                cx,
                id("spread-rate"),
                JournalField::SpreadRate(side, r, k),
                &mut a.rate_text,
                ("Rate", &rate),
            );
        }
        Cell::Amount => cell_text(
            ui,
            &crate::screens::godown_spread::spread_amount_text(a, &rate),
        ),
    }
}

/// A rate box: the typed text while the keyboard is on it, otherwise the rate as the mock writes
/// one that is not being typed, `5,400.00` (`grouped_text`: commas and padded decimals, the digits
/// unchanged; round s52, mock `stock-journal.alter` and `stock-note.alter`). The draft keeps the
/// typed text, which the parser reads.
fn rate_field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    id: Id,
    at: JournalField,
    text: &mut String,
    (name, hint): (&str, &str),
) -> egui::Response {
    let hint = crate::ui::format::grouped_text(hint).unwrap_or_else(|| hint.to_owned());
    match crate::ui::format::grouped_text(text) {
        Some(mut copy) if cx.focus != at => field(ui, cx, id, at, &mut copy, (name, &hint), true),
        Some(_) | None => field(ui, cx, id, at, text, (name, &hint), true),
    }
}

/// A cell of plain text in the quiet ink.
pub(super) fn cell_text(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_BODY, t.text_2));
}

impl StockJournalScreen {
    /// Draws the screen and runs its keys. Returns `Pop` when the screen closes.
    #[allow(
        clippy::too_many_lines,
        reason = "one block per part of the sheet, top to bottom"
    )]
    pub(super) fn draw(&mut self, ui: &mut Ui, masters: &Masters) -> ScreenAction {
        let tr = crate::i18n::current();
        let base = ui.scope_id().with("stock-journal");
        let busy = self.posting.is_some();
        let mut labels = self.picker_labels(masters);
        let mut action = ScreenAction::Stay;
        if !busy {
            action = self.read_keys(ui, masters, labels.len());
            labels = self.picker_labels(masters);
        }
        // An alteration the engine took closes the screen: back to where it was opened from.
        if self.alteration.as_ref().is_some_and(|a| a.saved) {
            return ScreenAction::Pop;
        }
        // In alteration the title names the type and number (mock `stock-journal.alter`).
        let (title, number) = self.heading(&tr);
        let subtitle = crate::Screen::subtitle(self, &tr);
        let save_key = self.keymap.shortcut_label(Action::Save);
        let mut events = Vec::new();
        let mut anchor = None;
        let mut save_clicked = false;
        let gate = match self.manufacture() {
            Some(_) if self.mfg_refused(masters) => Gate::Shut(String::new()),
            Some(_) => Gate::Open,
            None => self.extras.gate.shown().clone(),
        };
        let want = self.focus_pending.then_some(self.focus);
        let focus = self.focus;
        if self.confirm_discard {
            let answer = crate::ui::ask::ask_discard(ui, &tr);
            if answer.yes {
                return ScreenAction::Pop;
            }
            self.confirm_discard = !answer.no;
        }
        ui.add_enabled_ui(!busy && !self.confirm_discard, |ui| {
            page_head_numbered(ui, &title, number.as_deref(), subtitle.as_deref(), |ui| {
                save_clicked = save_button(ui, &gate, save_key.as_deref());
            });
            let mut cx = Cx {
                want,
                focus,
                events: &mut events,
                anchor: &mut anchor,
            };
            // The sheet scrolls when it is taller than the window (the mock scrolls its page), so
            // the narration and the note at its foot are never cut off.
            sheet::scroll(ui, sheet::ITEMS_MIN_WIDTH, |ui| {
                sheet::sheet(ui, |ui| {
                    if self.mfg.is_some() {
                        self.draw_mfg(ui, base, masters, &mut cx);
                    } else {
                        self.draw_date(ui, base, &mut cx);
                        for side in [JournalSide::Source, JournalSide::Destination] {
                            self.draw_side(ui, base, masters, side, &mut cx);
                            // A manufacturing journal in alteration: its additional costs
                            // between the Source and the Destination (round s34, mock
                            // `stock-journal.alter-mfg-additional`).
                            if side == JournalSide::Source && self.draft.worked_out {
                                self.draw_additional(ui, base, &mut cx);
                            }
                        }
                    }
                    // A manufacturing journal in alteration says what it is (round s53, mock
                    // `stock-journal.alter-mfg`).
                    let note = self.mfg_note(masters).or_else(|| {
                        self.draft.worked_out.then(|| {
                            (
                                false,
                                crate::i18n::lit(
                                    "A manufacturing journal: each co-product, by-product or \
                                     scrap line takes its % of the cost and the primary item the \
                                     rest. The engine works the Destination out again when \
                                     Ctrl+A saves; until then its figures show as a dash.",
                                ),
                            )
                        })
                    });
                    let batches = [JournalSide::Source, JournalSide::Destination]
                        .iter()
                        .flat_map(|&side| self.draft.rows(side))
                        .any(|r| super::draft::batch_item(masters, r).is_some());
                    self.draw_foot(ui, base, &mut cx, (note.as_ref(), batches));
                });
            });
        });
        if let Some(anchor) = anchor
            && !labels.is_empty()
        {
            let caption = match self.focus {
                JournalField::Godown(..) | JournalField::Mfg(MfgField::Godown) => "Godowns",
                JournalField::Batch(..) => "Batches",
                JournalField::Mfg(MfgField::AddLedger(_)) | JournalField::AddLedger(_) => "Ledgers",
                JournalField::Mfg(
                    MfgField::Product
                    | MfgField::Bom
                    | MfgField::Qty
                    | MfgField::Rate(_)
                    | MfgField::AddAmount(_),
                )
                | JournalField::Date
                | JournalField::Number
                | JournalField::Item(..)
                | JournalField::BatchMfg(..)
                | JournalField::BatchExpiry(..)
                | JournalField::Qty(..)
                | JournalField::Rate(..)
                | JournalField::Cost(..)
                | JournalField::SpreadGodown(..)
                | JournalField::SpreadQty(..)
                | JournalField::SpreadRate(..)
                | JournalField::AddAmount(_)
                | JournalField::Narration => "Stock items",
            };
            let (_, clicked) = sheet::type_ahead(
                ui,
                base.with("list"),
                anchor,
                &tr.lit(caption),
                &labels,
                self.pick,
            );
            if let Some(j) = clicked {
                events.push(Event::Pick(j));
            }
        }
        self.focus_pending = false;
        if save_clicked {
            self.save(masters);
        }
        let before = self.focus;
        let had_events = !events.is_empty();
        self.keyboard_on = events.iter().find_map(|e| match e {
            Event::Focus(at) => Some(*at),
            Event::Typed | Event::Submit(_) | Event::Pick(_) => None,
        });
        for event in events {
            match event {
                Event::Focus(at) => {
                    if self.focus != at {
                        self.focus = at;
                        self.pick = 0;
                    }
                }
                Event::Typed => self.forget_picks(),
                Event::Submit(at) => self.submit(masters, at),
                Event::Pick(j) => {
                    self.pick = j;
                    let at = self.focus;
                    self.submit(masters, at);
                }
            }
        }
        if had_events || self.focus != before {
            ui.ctx().request_repaint();
        }
        action
    }

    /// Typing in an item or godown box forgets what was picked there.
    fn forget_picks(&mut self) {
        self.pick = 0;
        match self.focus {
            JournalField::Item(side, i) => {
                if let Some(row) = self.draft.rows_mut(side).get_mut(i)
                    && row.item.is_some()
                {
                    row.item = None;
                }
            }
            JournalField::Godown(side, i) => {
                if let Some(row) = self.draft.rows_mut(side).get_mut(i)
                    && row.godown.is_some()
                {
                    row.godown = None;
                }
            }
            JournalField::Batch(side, i) => {
                if let Some(row) = self.draft.rows_mut(side).get_mut(i)
                    && row.batch.is_some()
                {
                    row.batch = None;
                }
            }
            JournalField::Mfg(f) => self.mfg_forget(f),
            JournalField::AddLedger(i) => {
                if let Some(r) = self.draft.additional.get_mut(i) {
                    r.ledger = None;
                }
            }
            JournalField::AddAmount(_)
            | JournalField::Date
            | JournalField::Number
            | JournalField::BatchMfg(..)
            | JournalField::BatchExpiry(..)
            | JournalField::Qty(..)
            | JournalField::Rate(..)
            | JournalField::Cost(..)
            | JournalField::SpreadGodown(..)
            | JournalField::SpreadQty(..)
            | JournalField::SpreadRate(..)
            | JournalField::Narration => {}
        }
        self.draft.keep_tails();
    }

    /// The keys the screen reads before its widgets: save, delete line, the list's Up and Down,
    /// Esc, and Y or N while it asks whether to discard.
    fn read_keys(&mut self, ui: &Ui, masters: &Masters, list_len: usize) -> ScreenAction {
        let escape_wanted = self.confirm_discard || self.is_typed();
        let (mut save, mut delete, mut up, mut down, mut escape, mut yes, mut no) =
            (false, false, false, false, false, false, false);
        let mut change_mode = false;
        ui.ctx().input_mut(|i| {
            // Ctrl+H is the product's Change Mode; it is read raw, before the boxes, so a focused
            // box never takes it as a key of its own.
            change_mode = !self.confirm_discard && i.consume_key(Modifiers::COMMAND, Key::H);
            if self.confirm_discard {
                yes = i.consume_key(Modifiers::NONE, Key::Y);
                no = i.consume_key(Modifiers::NONE, Key::N);
            }
            save = self.keymap.consume_action(i, Action::Save);
            delete = self.keymap.consume_action(i, Action::DeleteLine);
            if list_len > 0 {
                down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
                up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
            }
            if escape_wanted {
                escape = i.consume_key(Modifiers::NONE, Key::Escape);
            }
        });
        if yes {
            return ScreenAction::Pop;
        }
        if no || (escape && self.confirm_discard) {
            self.confirm_discard = false;
            return ScreenAction::Stay;
        }
        // "Discard?" waits for its own answer: Ctrl+A cannot save the voucher it is about.
        if self.confirm_discard {
            return ScreenAction::Stay;
        }
        if escape {
            self.confirm_discard = true;
        }
        if change_mode {
            self.toggle_manufacture();
            return ScreenAction::Stay;
        }
        if save {
            self.save(masters);
        }
        if delete {
            self.delete_line();
        }
        if down {
            self.pick = (self.pick + 1).min(list_len.saturating_sub(1));
        }
        if up {
            self.pick = self.pick.saturating_sub(1);
        }
        ScreenAction::Stay
    }

    /// The head: the date, and the Voucher no. box of a Manual or Automatic (Manual Override)
    /// type (round s40, mock `stock-journal.manual-override`).
    fn draw_date(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
        let boxed = self.shows_number_box();
        let hint = self.number_hint();
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                date_cell(ui, (total, base), cx, &mut self.draft.date_text, self.fy);
                if boxed {
                    sheet::fld(
                        ui,
                        total,
                        1,
                        |ui| sheet::caption(ui, &crate::i18n::lit("Voucher no."), None),
                        |ui| {
                            field(
                                ui,
                                cx,
                                base.with("number"),
                                JournalField::Number,
                                &mut self.number.text,
                                ("Voucher no.", ""),
                                false,
                            );
                            if let Some(hint) = &hint {
                                sheet::hint(ui, hint);
                            }
                        },
                    );
                }
            });
        });
    }

    /// The additional cost rows of a manufacturing journal in alteration (round s34).
    fn draw_additional(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
        super::draw_mfg::side_title(ui, "Additional Cost");
        let focused = match cx.focus {
            JournalField::AddLedger(i) | JournalField::AddAmount(i) => Some(i),
            JournalField::Date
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
            | JournalField::Narration
            | JournalField::Mfg(_) => None,
        };
        super::draw_mfg::cost_rows(
            ui,
            cx,
            (base, "alter-cost"),
            &mut self.draft.additional,
            focused,
            JournalField::AddLedger,
            JournalField::AddAmount,
        );
    }

    /// One side: its title, its table and its total.
    #[allow(
        clippy::too_many_lines,
        reason = "one block per column of the side's table"
    )]
    fn draw_side(
        &mut self,
        ui: &mut Ui,
        base: Id,
        masters: &Masters,
        side: JournalSide,
        cx: &mut Cx<'_>,
    ) {
        let t = tokens(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            ui.label(
                egui::RichText::new(crate::i18n::lit(side_label(side)))
                    .font(bold_font(ui, TEXT_H2))
                    .color(t.text),
            );
        });
        ui.add_space(6.0);
        // The batch columns, and each row's batch item with what it tracks (round s27).
        let tracks: Vec<(bool, bool, bool)> = self
            .draft
            .rows(side)
            .iter()
            .map(|r| {
                super::draft::batch_item(masters, r).map_or((false, false, false), |it| {
                    (true, it.track_mfg_date, it.use_expiry_dates)
                })
            })
            .collect();
        // A manufacturing journal in alteration: the Destination takes each row's % of Cost, and
        // its rates and amounts are the engine's, shown as saved until something changes, then as
        // a dash until saving works them out again (round s34, mock `stock-journal.alter-mfg`).
        let made = self.draft.worked_out && side == JournalSide::Destination;
        let saved_figures: Option<Vec<(String, String)>> = self
            .alteration
            .as_ref()
            .filter(|a| made && a.opened == self.draft)
            .map(|a| {
                a.stored
                    .inventory_lines
                    .iter()
                    .filter(|l| l.refs.side == Some(JournalSide::Destination))
                    .map(|l| {
                        // Written as the mock writes a rate not being typed, `7,429.00` (round
                        // s53; the source rates beside it are grouped since round s52).
                        let rate = crate::screens::stock_alter::decimal_text(l.rate.0);
                        (
                            crate::ui::format::grouped_text(&rate).unwrap_or(rate),
                            format_inr(l.amount),
                        )
                    })
                    .collect()
            });
        let layout = columns(
            asks_godown(masters),
            (
                tracks.iter().any(|t| t.0),
                tracks.iter().any(|t| t.1),
                tracks.iter().any(|t| t.2),
            ),
            made,
        );
        let cols: Vec<Col> = layout.iter().map(|(c, _)| *c).collect();
        // A new batch number reads "HS-02 · New Number" while its cell is not typed in.
        let new_numbers: Vec<Option<String>> = (0..self.draft.rows(side).len())
            .map(|i| self.draft.new_number_label(masters, side, i))
            .collect();
        // An existing batch's dates are its master's, shown and not typed here.
        let master_dates: Vec<Option<(String, String)>> = self
            .draft
            .rows(side)
            .iter()
            .map(|r| {
                let item = super::draft::batch_item(masters, r)?;
                let b =
                    crate::screens::batch_line::existing(masters, item, r.batch, &r.batch_text)?;
                let show = |d: Option<ledgerly_core::Date>| {
                    d.map_or_else(String::new, crate::ui::format::date)
                };
                Some((show(b.mfg), show(b.expiry)))
            })
            .collect();
        let focus = cx.focus;
        let focused = match cx.focus {
            JournalField::Item(s, i)
            | JournalField::Godown(s, i)
            | JournalField::Batch(s, i)
            | JournalField::BatchMfg(s, i)
            | JournalField::BatchExpiry(s, i)
            | JournalField::Qty(s, i)
            | JournalField::Rate(s, i)
            | JournalField::Cost(s, i)
                if s == side =>
            {
                Some((i, None))
            }
            JournalField::SpreadGodown(s, i, k)
            | JournalField::SpreadQty(s, i, k)
            | JournalField::SpreadRate(s, i, k)
                if s == side =>
            {
                Some((i, Some(k)))
            }
            JournalField::Item(..)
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
            | JournalField::Date
            | JournalField::Number
            | JournalField::Narration
            | JournalField::Mfg(_) => None,
        };
        // Each row, then its line's further godown allocations under it (round s34, mock
        // `stock-journal.alter-godowns`).
        let shown: Vec<(usize, Option<usize>)> = self
            .draft
            .rows(side)
            .iter()
            .enumerate()
            .flat_map(|(r, row)| {
                std::iter::once((r, None)).chain((0..row.more.len()).map(move |k| (r, Some(k))))
            })
            .collect();
        let units: Vec<String> = self
            .draft
            .rows(side)
            .iter()
            .map(|r| {
                r.item
                    .and_then(|id| masters.stock_items.get(&id))
                    .and_then(|it| masters.units.get(&it.unit))
                    .map_or_else(String::new, |u| u.symbol.clone())
            })
            .collect();
        let amounts: Vec<String> = self
            .draft
            .rows(side)
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if r.is_blank() {
                    String::new()
                } else if made {
                    saved_figures
                        .as_ref()
                        .and_then(|f| f.get(i))
                        .map_or_else(|| crate::ui::format::EMPTY.to_owned(), |f| f.1.clone())
                } else {
                    row_amount(masters, r).map_or_else(|_| String::new(), format_inr)
                }
            })
            .collect();
        let rest_hint = crate::i18n::lit("rest");
        let made_rates: Vec<String> = (0..self.draft.rows(side).len())
            .map(|i| {
                saved_figures
                    .as_ref()
                    .and_then(|f| f.get(i))
                    .map_or_else(|| crate::ui::format::EMPTY.to_owned(), |f| f.0.clone())
            })
            .collect();
        let rows = self.draft.rows_mut(side);
        let count = shown.len();
        sheet::lines(
            ui,
            &cols,
            count,
            |at| shown.get(at).copied() == focused,
            |ui, at, c| {
                let Some(&(r, sub)) = shown.get(at) else {
                    return;
                };
                let Some(row) = rows.get_mut(r) else {
                    return;
                };
                let Some(&(_, cell)) = layout.get(c) else {
                    return;
                };
                if let Some(k) = sub {
                    spread_cell(ui, cx, base, (side, r, k, made), row, cell, units.get(r));
                    return;
                }
                let id = |what: &str| base.with((what, side_index(side), r));
                match cell {
                    Cell::Number => cell_text(ui, &r.saturating_add(1).to_string()),
                    Cell::Item => {
                        let hint = if row.is_blank() { NEXT_ITEM_HINT } else { "" };
                        field(
                            ui,
                            cx,
                            id("item"),
                            JournalField::Item(side, r),
                            &mut row.item_text,
                            ("Item", hint),
                            false,
                        );
                    }
                    Cell::Godown => {
                        field(
                            ui,
                            cx,
                            id("godown"),
                            JournalField::Godown(side, r),
                            &mut row.godown_text,
                            ("Godown", ""),
                            false,
                        );
                    }
                    Cell::Batch => {
                        if tracks.get(r).is_some_and(|t| t.0) {
                            let typing = focus == JournalField::Batch(side, r);
                            let hint = if typing { "Pick a batch" } else { "" };
                            match new_numbers.get(r).cloned().flatten() {
                                Some(mut label) if !typing => {
                                    field(
                                        ui,
                                        cx,
                                        id("batch"),
                                        JournalField::Batch(side, r),
                                        &mut label,
                                        ("Batch", ""),
                                        false,
                                    );
                                }
                                Some(_) | None => {
                                    field(
                                        ui,
                                        cx,
                                        id("batch"),
                                        JournalField::Batch(side, r),
                                        &mut row.batch_text,
                                        ("Batch", hint),
                                        false,
                                    );
                                }
                            }
                        }
                    }
                    Cell::Mfg | Cell::Expiry => {
                        let mfg = cell == Cell::Mfg;
                        let asks = tracks.get(r).is_some_and(|t| if mfg { t.1 } else { t.2 });
                        if !asks {
                            return;
                        }
                        if let Some(Some((m, e))) = master_dates.get(r) {
                            cell_text(ui, if mfg { m } else { e });
                            return;
                        }
                        let (at, text, name) = if mfg {
                            (
                                JournalField::BatchMfg(side, r),
                                &mut row.mfg_text,
                                "Mfg date",
                            )
                        } else {
                            (
                                JournalField::BatchExpiry(side, r),
                                &mut row.expiry_text,
                                "Expiry date",
                            )
                        };
                        let hint = if focus == at { "dd-mm-yyyy" } else { "" };
                        field(
                            ui,
                            cx,
                            id(if mfg { "mfg" } else { "expiry" }),
                            at,
                            text,
                            (name, hint),
                            false,
                        );
                    }
                    Cell::Qty => {
                        if let Some(unit) = units.get(r).filter(|u| !u.is_empty()) {
                            cell_text(ui, unit);
                        }
                        field(
                            ui,
                            cx,
                            id("qty"),
                            JournalField::Qty(side, r),
                            &mut row.qty_text,
                            ("Quantity", ""),
                            true,
                        );
                    }
                    Cell::Rate if made => {
                        if !row.is_blank() {
                            cell_text(ui, made_rates.get(r).map_or("", String::as_str));
                        }
                    }
                    Cell::Rate => {
                        rate_field(
                            ui,
                            cx,
                            id("rate"),
                            JournalField::Rate(side, r),
                            &mut row.rate_text,
                            ("Rate", ""),
                        );
                    }
                    Cell::Cost => {
                        let hint = if row.is_blank() {
                            ""
                        } else {
                            rest_hint.as_str()
                        };
                        field(
                            ui,
                            cx,
                            id("cost"),
                            JournalField::Cost(side, r),
                            &mut row.cost_text,
                            ("% of Cost", hint),
                            true,
                        );
                    }
                    Cell::Amount => cell_text(ui, amounts.get(r).map_or("", String::as_str)),
                }
            },
        );
        let total = if made {
            self.alteration
                .as_ref()
                .filter(|a| a.opened == self.draft)
                .and_then(|a| JournalTotals::of(&a.stored.inventory_lines).ok())
                .map(|totals| totals.destination)
        } else {
            self.draft
                .lines(masters)
                .ok()
                .and_then(|lines| JournalTotals::of(&lines).ok())
                .map(|totals| match side {
                    JournalSide::Source => totals.source,
                    JournalSide::Destination => totals.destination,
                })
        };
        let value = total.map_or_else(
            || {
                if self
                    .draft
                    .rows(side)
                    .iter()
                    .all(super::JournalRow::is_blank)
                {
                    String::new()
                } else {
                    crate::ui::format::EMPTY.to_owned()
                }
            },
            format_inr,
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let room = (ui.available_width() - sheet::FOOT_BOX_WIDTH - sheet::PAD).max(0.0);
            ui.add_space(room);
            ui.vertical(|ui| {
                ui.set_width(sheet::FOOT_BOX_WIDTH);
                sheet::taxbox(
                    ui,
                    &[],
                    Some(&Total {
                        label: &crate::i18n::lit("Total"),
                        value: &value,
                        tag: Some(ProvKind::Engine),
                        bad: false,
                    }),
                );
            });
        });
        ui.add_space(8.0);
    }

    /// The foot: the narration and the notice.
    ///
    /// `batches` is whether a row's item is kept in batches: the note then says where the batches
    /// come from (mock `stock-journal.batch`).
    fn draw_foot(
        &mut self,
        ui: &mut Ui,
        base: Id,
        cx: &mut Cx<'_>,
        (mfg, batches): (Option<&(bool, String)>, bool),
    ) {
        let notice = self.notice.clone();
        sheet::foot(ui, |left, _right| {
            sheet::fld(
                left,
                left.available_width(),
                4,
                |ui| sheet::caption(ui, &crate::i18n::lit("Narration"), None),
                |ui| {
                    field(
                        ui,
                        cx,
                        base.with("narration"),
                        JournalField::Narration,
                        &mut self.draft.narration,
                        ("Narration", "Optional"),
                        false,
                    );
                },
            );
            match &notice.filter(|n| !matches!(n, JournalNotice::Info(s) if crate::screens::wire::said_by_the_notice(s))) {
                Some(JournalNotice::Error(text)) => {
                    note(left, NoteKind::Bad, text);
                }
                Some(JournalNotice::Info(text)) => {
                    note(left, NoteKind::Info, text);
                }
                None => match mfg {
                    Some((true, text)) => {
                        note(left, NoteKind::Bad, text);
                    }
                    Some((false, text)) => sheet::hint(left, text),
                    None => sheet::hint(
                        left,
                        &crate::i18n::lit(if batches {
                            "The source names a batch the books hold; a new batch number on the destination is created when the journal is saved."
                        } else {
                            "A stock journal changes stock only, no account."
                        }),
                    ),
                },
            }
        });
    }
}

/// The date box, one column of a head `total` wide.
pub(super) fn date_cell(
    ui: &mut Ui,
    (total, base): (f32, Id),
    cx: &mut Cx<'_>,
    date_text: &mut String,
    fy: ledgerly_core::FinancialYear,
) {
    sheet::fld(
        ui,
        total,
        1,
        |ui| sheet::caption(ui, &crate::i18n::lit("Date"), Some("F2")),
        |ui| {
            let long = super::parse_entry_date(date_text, fy)
                .ok()
                .map(crate::ui::format::date);
            match long {
                Some(mut text) if cx.focus != JournalField::Date => {
                    field(
                        ui,
                        cx,
                        base.with("date"),
                        JournalField::Date,
                        &mut text,
                        ("Date", "dd-mm-yyyy"),
                        false,
                    );
                }
                Some(_) | None => {
                    field(
                        ui,
                        cx,
                        base.with("date"),
                        JournalField::Date,
                        date_text,
                        ("Date", "dd-mm-yyyy"),
                        false,
                    );
                }
            }
        },
    );
}

/// A side as a number, for the boxes' ids.
fn side_index(side: JournalSide) -> u8 {
    match side {
        JournalSide::Source => 0,
        JournalSide::Destination => 1,
    }
}
