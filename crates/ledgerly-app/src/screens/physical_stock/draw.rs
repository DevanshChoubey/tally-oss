//! Drawing a count to the mock's `SCREENS['physical-stock']`: the page head, then one sheet with
//! the date, the lines (item, godown, the engine's book quantity, the quantity counted), and the
//! foot with the narration and the notice.

use egui::{Id, Key, Modifiers, Rect, Ui};
use ledgerly_model::Masters;

use super::{Book, CountField, CountNotice, PhysicalStockScreen};
use crate::ScreenAction;
use crate::keymap::Action;
use crate::screens::save_gate::save_button;
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look};
use crate::theme::TEXT_BODY;
use crate::ui::note::{NoteKind as Ink, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::{para_text, tokens};

/// The columns of the line table, as the mock's `table.lines`.
/// What a column of the line table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Number,
    Item,
    Godown,
    Batch,
    Book,
    Counted,
}

/// The columns: the Batch column only when a row's item is kept in batches (round s27).
fn columns(batch: bool) -> Vec<(Col, Cell)> {
    let mut cols = vec![
        (Col::text("#", 36.0), Cell::Number),
        (Col::rest("Item"), Cell::Item),
        (Col::text("Godown", 170.0), Cell::Godown),
    ];
    if batch {
        cols.push((Col::text("Batch", 150.0), Cell::Batch));
    }
    // The Book heading is painted over this column with the engine tag ([`paint_book_head`]).
    cols.push((Col::num("", 130.0), Cell::Book));
    cols.push((Col::num("Counted", 130.0), Cell::Counted));
    cols
}

/// What the empty row at the end says.
const NEXT_ITEM_HINT: &str = "Next item, or Enter on empty to end the list";

/// What the foot says before anything happens.
const HINT: &str = "Book is the quantity the stock engine holds on the date. A count below it takes the shortage out at the item's costing method. A count above it adds the goods found for an item at last purchase cost or standard cost; at average cost or FIFO, record them in a stock journal first.";

/// What the widgets reported this frame, applied after drawing.
enum Event {
    Focus(CountField),
    Typed,
    Submit(CountField),
    Pick(usize),
}

/// The state shared by the fields of one frame.
struct Cx<'a> {
    want: Option<CountField>,
    focus: CountField,
    events: &'a mut Vec<Event>,
    anchor: &'a mut Option<Rect>,
}

/// One text box of the sheet.
fn field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    id: Id,
    at: CountField,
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
/// A cell of further allocation `k` of row `r`'s line: its godown and count are typed, its
/// batch is kept as saved (round s34, mock `stock-journal.alter-godowns`). The book quantity is
/// the row's godown's, so a further allocation shows none.
fn spread_cell(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    base: Id,
    (r, k): (usize, usize),
    row: &mut super::CountRow,
    cell: Cell,
    unit: &str,
) {
    let Some(a) = row.more.get_mut(k) else {
        return;
    };
    let id = |what: &str| base.with((what, r, k));
    match cell {
        Cell::Number | Cell::Batch | Cell::Book => {}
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
                CountField::SpreadGodown(r, k),
                &mut a.godown_text,
                ("Godown", ""),
                false,
            );
        }
        Cell::Counted => {
            if !unit.is_empty() {
                cell_text(ui, unit);
            }
            field(
                ui,
                cx,
                id("spread-qty"),
                CountField::SpreadQty(r, k),
                &mut a.qty_text,
                ("Counted", ""),
                true,
            );
        }
    }
}

fn cell_text(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_BODY, t.text_2));
}

/// A cell of plain text in the body ink.
fn cell_figure(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_BODY, t.text));
}

impl PhysicalStockScreen {
    /// Draws the screen and runs its keys. Returns `Pop` when the screen closes.
    #[allow(
        clippy::too_many_lines,
        reason = "the screen's one drawing pass and its keys"
    )]
    pub(super) fn draw(&mut self, ui: &mut Ui, masters: &Masters) -> ScreenAction {
        let tr = crate::i18n::current();
        let base = ui.scope_id().with("physical-stock");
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
        // In alteration the title names the type and number (mock `physical-stock.alter`).
        let (title, number) = self.heading(&tr);
        let subtitle = crate::Screen::subtitle(self, &tr);
        let save_key = self.keymap.shortcut_label(Action::Save);
        let mut events = Vec::new();
        let mut anchor = None;
        let mut save_clicked = false;
        let gate = self.extras.gate.shown().clone();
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
            sheet::scroll(ui, sheet::ITEMS_MIN_WIDTH, |ui| {
                sheet::sheet(ui, |ui| {
                    self.draw_head(ui, base, &mut cx);
                    self.draw_lines(ui, base, masters, &mut cx);
                    self.draw_foot(ui, base, &mut cx);
                })
            });
        });
        if let Some(anchor) = anchor
            && !labels.is_empty()
        {
            let caption = match self.focus {
                CountField::Godown(..) => "Godowns",
                CountField::Batch(..) => "Batches",
                CountField::Date
                | CountField::Number
                | CountField::Item(..)
                | CountField::Counted(..)
                | CountField::SpreadGodown(..)
                | CountField::SpreadQty(..)
                | CountField::Narration => "Stock items",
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
            CountField::Item(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.item = None;
                }
            }
            CountField::Godown(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.godown = None;
                }
            }
            CountField::Batch(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.batch = None;
                }
            }
            CountField::Date
            | CountField::Number
            | CountField::Counted(..)
            | CountField::SpreadGodown(..)
            | CountField::SpreadQty(..)
            | CountField::Narration => {}
        }
        self.draft.keep_tail();
    }

    /// The keys the screen reads before its widgets: save, delete line, the list's Up and Down,
    /// Esc, and Y or N while it asks whether to discard.
    fn read_keys(&mut self, ui: &Ui, masters: &Masters, list_len: usize) -> ScreenAction {
        let escape_wanted = self.confirm_discard || self.is_typed();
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
        // "Discard?" waits for its own answer: Ctrl+A cannot save the voucher it is about.
        if self.confirm_discard {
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

    /// The head: the date.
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
                            Some(mut text) if cx.focus != CountField::Date => {
                                field(
                                    ui,
                                    cx,
                                    base.with("date"),
                                    CountField::Date,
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
                                    CountField::Date,
                                    &mut self.draft.date_text,
                                    ("Date", "dd-mm-yyyy"),
                                    false,
                                );
                            }
                        }
                    },
                );
                // Mock `physical-stock.manual-override` (round s40): the box beside the date.
                if self.shows_number_box() {
                    let hint = self.number_hint();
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
                                CountField::Number,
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

    /// The lines: the item, the godown, the engine's book quantity and the count.
    #[allow(clippy::too_many_lines, reason = "one cell per column of a count line")]
    fn draw_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        ui.add_space(10.0);
        let godown_asked = asks_godown(masters);
        let only_godown = masters
            .godowns
            .values()
            .next()
            .map_or_else(String::new, |g| g.name.clone());
        let focused = match cx.focus {
            CountField::Item(i)
            | CountField::Godown(i)
            | CountField::Batch(i)
            | CountField::Counted(i) => Some((i, None)),
            CountField::SpreadGodown(i, k) | CountField::SpreadQty(i, k) => Some((i, Some(k))),
            CountField::Date | CountField::Number | CountField::Narration => None,
        };
        // Each row, then its line's further godown allocations under it (round s34).
        let shown: Vec<(usize, Option<usize>)> = self
            .draft
            .rows
            .iter()
            .enumerate()
            .flat_map(|(r, row)| {
                std::iter::once((r, None)).chain((0..row.more.len()).map(move |k| (r, Some(k))))
            })
            .collect();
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
        let books: Vec<Option<Book>> = (0..self.draft.rows.len())
            .map(|i| self.book(masters, i))
            .collect();
        let batch_rows: Vec<bool> = self
            .draft
            .rows
            .iter()
            .map(|r| {
                r.item
                    .and_then(|id| masters.stock_items.get(&id))
                    .is_some_and(|it| it.batches_enabled)
            })
            .collect();
        let layout = columns(batch_rows.iter().any(|b| *b));
        let cols: Vec<Col> = layout.iter().map(|(c, _)| *c).collect();
        let book_at = layout.iter().position(|(_, c)| *c == Cell::Book);
        let count = shown.len();
        let rows = &mut self.draft.rows;
        let heads = sheet::lines(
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
                let id = |what: &str| base.with((what, r));
                let unit = units.get(r).map_or("", String::as_str);
                let Some((_, cell)) = layout.get(c) else {
                    return;
                };
                if let Some(k) = sub {
                    spread_cell(ui, cx, base, (r, k), row, *cell, unit);
                    return;
                }
                match cell {
                    Cell::Number => cell_text(ui, &r.saturating_add(1).to_string()),
                    Cell::Item => {
                        let hint = if row.is_blank() { NEXT_ITEM_HINT } else { "" };
                        field(
                            ui,
                            cx,
                            id("item"),
                            CountField::Item(r),
                            &mut row.item_text,
                            ("Item", hint),
                            false,
                        );
                    }
                    Cell::Godown => {
                        if godown_asked {
                            field(
                                ui,
                                cx,
                                id("godown"),
                                CountField::Godown(r),
                                &mut row.godown_text,
                                ("Godown", ""),
                                false,
                            );
                        } else if row.item.is_some() {
                            cell_text(ui, &only_godown);
                        }
                    }
                    Cell::Batch => {
                        if batch_rows.get(r).copied().unwrap_or(false) {
                            field(
                                ui,
                                cx,
                                id("batch"),
                                CountField::Batch(r),
                                &mut row.batch_text,
                                ("Batch", ""),
                                false,
                            );
                        }
                    }
                    Cell::Book => match books.get(r).cloned().flatten() {
                        Some(Book::Held(qty)) => {
                            cell_figure(ui, format!("{} {unit}", qty.0.normalize()).trim());
                        }
                        Some(Book::Asking) => cell_text(ui, "\u{2026}"),
                        Some(Book::Missing(reason)) => {
                            let t = tokens(ui);
                            let text = crate::ui::format::EMPTY.to_owned();
                            ui.label(para_text(&text, TEXT_BODY, t.text_2))
                                .on_hover_text(reason);
                        }
                        None => {}
                    },
                    Cell::Counted => {
                        if !unit.is_empty() {
                            cell_text(ui, unit);
                        }
                        field(
                            ui,
                            cx,
                            id("counted"),
                            CountField::Counted(r),
                            &mut row.counted_text,
                            ("Counted", ""),
                            true,
                        );
                    }
                }
            },
        );
        if let Some(rect) = book_at.and_then(|at| heads.get(at)) {
            paint_book_head(ui, *rect);
        }
        ui.add_space(8.0);
    }

    /// The foot: the narration and the notice.
    fn draw_foot(&mut self, ui: &mut Ui, base: Id, cx: &mut Cx<'_>) {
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
                        CountField::Narration,
                        &mut self.draft.narration,
                        ("Narration", "Optional"),
                        false,
                    );
                },
            );
            match &notice.filter(|n| !matches!(n, CountNotice::Info(s) if crate::screens::wire::said_by_the_notice(s))) {
                Some(CountNotice::Error(text)) => {
                    note(left, Ink::Bad, text);
                }
                Some(CountNotice::Info(text)) => {
                    note(left, Ink::Info, text);
                }
                None => sheet::hint(left, &crate::i18n::lit(HINT)),
            }
        });
    }
}

/// The Book heading, right-aligned with the engine tag after it, as the mock's
/// `Book ${prov('eng','engine')}`: the quantity in the column is the stock engine's.
fn paint_book_head(ui: &Ui, rect: Rect) {
    let t = crate::ui::tokens(ui);
    let pad_x = 8.0;
    let tag_font = egui::FontId::proportional(crate::theme::TEXT_META - 2.0);
    let tag = ui
        .painter()
        .layout_no_wrap(crate::i18n::lit("engine"), tag_font, t.ok);
    let pad = egui::vec2(6.0, 2.0);
    let size = tag.size() + pad * 2.0;
    let tag_rect = Rect::from_min_size(
        egui::pos2(
            rect.right() - pad_x - size.x,
            rect.center().y - size.y / 2.0,
        ),
        size,
    );
    ui.painter().rect_filled(tag_rect, 3.0, t.ok_soft);
    ui.painter().galley(tag_rect.min + pad, tag, t.ok);
    ui.painter().text(
        egui::pos2(tag_rect.left() - 6.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        crate::i18n::lit("Book"),
        crate::ui::bold_font(ui, crate::theme::TEXT_META),
        t.text_3,
    );
}
