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

use egui::{Frame, Rect, Sense, Ui, vec2};
use ledgerly_api::{Api, OrderOutstanding, TrackingSide};
use ledgerly_core::{Date, Outcome, Qty};
use ledgerly_model::Books;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::note::{NoteKind, note};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT};
use crate::ui::{bold_font, kind, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Widths of the Order No., Item, Date, Due on, Ordered, Cleared and Pending columns; the Party
/// column takes the rest.
const WIDTHS: [f32; 7] = [120.0, 200.0, 110.0, 110.0, 100.0, 100.0, 120.0];
/// Which columns are figures, set to the right.
const NUMERIC: [bool; 8] = [false, false, false, false, false, true, true, true];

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

fn fetch(api: &mut Api, side: TrackingSide, on: Date) -> OrderFeed {
    match api.order_outstanding(side, on) {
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
    call: Latest<OrderFeed>,
    wanted: bool,
    selected: usize,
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
            call: Latest::default(),
            wanted: true,
            selected: 0,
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

    /// The selected row, from 0.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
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
        if let Some(worker) = worker
            && self.wanted
        {
            self.wanted = false;
            let (side, on) = (self.side, self.on);
            self.call.start(worker, move |api| fetch(api, side, on));
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => self.feed = feed,
            Some(Done::Lost) => {
                self.feed = OrderFeed::Failed(self.tr.lit("The list was lost. Open it again."));
            }
            None => {}
        }
    }

    /// J or Down, K or Up: moves the selection; Esc goes back.
    fn read_keys(&mut self, ui: &Ui) -> ScreenAction {
        use egui::{Key, Modifiers};
        let ctx = ui.ctx();
        if ctx.egui_wants_keyboard_input() {
            return ScreenAction::Stay;
        }
        let count = match &self.feed {
            OrderFeed::Rows(rows) => rows.len(),
            OrderFeed::Loading | OrderFeed::Unsupported(_) | OrderFeed::Failed(_) => 0,
        };
        let (mut down, mut up, mut back) = (false, false, false);
        ctx.input_mut(|i| {
            down = i.consume_key(Modifiers::NONE, Key::J)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown);
            up = i.consume_key(Modifiers::NONE, Key::K)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp);
            back = i.consume_key(Modifiers::NONE, Key::Escape);
        });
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
        crate::ui::page_head::page_head(ui, &title, Some(&subtitle), |_| {});
        egui::ScrollArea::vertical()
            .id_salt("order-outstanding-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.feed {
                OrderFeed::Loading => {
                    crate::ui::card::card(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        para(
                            ui,
                            &self.tr.lit("Asking the stock engine..."),
                            TEXT_BODY,
                            tokens(ui).text_2,
                        );
                    });
                }
                OrderFeed::Rows(rows) => {
                    draw_table(ui, rows, books, self.selected, &self.tr);
                    ui.add_space(10.0);
                    para(
                        ui,
                        &self.tr.lit(
                            "A line leaves the list once its quantity is met. A negative pending quantity is more moved than ordered. The list comes from the stock engine.",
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

/// The columns of a line: Order No., Party (the rest), then the six fixed columns.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn columns(line: Rect) -> [Rect; 8] {
    let [track, rest @ ..] = WIDTHS;
    let fixed: f32 = rest.iter().sum();
    let mut out = [line; 8];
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

/// The table card: headings and one line per Order No. and item.
#[allow(
    clippy::too_many_lines,
    reason = "eight columns, each with its own cell"
)]
fn draw_table(
    ui: &mut Ui,
    rows: &[OrderOutstanding],
    books: Option<&Books>,
    selected: usize,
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
                "Pending",
            ];
            let cols = columns(head);
            for (i, ((cell, text), right)) in cols.into_iter().zip(heads).zip(NUMERIC).enumerate() {
                // The Pending heading carries the engine tag after it, so it starts at the left.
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
                let cells = [
                    r.order.clone(),
                    party,
                    item.map_or_else(String::new, |it| it.name.clone()),
                    crate::ui::format::date_in(r.order_date, tr),
                    r.due
                        .map_or_else(String::new, |d| crate::ui::format::date_in(d, tr)),
                    qty_text(r.ordered, &unit),
                    qty_text(r.fulfilled, &unit),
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

impl Screen for OrderOutstandingScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit(self.title_text())
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        vec![
            KeyHint::new("J / K", tr.lit("Move")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.call.is_pending() || self.wanted {
            ui.ctx().request_repaint();
        }
        self.draw(ui, ctx.books.as_ref())
    }
}
