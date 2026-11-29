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
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look, Total};
use crate::theme::{TEXT_BODY, TEXT_H2};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::ProvKind;
use crate::ui::{bold_font, para_text, tokens};

/// The columns with the godown (a company with more than one godown).
const COLS_GODOWN: [Col; 6] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Godown", 170.0),
    Col::num("Quantity", 130.0),
    Col::num("Rate", 130.0),
    Col::num("Amount", 150.0),
];

/// The columns without it.
const COLS: [Col; 5] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::num("Quantity", 130.0),
    Col::num("Rate", 130.0),
    Col::num("Amount", 150.0),
];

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
        let title = self.type_name.clone();
        let number = self.extras.number.clone();
        let subtitle = crate::Screen::subtitle(self, &tr);
        let save_key = self.keymap.shortcut_label(Action::Save);
        let mut events = Vec::new();
        let mut anchor = None;
        let mut save_clicked = false;
        let want = self.focus_pending.then_some(self.focus);
        let focus = self.focus;
        let can_save = match self.manufacture() {
            Some(_) => !self.mfg_refused(masters),
            None => !self.draft.is_blank(),
        };
        if self.confirm_discard {
            note(ui, NoteKind::Warn, &tr.t("voucher.confirm_discard"));
        }
        ui.add_enabled_ui(!busy && !self.confirm_discard, |ui| {
            page_head_numbered(ui, &title, number.as_deref(), subtitle.as_deref(), |ui| {
                save_clicked = ui
                    .add_enabled_ui(can_save, |ui| {
                        button_icon(
                            ui,
                            Some(Icon::Save),
                            &crate::i18n::lit("Save"),
                            save_key.as_deref(),
                            ButtonKind::Primary,
                        )
                        .clicked()
                    })
                    .inner;
            });
            let mut cx = Cx {
                want,
                focus,
                events: &mut events,
                anchor: &mut anchor,
            };
            // The sheet scrolls when it is taller than the window (the mock scrolls its page), so
            // the narration and the note at its foot are never cut off.
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    sheet::sheet(ui, |ui| {
                        if self.mfg.is_some() {
                            self.draw_mfg(ui, base, masters, &mut cx);
                        } else {
                            self.draw_date(ui, base, &mut cx);
                            for side in [JournalSide::Source, JournalSide::Destination] {
                                self.draw_side(ui, base, masters, side, &mut cx);
                            }
                        }
                        let note = self.mfg_note(masters);
                        self.draw_foot(ui, base, &mut cx, note.as_ref());
                    });
                });
        });
        if let Some(anchor) = anchor
            && !labels.is_empty()
        {
            let caption = match self.focus {
                JournalField::Godown(..) | JournalField::Mfg(MfgField::Godown) => "Godowns",
                JournalField::Mfg(MfgField::AddLedger(_)) => "Ledgers",
                JournalField::Mfg(
                    MfgField::Product
                    | MfgField::Bom
                    | MfgField::Qty
                    | MfgField::Rate(_)
                    | MfgField::AddAmount(_),
                )
                | JournalField::Date
                | JournalField::Item(..)
                | JournalField::Qty(..)
                | JournalField::Rate(..)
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
            JournalField::Mfg(f) => self.mfg_forget(f),
            JournalField::Date
            | JournalField::Qty(..)
            | JournalField::Rate(..)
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

    /// The head: the date.
    fn draw_date(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                date_cell(ui, (total, base), cx, &mut self.draft.date_text, self.fy);
            });
        });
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
        let godown = asks_godown(masters);
        let cols: &[Col] = if godown { &COLS_GODOWN } else { &COLS };
        let focused = match cx.focus {
            JournalField::Item(s, i)
            | JournalField::Godown(s, i)
            | JournalField::Qty(s, i)
            | JournalField::Rate(s, i)
                if s == side =>
            {
                Some(i)
            }
            JournalField::Item(..)
            | JournalField::Godown(..)
            | JournalField::Qty(..)
            | JournalField::Rate(..)
            | JournalField::Date
            | JournalField::Narration
            | JournalField::Mfg(_) => None,
        };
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
            .map(|r| {
                if r.is_blank() {
                    String::new()
                } else {
                    row_amount(masters, r).map_or_else(|_| String::new(), format_inr)
                }
            })
            .collect();
        let rows = self.draft.rows_mut(side);
        let count = rows.len();
        sheet::lines(
            ui,
            cols,
            count,
            |r| focused == Some(r),
            |ui, r, c| {
                let Some(row) = rows.get_mut(r) else {
                    return;
                };
                let col = if godown || c < 2 { c } else { c + 1 };
                let id = |what: &str| base.with((what, side_index(side), r));
                match col {
                    0 => cell_text(ui, &r.saturating_add(1).to_string()),
                    1 => {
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
                    2 => {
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
                    3 => {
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
                    4 => {
                        field(
                            ui,
                            cx,
                            id("rate"),
                            JournalField::Rate(side, r),
                            &mut row.rate_text,
                            ("Rate", ""),
                            true,
                        );
                    }
                    _ => cell_text(ui, amounts.get(r).map_or("", String::as_str)),
                }
            },
        );
        let total = self
            .draft
            .lines(masters)
            .ok()
            .and_then(|lines| JournalTotals::of(&lines).ok())
            .map(|totals| match side {
                JournalSide::Source => totals.source,
                JournalSide::Destination => totals.destination,
            });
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
                    crate::i18n::lit("Not computed")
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
    fn draw_foot(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>, mfg: Option<&(bool, String)>) {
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
            match &notice {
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
                        &crate::i18n::lit("A stock journal changes stock only, no account."),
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
