//! Drawing a note to the mock's `SCREENS['stock-note']`: the page head, then one sheet with the
//! date and the party, the lines (item, tracking number, godown, quantity, rate, amount), the
//! total, and the foot with the narration and the notice. An order's lines are drawn to the
//! mock's `SCREENS['order']` (item, Order No., Due on, quantity, rate, amount), and a note
//! against an order to `stock-note.against-order` (an Order No. column after the item).

use egui::{Id, Key, Modifiers, Rect, Ui};
use ledgerly_core::format::format_inr;
use ledgerly_model::validate::inventory_total;
use ledgerly_model::{DeliveryPurpose, Masters};

use super::draft::{NoteKind, NoteRow};
use super::{NoteField, NoteNotice, StockNoteScreen};
use crate::ScreenAction;
use crate::keymap::Action;
use crate::screens::save_gate::save_button;
use crate::screens::stock_journal::asks_godown;
use crate::screens::voucher_sheet::{self as sheet, Col, InputSpec, Look, Total};
use crate::theme::TEXT_BODY;
use crate::ui::note::{NoteKind as Ink, note};
use crate::ui::page_head::page_head_numbered;
use crate::ui::prov::ProvKind;
use crate::ui::{para_text, tokens};

/// The catalog key of a purpose's label.
const fn purpose_key(purpose: DeliveryPurpose) -> &'static str {
    match purpose {
        DeliveryPurpose::JobWork => "note.purpose.job_work",
        DeliveryPurpose::SupplyOnApproval => "note.purpose.on_approval",
        DeliveryPurpose::LiquidGas => "note.purpose.liquid_gas",
        DeliveryPurpose::Other => "note.purpose.other",
    }
}

/// The list a delivery note's purpose is chosen from, with the empty choice first (round s94,
/// mock `stock-note.purpose`).
fn purpose_choice(ui: &mut Ui, base: Id, value: &mut Option<DeliveryPurpose>) {
    let none = crate::i18n::t("note.purpose.none");
    let shown = value.map_or_else(|| none.clone(), |p| crate::i18n::t(purpose_key(p)));
    let response = egui::ComboBox::from_id_salt(base.with("purpose"))
        .selected_text(shown)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(value.is_none(), none.as_str())
                .clicked()
            {
                *value = None;
            }
            for option in DeliveryPurpose::ALL {
                let on = *value == Some(option);
                if ui
                    .selectable_label(on, crate::i18n::t(purpose_key(option)))
                    .clicked()
                {
                    *value = Some(option);
                }
            }
        })
        .response;
    crate::ui::a11y::name(
        ui,
        &response,
        egui::Role::ComboBox,
        &crate::i18n::t("note.purpose.label"),
    );
}

/// What a column of the line table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Number,
    Item,
    Order,
    Due,
    Tracking,
    Godown,
    Batch,
    Mfg,
    Expiry,
    Qty,
    Preclose,
    Reason,
    Rate,
    Amount,
}

/// Which of the batch columns a note shows: Batch when a row's item is kept in batches, and Mfg
/// date and Expiry date when such an item tracks them (round s27).
#[derive(Debug, Clone, Copy, Default)]
struct BatchCols {
    batch: bool,
    mfg: bool,
    expiry: bool,
}

/// The columns of a note of `kind`: an order's item, Order No., Due on, quantity, rate and
/// amount; a note's item, Order No. (when `order` holds), tracking number, godown (when `godown`
/// holds), the batch columns `batch` asks for, quantity, the Pre-Close Qty and Reason for
/// Pre-Close (when `preclose` holds), rate and amount.
fn columns(
    kind: NoteKind,
    order: bool,
    godown: bool,
    batch: BatchCols,
    preclose: bool,
) -> Vec<(Col, Cell)> {
    let mut cols = vec![
        (Col::text("#", 36.0), Cell::Number),
        (Col::rest("Item"), Cell::Item),
    ];
    if kind.is_order() {
        cols.push((Col::text("Order No.", 150.0), Cell::Order));
        cols.push((Col::text("Due on", 140.0), Cell::Due));
        cols.push((Col::num("Quantity", 100.0), Cell::Qty));
    } else {
        // With the two pre-close columns, the others narrow so the item keeps its room (mock
        // `stock-note.preclose`).
        let w = |wide: f32, narrow: f32| if preclose { narrow } else { wide };
        if order {
            cols.push((Col::text("Order No.", w(130.0, 100.0)), Cell::Order));
        }
        cols.push((Col::text("Tracking No.", w(150.0, 100.0)), Cell::Tracking));
        if godown {
            cols.push((Col::text("Godown", w(140.0, 110.0)), Cell::Godown));
        }
        if batch.batch {
            cols.push((Col::text("Batch", 205.0), Cell::Batch));
        }
        if batch.mfg {
            cols.push((Col::text("Mfg date", 130.0), Cell::Mfg));
        }
        if batch.expiry {
            cols.push((Col::text("Expiry date", 130.0), Cell::Expiry));
        }
        cols.push((Col::num("Quantity", w(110.0, 80.0)), Cell::Qty));
        if preclose {
            cols.push((Col::num("Pre-Close Qty", 110.0), Cell::Preclose));
            cols.push((Col::text("Reason for Pre-Close", 170.0), Cell::Reason));
        }
    }
    let narrow = preclose && !kind.is_order();
    cols.push((
        Col::num("Rate", if narrow { 90.0 } else { 120.0 }),
        Cell::Rate,
    ));
    cols.push((
        Col::num("Amount", if narrow { 110.0 } else { 140.0 }),
        Cell::Amount,
    ));
    cols
}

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

/// A rate box: the typed text while the keyboard is on it, otherwise the rate as the mock writes
/// one that is not being typed, `5,400.00` (`grouped_text`: commas and padded decimals, the digits
/// unchanged; round s52, mock `stock-journal.alter` and `stock-note.alter`). The draft keeps the
/// typed text, which the parser reads.
fn rate_field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    id: Id,
    at: NoteField,
    text: &mut String,
    (name, hint): (&str, &str),
) -> egui::Response {
    let hint = crate::ui::format::grouped_text(hint).unwrap_or_else(|| hint.to_owned());
    match crate::ui::format::grouped_text(text) {
        Some(mut copy) if cx.focus != at => field(ui, cx, id, at, &mut copy, (name, &hint), true),
        Some(_) | None => field(ui, cx, id, at, text, (name, &hint), true),
    }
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
/// A cell of further allocation `k` of row `r`'s line: its godown and quantity are typed, its
/// batch is kept as saved, the rate is the line's (round s34, mock `stock-journal.alter-godowns`).
fn spread_cell(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    base: Id,
    (r, k): (usize, usize),
    row: &mut NoteRow,
    cell: Cell,
    unit: Option<&String>,
) {
    let rate = row.rate_text.clone();
    let Some(a) = row.more.get_mut(k) else {
        return;
    };
    let id = |what: &str| base.with((what, r, k));
    match cell {
        Cell::Number
        | Cell::Order
        | Cell::Due
        | Cell::Tracking
        | Cell::Batch
        | Cell::Mfg
        | Cell::Expiry
        | Cell::Preclose
        | Cell::Reason => {}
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
                NoteField::SpreadGodown(r, k),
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
                NoteField::SpreadQty(r, k),
                &mut a.qty_text,
                ("Quantity", ""),
                true,
            );
        }
        // The allocation's own rate (round s34): empty reads the line's rate, shown as the hint.
        Cell::Rate => {
            rate_field(
                ui,
                cx,
                id("spread-rate"),
                NoteField::SpreadRate(r, k),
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

fn cell_text(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_BODY, t.text_2));
}

/// What the foot says of a delivery or receipt note whose lines are of items kept in batches
/// (`batches`), one of them naming a new batch number (`new`) (mocks `stock-note.batch` and
/// `stock-note.batch-new`). `None` keeps the note's own hint.
fn batch_hint(kind: NoteKind, batches: bool, new: bool) -> Option<&'static str> {
    if !batches {
        return None;
    }
    match kind {
        NoteKind::DeliveryNote => Some(
            "The goods leave the batch. No account changes until a sales invoice is made against the tracking number.",
        ),
        NoteKind::ReceiptNote if new => Some(
            "The goods come into the batch. A new batch number is created when the note is saved.",
        ),
        NoteKind::ReceiptNote => Some(
            "The goods come into the batch. No account changes until a purchase invoice is made against the tracking number.",
        ),
        NoteKind::RejectionIn
        | NoteKind::RejectionOut
        | NoteKind::SalesOrder
        | NoteKind::PurchaseOrder => None,
    }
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
        NoteKind::SalesOrder => {
            "An order moves no stock and no account. It stays open until its goods are delivered or billed against the Order No."
        }
        NoteKind::PurchaseOrder => {
            "An order moves no stock and no account. It stays open until its goods are received or billed against the Order No."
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
        // An alteration the engine took closes the screen: back to where it was opened from.
        if self.alteration.as_ref().is_some_and(|a| a.saved) {
            return ScreenAction::Pop;
        }
        // In alteration the title names the type and number (mock `stock-note.alter`).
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
                    self.draw_foot(ui, base, masters, &mut cx);
                })
            });
        });
        if let Some(anchor) = anchor
            && !labels.is_empty()
        {
            let caption = match self.focus {
                NoteField::Party => "Ledgers",
                NoteField::Tracking(..) => "Tracking numbers",
                NoteField::Order(..) | NoteField::OrderNos => "Order numbers",
                NoteField::Godown(..) => "Godowns",
                NoteField::Batch(..) => "Batches",
                NoteField::Date
                | NoteField::Number
                | NoteField::Item(..)
                | NoteField::Due(..)
                | NoteField::Mfg(..)
                | NoteField::Expiry(..)
                | NoteField::Qty(..)
                | NoteField::Preclose(..)
                | NoteField::Reason(..)
                | NoteField::Rate(..)
                | NoteField::SpreadGodown(..)
                | NoteField::SpreadQty(..)
                | NoteField::SpreadRate(..)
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

    /// Typing in a party, item or godown box forgets what was picked there.
    fn forget_picks(&mut self) {
        self.pick = 0;
        match self.focus {
            NoteField::Party => self.forget_party(),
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
            NoteField::Batch(i) => {
                if let Some(row) = self.draft.rows.get_mut(i) {
                    row.batch = None;
                }
            }
            NoteField::Date
            | NoteField::Number
            | NoteField::OrderNos
            | NoteField::Order(..)
            | NoteField::Due(..)
            | NoteField::Tracking(..)
            | NoteField::Mfg(..)
            | NoteField::Expiry(..)
            | NoteField::Qty(..)
            | NoteField::Preclose(..)
            | NoteField::Reason(..)
            | NoteField::Rate(..)
            | NoteField::SpreadGodown(..)
            | NoteField::SpreadQty(..)
            | NoteField::SpreadRate(..)
            | NoteField::Narration => {}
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

    /// Mock `stock-note.manual-override` (round s40): the number box beside the date, when the
    /// note's numbers are typed.
    fn draw_number_box(&mut self, ui: &mut Ui, total: f32, base: Id, cx: &mut Cx<'_>) {
        if !self.shows_number_box() {
            return;
        }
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
                    NoteField::Number,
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
                self.draw_number_box(ui, total, base, cx);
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
                if self.draft.kind == NoteKind::DeliveryNote {
                    sheet::fld(
                        ui,
                        total,
                        2,
                        |ui| sheet::caption(ui, &crate::i18n::t("note.purpose.label"), None),
                        |ui| purpose_choice(ui, base, &mut self.draft.purpose),
                    );
                }
                if self.draft.registration.is_offered() {
                    sheet::fld(ui, total, 2, crate::screens::gstin_choice::caption, |ui| {
                        self.draft.registration.combo(ui, "note-gstin");
                    });
                }
            });
            self.draw_order_nos(ui, total, base, cx);
        });
    }

    /// Round s44, mock `stock-note.order-nos`: the orders picked, on a head row of their own.
    fn draw_order_nos(&self, ui: &mut Ui, total: f32, base: Id, cx: &mut Cx<'_>) {
        if !self.shows_order_nos() {
            return;
        }
        sheet::head_row(ui, |ui| {
            sheet::fld(
                ui,
                total,
                2,
                |ui| sheet::caption(ui, &crate::i18n::lit("Order No(s)"), None),
                |ui| {
                    // The box shows the picks; they change only through the list.
                    let mut shown = self.order_nos().join(", ");
                    field(
                        ui,
                        cx,
                        base.with("order-nos"),
                        NoteField::OrderNos,
                        &mut shown,
                        ("Order No(s)", "End of List"),
                        false,
                    );
                },
            );
        });
    }

    /// The lines and the total.
    #[allow(
        clippy::too_many_lines,
        reason = "the columns of one table are laid out together"
    )]
    fn draw_lines(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        ui.add_space(10.0);
        let batch_items: Vec<&ledgerly_model::StockItem> = self
            .draft
            .rows
            .iter()
            .filter_map(|r| r.item.and_then(|id| masters.stock_items.get(&id)))
            .filter(|it| it.batches_enabled)
            .collect();
        let batch_cols = BatchCols {
            batch: !batch_items.is_empty(),
            mfg: batch_items.iter().any(|it| it.track_mfg_date),
            expiry: batch_items.iter().any(|it| it.use_expiry_dates),
        };
        let layout = columns(
            self.draft.kind,
            self.shows_order(),
            asks_godown(masters),
            batch_cols,
            self.shows_preclose(),
        );
        // An existing batch's dates are its master's, shown and not typed here.
        // A new batch number reads "HS-02 · New Number" while its cell is not typed in.
        let new_numbers: Vec<Option<String>> = (0..self.draft.rows.len())
            .map(|i| self.draft.new_number_label(masters, i))
            .collect();
        let master_dates: Vec<Option<(String, String)>> = self
            .draft
            .rows
            .iter()
            .map(|r| {
                let item = r.item.and_then(|id| masters.stock_items.get(&id))?;
                let b = super::existing_batch(masters, item, r)?;
                let show = |d: Option<ledgerly_core::Date>| {
                    d.map_or_else(String::new, crate::ui::format::date)
                };
                Some((show(b.mfg), show(b.expiry)))
            })
            .collect();
        let tracks: Vec<(bool, bool, bool)> = self
            .draft
            .rows
            .iter()
            .map(|r| {
                r.item
                    .and_then(|id| masters.stock_items.get(&id))
                    .filter(|it| it.batches_enabled)
                    .map_or((false, false, false), |it| {
                        (true, it.track_mfg_date, it.use_expiry_dates)
                    })
            })
            .collect();
        let cols: Vec<Col> = layout.iter().map(|(c, _)| *c).collect();
        let fy = self.fy;
        let focused = match cx.focus {
            NoteField::Item(i)
            | NoteField::Order(i)
            | NoteField::Due(i)
            | NoteField::Tracking(i)
            | NoteField::Godown(i)
            | NoteField::Batch(i)
            | NoteField::Mfg(i)
            | NoteField::Expiry(i)
            | NoteField::Qty(i)
            | NoteField::Preclose(i)
            | NoteField::Reason(i)
            | NoteField::Rate(i) => Some((i, None)),
            NoteField::SpreadGodown(i, k)
            | NoteField::SpreadQty(i, k)
            | NoteField::SpreadRate(i, k) => Some((i, Some(k))),
            NoteField::Date
            | NoteField::Number
            | NoteField::Party
            | NoteField::OrderNos
            | NoteField::Narration => None,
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
        let count = shown.len();
        let is_order = self.draft.kind.is_order();
        let against: Vec<bool> = self
            .draft
            .rows
            .iter()
            .map(|r| super::order_of(&r.order_text).is_some())
            .collect();
        let rows = &mut self.draft.rows;
        let focus = cx.focus;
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
                let Some((_, cell)) = layout.get(c) else {
                    return;
                };
                if let Some(k) = sub {
                    spread_cell(ui, cx, base, (r, k), row, *cell, units.get(r));
                    return;
                }
                let id = |what: &str| base.with((what, r));
                match cell {
                    Cell::Number => cell_text(ui, &r.saturating_add(1).to_string()),
                    Cell::Order => {
                        let hint = if row.item.is_some() && !is_order {
                            "Pick an order"
                        } else {
                            ""
                        };
                        field(
                            ui,
                            cx,
                            id("order"),
                            NoteField::Order(r),
                            &mut row.order_text,
                            ("Order No.", hint),
                            false,
                        );
                    }
                    Cell::Due => {
                        let long = (!row.due_text.trim().is_empty())
                            .then(|| super::parse_entry_date(&row.due_text, fy).ok())
                            .flatten()
                            .map(crate::ui::format::date);
                        match long {
                            Some(mut text) if focus != NoteField::Due(r) => {
                                field(
                                    ui,
                                    cx,
                                    id("due"),
                                    NoteField::Due(r),
                                    &mut text,
                                    ("Due on", ""),
                                    false,
                                );
                            }
                            Some(_) | None => {
                                let hint = if focus == NoteField::Due(r) {
                                    "dd-mm-yyyy"
                                } else {
                                    ""
                                };
                                field(
                                    ui,
                                    cx,
                                    id("due"),
                                    NoteField::Due(r),
                                    &mut row.due_text,
                                    ("Due on", hint),
                                    false,
                                );
                            }
                        }
                    }
                    Cell::Item => {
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
                    Cell::Tracking => {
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
                    Cell::Godown => {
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
                    Cell::Batch => {
                        if tracks.get(r).is_some_and(|t| t.0) {
                            let typing = focus == NoteField::Batch(r);
                            let hint = if typing { "Pick a batch" } else { "" };
                            match new_numbers.get(r).cloned().flatten() {
                                Some(mut label) if !typing => {
                                    field(
                                        ui,
                                        cx,
                                        id("batch"),
                                        NoteField::Batch(r),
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
                                        NoteField::Batch(r),
                                        &mut row.batch_text,
                                        ("Batch", hint),
                                        false,
                                    );
                                }
                            }
                        }
                    }
                    Cell::Mfg | Cell::Expiry => {
                        let mfg = matches!(cell, Cell::Mfg);
                        let asks = tracks.get(r).is_some_and(|t| if mfg { t.1 } else { t.2 });
                        if !asks {
                            return;
                        }
                        if let Some(Some((m, e))) = master_dates.get(r) {
                            cell_text(ui, if mfg { m } else { e });
                            return;
                        }
                        let (at, text, name) = if mfg {
                            (NoteField::Mfg(r), &mut row.mfg_text, "Mfg date")
                        } else {
                            (NoteField::Expiry(r), &mut row.expiry_text, "Expiry date")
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
                            NoteField::Qty(r),
                            &mut row.qty_text,
                            ("Quantity", ""),
                            true,
                        );
                    }
                    Cell::Preclose | Cell::Reason => {
                        if !against.get(r).copied().unwrap_or(false) {
                            return;
                        }
                        if matches!(cell, Cell::Preclose) {
                            field(
                                ui,
                                cx,
                                id("preclose"),
                                NoteField::Preclose(r),
                                &mut row.preclose_text,
                                ("Pre-Close Qty", ""),
                                true,
                            );
                        } else {
                            field(
                                ui,
                                cx,
                                id("reason"),
                                NoteField::Reason(r),
                                &mut row.reason_text,
                                ("Reason for Pre-Close", ""),
                                false,
                            );
                        }
                    }
                    Cell::Rate => {
                        rate_field(
                            ui,
                            cx,
                            id("rate"),
                            NoteField::Rate(r),
                            &mut row.rate_text,
                            ("Rate", ""),
                        );
                    }
                    Cell::Amount => cell_text(ui, amounts.get(r).map_or("", String::as_str)),
                }
            },
        );
        // Goods delivered to a customer from a batch whose recorded expiry has passed (round s111).
        if self.draft.kind == super::NoteKind::DeliveryNote
            && let Ok(on) =
                crate::screens::voucher_entry::parse_entry_date(&self.draft.date_text, self.fy)
        {
            let batches = self.draft.rows.iter().filter_map(|r| r.batch);
            let said = crate::screens::batch_expiry::past_expiry(masters, batches, on);
            crate::screens::batch_expiry::draw(ui, &said);
        }
        ui.add_space(8.0);
    }

    /// The foot: the narration and the notice, and the total.
    fn draw_foot(&mut self, ui: &mut Ui, base: Id, masters: &Masters, cx: &mut Cx<'_>) {
        let notice = self.notice.clone();
        let kind = self.draft.kind;
        let batches = self.draft.rows.iter().any(|r| {
            r.item
                .and_then(|id| masters.stock_items.get(&id))
                .is_some_and(|i| i.batches_enabled)
        });
        let new =
            (0..self.draft.rows.len()).any(|i| self.draft.new_number_label(masters, i).is_some());
        let preclosing = kind.takes_preclose()
            && self
                .draft
                .rows
                .iter()
                .any(|r| !r.preclose_text.trim().is_empty());
        let total = self
            .draft
            .lines(masters, self.fy)
            .ok()
            .and_then(|lines| inventory_total(&lines).ok());
        let value = total.map_or_else(
            || {
                if self.draft.rows.iter().all(super::NoteRow::is_blank) {
                    String::new()
                } else {
                    crate::ui::format::EMPTY.to_owned()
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
            match &notice.filter(|n| !matches!(n, NoteNotice::Info(s) if crate::screens::wire::said_by_the_notice(s))) {
                Some(NoteNotice::Error(text)) => {
                    note(left, Ink::Bad, text);
                }
                Some(NoteNotice::Info(text)) => {
                    note(left, Ink::Info, text);
                }
                None if preclosing => sheet::hint(
                    left,
                    &crate::i18n::lit(
                        "The goods leave the godown. The pre-closed quantity leaves the order; it moves no stock.",
                    ),
                ),
                None => sheet::hint(
                    left,
                    &crate::i18n::lit(batch_hint(kind, batches, new).unwrap_or(kind_hint(kind))),
                ),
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
