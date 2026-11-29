//! Drawing a note to the mock's `SCREENS['stock-note']`: the page head, then one sheet with the
//! date and the party, the lines (item, tracking number, godown, quantity, rate, amount), the
//! total, and the foot with the narration and the notice.

use egui::{Id, Key, Modifiers, Rect, Ui};
use ledgerly_core::format::format_inr;
use ledgerly_model::Masters;
use ledgerly_model::validate::inventory_total;

use super::draft::NoteKind;
use super::{NoteField, NoteNotice, StockNoteScreen};
use crate::ScreenAction;
use crate::keymap::Action;
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look, Total};
use crate::theme::TEXT_BODY;
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind as Ink, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::ProvKind;
use crate::ui::{para_text, tokens};

/// The columns with the godown (a company with more than one godown).
const COLS_GODOWN: [Col; 7] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Tracking No.", 150.0),
    Col::text("Godown", 140.0),
    Col::num("Quantity", 110.0),
    Col::num("Rate", 120.0),
    Col::num("Amount", 140.0),
];

/// The columns without it.
const COLS: [Col; 6] = [
    Col::text("#", 36.0),
    Col::rest("Item"),
    Col::text("Tracking No.", 150.0),
    Col::num("Quantity", 110.0),
    Col::num("Rate", 120.0),
    Col::num("Amount", 140.0),
];

/// What the empty row at the end says.
const NEXT_ITEM_HINT: &str = "Next item, or Enter on empty to end the list";

/// What the widgets reported this frame, applied after drawing.
enum Event {
    Focus(NoteField),
    Typed,
    Submit(NoteField),
    Pick(usize),
}

/// The state shared by the fields of one frame.
struct Cx<'a> {
    want: Option<NoteField>,
    focus: NoteField,
    events: &'a mut Vec<Event>,
    anchor: &'a mut Option<Rect>,
}

/// One text box of the sheet.
fn field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    id: Id,
    at: NoteField,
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
fn cell_text(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_BODY, t.text_2));
}

/// What the foot says of a note of `kind` before anything happens.
fn kind_hint(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::DeliveryNote => {
            "The goods leave the godown. No account changes until a sales invoice is made against the tracking number."
        }
        NoteKind::ReceiptNote => {
            "The goods come into the godown. No account changes until a purchase invoice is made against the tracking number."
        }
        NoteKind::RejectionIn => {
            "Goods a customer returns, against the tracking number of the delivery note. Stock only, no account."
        }
        NoteKind::RejectionOut => {
            "Goods returned to the supplier, against the tracking number of the receipt note. Stock only, no account."
        }
    }
}

impl StockNoteScreen {
    /// Draws the screen and runs its keys. Returns `Pop` when the screen closes.
    #[allow(
        clippy::too_many_lines,
        reason = "one screen's keys and layout read best in order, as the stock journal's do"
    )]
    pub(super) fn draw(&mut self, ui: &mut Ui, masters: &Masters) -> ScreenAction {
        let tr = crate::i18n::current();
        let base = ui.scope_id().with("stock-note");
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
        if self.confirm_discard {
            note(ui, Ink::Warn, &tr.t("voucher.confirm_discard"));
        }
        ui.add_enabled_ui(!busy && !self.confirm_discard, |ui| {
            page_head_numbered(ui, &title, number.as_deref(), subtitle.as_deref(), |ui| {
                save_clicked = ui
                    .add_enabled_ui(!self.draft.is_blank(), |ui| {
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
            sheet::sheet(ui, |ui| {
                self.draw_head(ui, base, &mut cx);
                self.draw_lines(ui, base, masters, &mut cx);
                self.draw_foot(ui, base, masters, &mut cx);
            });
        });
        if let Some(anchor) = anchor
            && !labels.is_empty()
        {
            let caption = match self.focus {
                NoteField::Party => "Ledgers",
                NoteField::Tracking(..) => "Tracking numbers",
                NoteField::Godown(..) => "Godowns",
                NoteField::Date
                | NoteField::Item(..)
                | NoteField::Qty(..)
                | NoteField::Rate(..)
                | NoteField::Narration => "Stock items",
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

    /// Typing in a party, item or godown box forgets what was picked there.
    fn forget_picks(&mut self) {
        self.pick = 0;
        match self.focus {
            NoteField::Party => self.draft.party = None,
            NoteField::Item(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.item = None;
                }
            }
            NoteField::Godown(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.godown = None;
                }
            }
            NoteField::Date
            | NoteField::Tracking(..)
            | NoteField::Qty(..)
            | NoteField::Rate(..)
            | NoteField::Narration => {}
        }
        self.draft.keep_tail();
    }

    /// The keys the screen reads before its widgets: save, delete line, the list's Up and Down,
    /// Esc, and Y or N while it asks whether to discard.
    fn read_keys(&mut self, ui: &Ui, masters: &Masters, list_len: usize) -> ScreenAction {
        let escape_wanted = self.confirm_discard || !self.draft.is_blank();
        let (mut save, mut delete, mut up, mut down, mut escape, mut yes, mut no) =
            (false, false, false, false, false, false, false);
        ui.ctx().input_mut(|i| {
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

    /// The head: the date and the party.
    fn draw_head(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
        sheet::head(ui, |ui, total| {
            sheet::head_row(ui, |ui| {
                sheet::fld(
                    ui,
                    total,
                    1,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Date"), Some("F2")),
                    |ui| {
                        let long = super::parse_entry_date(&self.draft.date_text, self.fy)
                            .ok()
                            .map(crate::ui::format::date);
                        match long {
                            Some(mut text) if cx.focus != NoteField::Date => {
                                field(
                                    ui,
                                    cx,
                                    base.with("date"),
                                    NoteField::Date,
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
                                    NoteField::Date,
                                    &mut self.draft.date_text,
                                    ("Date", "dd-mm-yyyy"),
                                    false,
                                );
                            }
                        }
                    },
                );
                sheet::fld(
                    ui,
                    total,
                    2,
                    |ui| sheet::caption(ui, &crate::i18n::lit("Party"), None),
                    |ui| {
                        field(
                            ui,
                            cx,
                            base.with("party"),
                            NoteField::Party,
                            &mut self.draft.party_text,
                            ("Party", "Type a party name"),
                            false,
                        );
                    },
                );
            });
        });
    }

    /// The lines and the total.
    #[allow(
        clippy::too_many_lines,
        reason = "the columns of one table are laid out together"
    )]
    fn draw_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        ui.add_space(10.0);
        let godown = asks_godown(masters);
        let cols: &[Col] = if godown { &COLS_GODOWN } else { &COLS };
        let focused = match cx.focus {
            NoteField::Item(i)
            | NoteField::Tracking(i)
            | NoteField::Godown(i)
            | NoteField::Qty(i)
            | NoteField::Rate(i) => Some(i),
            NoteField::Date | NoteField::Party | NoteField::Narration => None,
        };
        let units: Vec<String> = self
            .draft
            .rows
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
            .rows
            .iter()
            .map(|r| {
                if r.is_blank() {
                    String::new()
                } else {
                    r.amount(masters).map_or_else(|_| String::new(), format_inr)
                }
            })
            .collect();
        let count = self.draft.rows.len();
        let rows = &mut self.draft.rows;
        sheet::lines(
            ui,
            cols,
            count,
            |r| focused == Some(r),
            |ui, r, c| {
                let Some(row) = rows.get_mut(r) else {
                    return;
                };
                let col = if godown || c < 3 { c } else { c + 1 };
                let id = |what: &str| base.with((what, r));
                match col {
                    0 => cell_text(ui, &r.saturating_add(1).to_string()),
                    1 => {
                        let hint = if row.is_blank() { NEXT_ITEM_HINT } else { "" };
                        field(
                            ui,
                            cx,
                            id("item"),
                            NoteField::Item(r),
                            &mut row.item_text,
                            ("Item", hint),
                            false,
                        );
                    }
                    2 => {
                        let hint = if row.item.is_some() {
                            "Pick a tracking number"
                        } else {
                            ""
                        };
                        field(
                            ui,
                            cx,
                            id("tracking"),
                            NoteField::Tracking(r),
                            &mut row.tracking_text,
                            ("Tracking No.", hint),
                            false,
                        );
                    }
                    3 => {
                        field(
                            ui,
                            cx,
                            id("godown"),
                            NoteField::Godown(r),
                            &mut row.godown_text,
                            ("Godown", ""),
                            false,
                        );
                    }
                    4 => {
                        if let Some(unit) = units.get(r).filter(|u| !u.is_empty()) {
                            cell_text(ui, unit);
                        }
                        field(
                            ui,
                            cx,
                            id("qty"),
                            NoteField::Qty(r),
                            &mut row.qty_text,
                            ("Quantity", ""),
                            true,
                        );
                    }
                    5 => {
                        field(
                            ui,
                            cx,
                            id("rate"),
                            NoteField::Rate(r),
                            &mut row.rate_text,
                            ("Rate", ""),
                            true,
                        );
                    }
                    _ => cell_text(ui, amounts.get(r).map_or("", String::as_str)),
                }
            },
        );
        ui.add_space(8.0);
    }

    /// The foot: the narration and the notice, and the total.
    fn draw_foot(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let notice = self.notice.clone();
        let kind = self.draft.kind;
        let total = self
            .draft
            .lines(masters)
            .ok()
            .and_then(|lines| inventory_total(&lines).ok());
        let value = total.map_or_else(
            || {
                if self.draft.rows.iter().all(super::NoteRow::is_blank) {
                    String::new()
                } else {
                    crate::i18n::lit("Not computed")
                }
            },
            format_inr,
        );
        sheet::foot(ui, |left, right| {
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
                        NoteField::Narration,
                        &mut self.draft.narration,
                        ("Narration", "Optional"),
                        false,
                    );
                },
            );
            match &notice {
                Some(NoteNotice::Error(text)) => {
                    note(left, Ink::Bad, text);
                }
                Some(NoteNotice::Info(text)) => {
                    note(left, Ink::Info, text);
                }
                None => sheet::hint(left, &crate::i18n::lit(kind_hint(kind))),
            }
            sheet::taxbox(
                right,
                &[],
                Some(&Total {
                    label: &crate::i18n::lit("Total"),
                    value: &value,
                    tag: Some(ProvKind::Engine),
                    bad: false,
                }),
            );
        });
    }
}
