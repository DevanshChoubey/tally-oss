//! Sales and purchase order outstandings (round s25): the orders whose goods are not yet fully
//! delivered, received or billed, laid out as the mock's `order-outstanding.sales` and
//! `order-outstanding.purchase` states (`design/mock-v2/index.html`, `SCREENS['order-outstanding']`).
//!
//! Source: the Sales Order Outstandings page
//! (<https://help.tallysolutions.com/sales-order-outstandings/>, read 2026-11-29) tracks the
//! orders pending, cleared or due; the sales order page
//! (<https://help.tallysolutions.com/sales-order-tally/>, read 2026-11-29) says an order stays
//! partly open until the rest is billed or closed. Every quantity is the engine's
//! ([`ledgerly_api::Api::order_outstanding`]); the screen only writes the party's and the item's
//! names.
//!
//! Round s27, pre-close: the pre-close sales order page
//! (<https://help.tallysolutions.com/pre-close-sales-order/>, read 2026-12-01) and the pre-close
//! section of the purchase orders page (<https://help.tallysolutions.com/purchase-orders/>): in
//! Sales or Purchase Orders (Due Only), Space selects orders, Alt+W (Preclose Orders) asks each
//! one's Pre-Close Quantity and Reason for Pre-Close, and Alt+W again (Set Quantity) fills the
//! quantity to verify or modify; "The Nett Balance column will display the balance quantity". The
//! report asks no date, so the pre-close is closed on the list's date. The quantity Set Quantity
//! fills is the engine's Nett Balance, copied as text; saving goes through
//! [`ledgerly_api::Api::preclose_orders`] and the list is read again. Mock states
//! `order-outstanding.preclose` and `.preclosed`.
//!
//! Round s111: under the table, the selected row's rate and value as the engine gives them
//! ([`ledgerly_api::Api::order_terms`]), or why it has no value. The outstandings page shows the
//! "quantity, rate and value of the pending orders" (read 2026-12-25).

use std::collections::BTreeSet;

use egui::{Frame, Rect, Sense, Ui, vec2};
use ledgerly_api::{Api, OrderOutstanding, OrderTerms, PrecloseRequest, TrackingSide};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Qty, StockItemId};
use ledgerly_model::Books;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT};
use crate::ui::{bold_font, kind, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Widths of the Order No., Item, Date, Due on, Ordered, Cleared, Pre-closed and Nett Balance
/// columns; the Party column takes the rest.
const WIDTHS: [f32; 8] = [110.0, 180.0, 110.0, 110.0, 90.0, 90.0, 100.0, 140.0];
/// Which columns are figures, set to the right.
const NUMERIC: [bool; 9] = [false, false, false, false, false, true, true, true, true];
/// Widths of the pre-close panel's Order No., Nett Balance, Pre-Close Quantity and Reason for
/// Pre-Close columns; the Item column takes the rest.
const PANEL_WIDTHS: [f32; 4] = [170.0, 140.0, 150.0, 300.0];

/// One row of the pre-close panel: the order line, its Nett Balance from the engine, and what is
/// typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecloseRow {
    /// The Order No.
    pub order: String,
    /// The order's party.
    pub party: LedgerId,
    /// The item.
    pub item: StockItemId,
    /// The engine's Nett Balance of the row when the panel opened.
    pub balance: Qty,
    /// The Pre-Close Quantity typed.
    pub qty_text: String,
    /// The Reason for Pre-Close typed.
    pub reason_text: String,
}

/// The pre-close panel Alt+W opens: one row per selected order line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreclosePanel {
    /// The rows, in list order.
    pub rows: Vec<PrecloseRow>,
}

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderFeed {
    /// The first answer has not come.
    Loading,
    /// The list.
    Rows(Vec<OrderOutstanding>),
    /// The engine does not support the list; the words say why.
    Unsupported(String),
    /// The call failed.
    Failed(String),
}

/// The list and, when there is one, the rate and value of its rows.
fn fetch_all(api: &mut Api, side: TrackingSide, on: Date) -> (OrderFeed, Vec<OrderTerms>) {
    let feed = fetch(api, side, on);
    let listed = match &feed {
        OrderFeed::Rows(_) => true,
        OrderFeed::Loading | OrderFeed::Unsupported(_) | OrderFeed::Failed(_) => false,
    };
    let terms = if listed {
        match api.order_terms(side, on) {
            Ok(Outcome::Value(terms)) => terms,
            // The list stands without them; no value is shown.
            Ok(Outcome::Unsupported(_)) | Err(_) => Vec::new(),
        }
    } else {
        Vec::new()
    };
    (feed, terms)
}

fn fetch(api: &mut Api, side: TrackingSide, on: Date) -> OrderFeed {
    // Voucher entry asks for the same list, so the report asks its own permission here.
    let allowed = api.allow_report(
        ledgerly_api::security::ReportFacility::StockSummary,
        ledgerly_api::security::Action::Display,
    );
    match allowed.and_then(|()| api.order_outstanding(side, on)) {
        Ok(Outcome::Value(rows)) => OrderFeed::Rows(rows),
        Ok(Outcome::Unsupported(u)) => OrderFeed::Unsupported(unsupported_text(&u)),
        Err(e) => OrderFeed::Failed(e.to_string()),
    }
}

/// The order outstandings screen of one side.
pub struct OrderOutstandingScreen {
    side: TrackingSide,
    on: Date,
    feed: OrderFeed,
    /// The rate and value of the rows, from the same answer.
    terms: Vec<OrderTerms>,
    call: Latest<(OrderFeed, Vec<OrderTerms>)>,
    wanted: bool,
    selected: usize,
    marked: BTreeSet<usize>,
    panel: Option<PreclosePanel>,
    focus_panel: bool,
    to_save: Option<Vec<PrecloseRequest>>,
    save: Latest<Result<(), String>>,
    note: Option<String>,
    tr: Tr,
}

impl OrderOutstandingScreen {
    /// The list of `side` as on `on`.
    #[must_use]
    pub fn new(side: TrackingSide, on: Date) -> Self {
        Self {
            side,
            on,
            feed: OrderFeed::Loading,
            terms: Vec::new(),
            call: Latest::default(),
            wanted: true,
            selected: 0,
            marked: BTreeSet::new(),
            panel: None,
            focus_panel: false,
            to_save: None,
            save: Latest::default(),
            note: None,
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &OrderFeed {
        &self.feed
    }

    /// Sets what the engine said (as its answer does; for tests without a worker).
    pub fn set_feed(&mut self, feed: OrderFeed) {
        self.feed = feed;
        self.wanted = false;
    }

    /// Sets the rate and value of the rows (as its answer does; for tests without a worker).
    pub fn set_terms(&mut self, terms: Vec<OrderTerms>) {
        self.terms = terms;
    }

    /// The line under the table: the selected row's quantity pending at the order's rate and its
    /// value, or why there is none. `None` with no row, or before the engine has answered.
    #[must_use]
    pub fn value_line(&self, books: Option<&Books>) -> Option<String> {
        let OrderFeed::Rows(rows) = &self.feed else {
            return None;
        };
        let row = rows.get(self.selected)?;
        let terms = self
            .terms
            .iter()
            .find(|t| t.order == row.order && t.party == row.party && t.item == row.item)?;
        let unit = books
            .and_then(|b| {
                let item = b.masters.stock_items.get(&row.item)?;
                b.masters.units.get(&item.unit)
            })
            .map_or("", |u| u.symbol.as_str());
        let reason = match (&terms.value, terms.rate) {
            (Outcome::Value(value), Some(rate)) => {
                let discount = terms.discount_percent.map_or_else(String::new, |d| {
                    self.tr.tf(
                        "s111.order_discount",
                        &[("percent", &d.0.normalize().to_string())],
                    )
                });
                return Some(self.tr.tf(
                    "s111.order_value",
                    &[
                        ("order", &row.order),
                        ("qty", &qty_text(row.pending, unit)),
                        ("rate", &rate.0.normalize().to_string()),
                        ("discount", &discount),
                        ("value", &crate::ui::format::amount(*value)),
                    ],
                ));
            }
            (Outcome::Unsupported(u), _) => u.reason.clone(),
            (Outcome::Value(_), None) => return None,
        };
        Some(self.tr.tf(
            "s111.order_no_value",
            &[("order", &row.order), ("reason", &reason)],
        ))
    }

    /// The selected row, from 0.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The rows marked with Space, from 0, in list order.
    #[must_use]
    pub fn marked(&self) -> Vec<usize> {
        self.marked.iter().copied().collect()
    }

    /// The pre-close panel, while it is open.
    #[must_use]
    pub fn preclose_panel(&self) -> Option<&PreclosePanel> {
        self.panel.as_ref()
    }

    /// The pre-close panel to type in, while it is open.
    pub fn preclose_panel_mut(&mut self) -> Option<&mut PreclosePanel> {
        self.panel.as_mut()
    }

    /// Why the last pre-close was not saved.
    #[must_use]
    pub fn preclose_note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// Alt+W: opens the pre-close panel on the marked rows, or on the selected row when none is
    /// marked, each with the engine's Nett Balance and a blank quantity. Nothing opens without
    /// rows.
    pub fn open_preclose(&mut self) {
        let OrderFeed::Rows(rows) = &self.feed else {
            return;
        };
        let picked: Vec<usize> = if self.marked.is_empty() {
            vec![self.selected]
        } else {
            self.marked.iter().copied().collect()
        };
        let panel_rows: Vec<PrecloseRow> = picked
            .into_iter()
            .filter_map(|i| rows.get(i))
            .map(|r| PrecloseRow {
                order: r.order.clone(),
                party: r.party,
                item: r.item,
                balance: r.pending,
                qty_text: String::new(),
                reason_text: String::new(),
            })
            .collect();
        if panel_rows.is_empty() {
            return;
        }
        self.panel = Some(PreclosePanel { rows: panel_rows });
        self.focus_panel = true;
        self.note = None;
    }

    /// Alt+W in the panel (Set Quantity): each row's quantity becomes its Nett Balance, as the
    /// engine gave it.
    pub fn set_quantities(&mut self) {
        if let Some(panel) = &mut self.panel {
            for row in &mut panel.rows {
                row.qty_text = row.balance.0.normalize().to_string();
            }
        }
    }

    /// Ctrl+A in the panel: sends the typed rows to the engine, closed on the list's date. A
    /// quantity that does not read is said at once; the engine checks the rest.
    pub fn save_preclose(&mut self) {
        let Some(panel) = &self.panel else {
            return;
        };
        let mut picks = Vec::with_capacity(panel.rows.len());
        for row in &panel.rows {
            let Ok(qty) = row.qty_text.trim().parse::<Decimal>() else {
                self.note = Some(format!(
                    "{}{}",
                    self.tr.lit("Not saved: "),
                    self.tr.tf(
                        "s27.preclose.bad_qty",
                        &[("order", &row.order), ("text", row.qty_text.trim())]
                    )
                ));
                return;
            };
            picks.push(PrecloseRequest {
                order: row.order.clone(),
                party: row.party,
                item: row.item,
                qty: Qty(qty),
                reason: row.reason_text.trim().to_owned(),
            });
        }
        self.note = None;
        self.to_save = Some(picks);
    }

    fn title_text(&self) -> &'static str {
        match self.side {
            TrackingSide::Sales => "Sales order outstandings",
            TrackingSide::Purchase => "Purchase order outstandings",
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        let notes = match self.side {
            TrackingSide::Sales => tr.lit("sales orders not yet fully delivered or billed"),
            TrackingSide::Purchase => tr.lit("purchase orders not yet fully received or billed"),
        };
        format!(
            "{} {} \u{b7} {notes}",
            tr.lit("As on"),
            crate::ui::format::date_in(self.on, tr)
        )
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if self.to_save.is_some() && worker.is_none() {
            self.to_save = None;
            self.note = Some(self.tr.lit("Not saved: no company is open."));
        }
        if let Some(worker) = worker
            && let Some(picks) = self.to_save.take()
        {
            let (side, on) = (self.side, self.on);
            self.save.start(worker, move |api| {
                match api.preclose_orders(side, &picks, on) {
                    Ok(Outcome::Value(_)) => Ok(()),
                    Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
                    Err(e) => Err(e.to_string()),
                }
            });
        }
        match self.save.poll() {
            Some(Done::Ready(Ok(()))) => {
                // The orders changed: the shell reads the books again for the other screens.
                crate::shell::submit::note_changed();
                self.panel = None;
                self.marked.clear();
                self.note = None;
                self.feed = OrderFeed::Loading;
                self.wanted = true;
            }
            Some(Done::Ready(Err(e))) => {
                self.note = Some(format!("{}{e}", self.tr.lit("Not saved: ")));
            }
            Some(Done::Lost) => {
                self.note = Some(self.tr.lit("Not saved: the engine did not answer."));
            }
            None => {}
        }
        if let Some(worker) = worker
            && (self.wanted || (self.panel.is_none() && self.call.is_stale()))
        {
            self.wanted = false;
            let (side, on) = (self.side, self.on);
            self.call.start(worker, move |api| fetch_all(api, side, on));
        }
        match self.call.poll() {
            Some(Done::Ready((feed, terms))) => {
                self.feed = feed;
                self.terms = terms;
            }
            Some(Done::Lost) => {
                self.feed = OrderFeed::Failed(self.tr.lit("The list was lost. Open it again."));
            }
            None => {}
        }
    }

    /// With the panel open: Alt+W sets the quantities, Ctrl+A saves, Esc closes the panel; taken
    /// before the panel's text boxes, so a focused box does not take them.
    fn read_panel_keys(&mut self, ui: &Ui) {
        use egui::{Key, Modifiers};
        let (set, save, close) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::W),
                i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if set {
            self.set_quantities();
        }
        if save && !self.save.is_pending() {
            self.save_preclose();
        }
        if close {
            self.panel = None;
            self.note = None;
        }
    }

    /// J or Down, K or Up: moves the selection; Space marks the row; Alt+W opens the pre-close
    /// panel; Esc goes back.
    fn read_keys(&mut self, ui: &Ui) -> ScreenAction {
        use egui::{Key, Modifiers};
        if self.panel.is_some() {
            self.read_panel_keys(ui);
            return ScreenAction::Stay;
        }
        let ctx = ui.ctx();
        if ctx.egui_wants_keyboard_input() {
            return ScreenAction::Stay;
        }
        let count = match &self.feed {
            OrderFeed::Rows(rows) => rows.len(),
            OrderFeed::Loading | OrderFeed::Unsupported(_) | OrderFeed::Failed(_) => 0,
        };
        let (mut down, mut up, mut back, mut mark, mut preclose) =
            (false, false, false, false, false);
        ctx.input_mut(|i| {
            down = i.consume_key(Modifiers::NONE, Key::J)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown);
            up = i.consume_key(Modifiers::NONE, Key::K)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp);
            back = i.consume_key(Modifiers::NONE, Key::Escape);
            mark = i.consume_key(Modifiers::NONE, Key::Space);
            preclose = i.consume_key(Modifiers::ALT, Key::W);
        });
        if mark && self.selected < count && !self.marked.remove(&self.selected) {
            self.marked.insert(self.selected);
        }
        if preclose {
            self.open_preclose();
        }
        if down {
            self.selected = (self.selected + 1).min(count.saturating_sub(1));
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if back {
            ScreenAction::Pop
        } else {
            ScreenAction::Stay
        }
    }

    fn draw(&mut self, ui: &mut Ui, books: Option<&Books>) -> ScreenAction {
        let action = self.read_keys(ui);
        let title = self.tr.lit(self.title_text());
        let subtitle = self.subtitle_text(&self.tr);
        let value_line = self.value_line(books);
        crate::ui::page_head::page_head(ui, &title, Some(&subtitle), |_| {});
        egui::ScrollArea::vertical()
            .id_salt("order-outstanding-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.feed {
                OrderFeed::Loading => {
                    // The rows are on their way: a table skeleton, never a figure (s28).
                    crate::ui::card::card_flush(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&title),
                            &[crate::ui::skeleton::Col::text(1.0, 0.7), crate::ui::skeleton::Col::text(1.0, 0.6), crate::ui::skeleton::Col::text(3.0, 0.55), crate::ui::skeleton::Col::figure(1.0, 0.6), crate::ui::skeleton::Col::figure(1.0, 0.6), crate::ui::skeleton::Col::figure(1.0, 0.7)],
                            8,
                        );
                    });
                }
                OrderFeed::Rows(rows) => {
                    draw_table(ui, rows, books, self.selected, &self.marked, &self.tr);
                    draw_value_line(ui, value_line.as_deref());
                    if let Some(r) = rows.get(self.selected)
                        && !r.reasons.is_empty()
                    {
                        ui.add_space(8.0);
                        para(
                            ui,
                            &format!(
                                "{} \u{b7} {}: {}",
                                r.order,
                                self.tr.lit("Reason for Pre-Close"),
                                r.reasons.join("; ")
                            ),
                            TEXT_META,
                            tokens(ui).text_2,
                        );
                    }
                    if let Some(panel) = &mut self.panel {
                        ui.add_space(12.0);
                        let focus = std::mem::take(&mut self.focus_panel);
                        let clicked = draw_panel(
                            ui,
                            panel,
                            books,
                            self.on,
                            self.note.as_deref(),
                            focus,
                            &self.tr,
                        );
                        match clicked {
                            Some(PanelClick::Save) => {
                                if !self.save.is_pending() {
                                    self.save_preclose();
                                }
                            }
                            Some(PanelClick::Close) => {
                                self.panel = None;
                                self.note = None;
                            }
                            None => {}
                        }
                    }
                    ui.add_space(10.0);
                    para(
                        ui,
                        &self.tr.lit(
                            "A line leaves the list once its quantity is met or pre-closed. A negative balance is more moved than ordered.",
                        ),
                        TEXT_META,
                        tokens(ui).text_2,
                    );
                }
                OrderFeed::Unsupported(text) | OrderFeed::Failed(text) => {
                    note(ui, NoteKind::Bad, text);
                }
            });
        action
    }
}

/// The columns of a line: Order No., Party (the rest), then the seven fixed columns.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn columns(line: Rect) -> [Rect; 9] {
    let [track, rest @ ..] = WIDTHS;
    let fixed: f32 = rest.iter().sum();
    let mut out = [line; 9];
    out[0] = Rect::from_min_max(line.min, egui::pos2(line.left() + track, line.bottom()));
    let mut x = line.right() - fixed;
    out[1] = Rect::from_min_max(
        egui::pos2(line.left() + track, line.top()),
        egui::pos2(x, line.bottom()),
    );
    for (slot, w) in out.iter_mut().skip(2).zip(rest) {
        *slot = Rect::from_min_max(egui::pos2(x, line.top()), egui::pos2(x + w, line.bottom()));
        x += w;
    }
    out
}

fn place(right: bool) -> CellPlace {
    if right {
        CellPlace::Right
    } else {
        CellPlace::Left(table::CELL_PAD_X)
    }
}

/// A quantity with the item's unit, without trailing zeros.
fn qty_text(q: Qty, unit: &str) -> String {
    let n = q.0.normalize().to_string();
    if unit.is_empty() {
        n
    } else {
        format!("{n} {unit}")
    }
}

/// The table card: headings and one line per Order No. and item. A row marked with Space shows
/// a dot before its Order No.
#[allow(
    clippy::too_many_lines,
    reason = "nine columns, each with its own cell"
)]
fn draw_table(
    ui: &mut Ui,
    rows: &[OrderOutstanding],
    books: Option<&Books>,
    selected: usize,
    marked: &BTreeSet<usize>,
    tr: &Tr,
) {
    let t = tokens(ui);
    let k = kind(ui);
    Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(border_width(k), t.border))
        .corner_radius(RADIUS_M)
        .shadow(shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
            table::paint_head_rule(ui, head);
            let font = bold_font(ui, TEXT_META);
            let heads = [
                "Order No.",
                "Party",
                "Item",
                "Date",
                "Due on",
                "Ordered",
                "Cleared",
                "Pre-closed",
                "Nett Balance",
            ];
            let cols = columns(head);
            for (i, ((cell, text), right)) in cols.into_iter().zip(heads).zip(NUMERIC).enumerate() {
                // The Nett Balance heading carries the engine tag after it, so it starts at the
                // left.
                let last = i + 1 == cols.len();
                table::paint_cell_text(
                    ui,
                    cell,
                    1.0,
                    &tr.lit(text),
                    font.clone(),
                    t.text_3,
                    place(right && !last),
                );
                if last {
                    table::paint_engine_tag(ui, cell, &tr.lit(text), &font);
                }
            }
            let body = egui::FontId::proportional(TEXT_BODY);
            for (i, r) in rows.iter().enumerate() {
                let masters = books.map(|b| &b.masters);
                let party = masters
                    .and_then(|m| m.ledgers.get(&r.party))
                    .map_or_else(String::new, |l| l.name.clone());
                let item = masters.and_then(|m| m.stock_items.get(&r.item));
                let unit = item
                    .and_then(|it| masters.and_then(|m| m.units.get(&it.unit)))
                    .map_or_else(String::new, |u| u.symbol.clone());
                let order = if marked.contains(&i) {
                    format!("\u{2022} {}", r.order)
                } else {
                    r.order.clone()
                };
                let cells = [
                    order,
                    party,
                    item.map_or_else(String::new, |it| it.name.clone()),
                    crate::ui::format::date_in(r.order_date, tr),
                    r.due
                        .map_or_else(String::new, |d| crate::ui::format::date_in(d, tr)),
                    qty_text(r.ordered, &unit),
                    qty_text(r.fulfilled, &unit),
                    qty_text(r.preclosed, &unit),
                    qty_text(r.pending, &unit),
                ];
                let (rect, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT), Sense::hover());
                table::paint_row(
                    ui,
                    rect,
                    RowState {
                        selected: i == selected,
                        hovered: false,
                        sub: false,
                    },
                );
                for (c, ((cell, text), right)) in columns(rect)
                    .into_iter()
                    .zip(cells)
                    .zip(NUMERIC)
                    .enumerate()
                {
                    // The dates in the quiet ink, as the mock's `td.t2`.
                    let ink = if c == 3 || c == 4 { t.text_2 } else { t.text };
                    table::paint_cell_text(ui, cell, 1.0, &text, body.clone(), ink, place(right));
                }
            }
        });
}

/// The selected row's rate and value under the table (round s111).
fn draw_value_line(ui: &mut Ui, text: Option<&str>) {
    if let Some(text) = text {
        ui.add_space(8.0);
        para(ui, text, TEXT_META, tokens(ui).text_2);
    }
}

/// What a click in the pre-close panel asks for.
enum PanelClick {
    /// Pre-close (Ctrl+A).
    Save,
    /// Close (Esc).
    Close,
}

/// The panel's columns: Order No., Item (the rest), Nett Balance, Pre-Close Quantity, Reason.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn panel_columns(line: Rect) -> [Rect; 5] {
    let [order, rest @ ..] = PANEL_WIDTHS;
    let fixed: f32 = rest.iter().sum();
    let mut out = [line; 5];
    out[0] = Rect::from_min_max(line.min, egui::pos2(line.left() + order, line.bottom()));
    let mut x = line.right() - fixed;
    out[1] = Rect::from_min_max(
        egui::pos2(line.left() + order, line.top()),
        egui::pos2(x, line.bottom()),
    );
    for (slot, w) in out.iter_mut().skip(2).zip(rest) {
        *slot = Rect::from_min_max(egui::pos2(x, line.top()), egui::pos2(x + w, line.bottom()));
        x += w;
    }
    out
}

/// The pre-close panel (mock `order-outstanding.preclose`): a card with one line per row, each
/// with its Nett Balance and two text boxes, the Closed on line, the refusal if any, and the
/// buttons.
#[allow(
    clippy::too_many_lines,
    clippy::float_arithmetic,
    reason = "one drawing pass of the panel, laying out its boxes"
)]
fn draw_panel(
    ui: &mut Ui,
    panel: &mut PreclosePanel,
    books: Option<&Books>,
    on: Date,
    note_text: Option<&str>,
    focus: bool,
    tr: &Tr,
) -> Option<PanelClick> {
    let t = tokens(ui);
    let mut click = None;
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.label(
            egui::RichText::new(tr.lit("Pre-close orders"))
                .font(bold_font(ui, TEXT_BODY + 1.0))
                .color(t.text),
        );
        ui.add_space(8.0);
        let width = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
        table::paint_head_rule(ui, head);
        let font = bold_font(ui, TEXT_META);
        let heads = [
            ("Order No.", CellPlace::Left(table::CELL_PAD_X)),
            ("Item", CellPlace::Left(table::CELL_PAD_X)),
            ("Nett Balance", CellPlace::Left(table::CELL_PAD_X)),
            ("Pre-Close Quantity", CellPlace::Right),
            ("Reason for Pre-Close", CellPlace::Left(table::CELL_PAD_X)),
        ];
        for (i, (cell, (text, at))) in panel_columns(head).into_iter().zip(heads).enumerate() {
            table::paint_cell_text(ui, cell, 1.0, &tr.lit(text), font.clone(), t.text_3, at);
            if i == 2 {
                table::paint_engine_tag(ui, cell, &tr.lit(text), &font);
            }
        }
        let body = egui::FontId::proportional(TEXT_BODY);
        let masters = books.map(|b| &b.masters);
        for (i, row) in panel.rows.iter_mut().enumerate() {
            let item = masters.and_then(|m| m.stock_items.get(&row.item));
            let unit = item
                .and_then(|it| masters.and_then(|m| m.units.get(&it.unit)))
                .map_or_else(String::new, |u| u.symbol.clone());
            let (rect, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT + 6.0), Sense::hover());
            table::paint_row(
                ui,
                rect,
                RowState {
                    selected: i == 0,
                    hovered: false,
                    sub: false,
                },
            );
            let cols = panel_columns(rect);
            table::paint_cell_text(
                ui,
                cols[0],
                1.0,
                &row.order,
                body.clone(),
                t.text,
                CellPlace::Left(table::CELL_PAD_X),
            );
            table::paint_cell_text(
                ui,
                cols[1],
                1.0,
                &item.map_or_else(String::new, |it| it.name.clone()),
                body.clone(),
                t.text,
                CellPlace::Left(table::CELL_PAD_X),
            );
            table::paint_cell_text(
                ui,
                cols[2],
                1.0,
                &qty_text(row.balance, &unit),
                body.clone(),
                t.text,
                CellPlace::Right,
            );
            let qty_box = cols[3].shrink2(vec2(6.0, 4.0));
            let qty = ui.put(
                qty_box,
                egui::TextEdit::singleline(&mut row.qty_text)
                    .align(egui::Align2::RIGHT_CENTER)
                    .desired_width(qty_box.width()),
            );
            crate::ui::a11y::name(
                ui,
                &qty,
                egui::Role::TextInput,
                &tr.lit("Pre-Close Quantity"),
            );
            crate::ui::a11y::focus_ring(ui, &qty, qty_box);
            if focus && i == 0 {
                qty.request_focus();
            }
            let reason_box = cols[4].shrink2(vec2(6.0, 4.0));
            let reason = ui.put(
                reason_box,
                egui::TextEdit::singleline(&mut row.reason_text).desired_width(reason_box.width()),
            );
            crate::ui::a11y::name(
                ui,
                &reason,
                egui::Role::TextInput,
                &tr.lit("Reason for Pre-Close"),
            );
            crate::ui::a11y::focus_ring(ui, &reason, reason_box);
        }
        ui.add_space(10.0);
        para(
            ui,
            &tr.tf(
                "s27.preclose.closed_on",
                &[("date", &crate::ui::format::date_in(on, tr))],
            ),
            TEXT_BODY,
            t.text_2,
        );
        if let Some(text) = note_text {
            ui.add_space(8.0);
            note(ui, NoteKind::Bad, text);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if button(
                ui,
                &tr.lit("Pre-close"),
                Some("Ctrl+A"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                click = Some(PanelClick::Save);
            }
            if button(ui, &tr.lit("Close"), Some("Esc"), ButtonKind::Secondary).clicked() {
                click = Some(PanelClick::Close);
            }
        });
    });
    click
}

impl Screen for OrderOutstandingScreen {
    fn key_bar_name(&self, tr: &Tr) -> String {
        if self.panel.is_some() {
            tr.lit("Pre-close orders")
        } else {
            tr.lit(self.title_text())
        }
    }

    fn title(&self, tr: &Tr) -> String {
        tr.lit(self.title_text())
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if self.panel.is_some() {
            return vec![
                KeyHint::new("Alt+W", tr.lit("Set Quantity")),
                KeyHint::new("Ctrl+A", tr.lit("Pre-close")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        vec![
            KeyHint::new("J / K", tr.lit("Move")),
            KeyHint::new("Space", tr.lit("Select")),
            KeyHint::new("Alt+W", tr.lit("Pre-close")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.call.is_pending() || self.wanted || self.save.is_pending() || self.to_save.is_some()
        {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.draw(ui, ctx.books.as_ref())
    }
}
