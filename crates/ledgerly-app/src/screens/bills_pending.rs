//! Sales and purchase bills pending (round s25): the tracking numbers whose delivery or receipt
//! notes are not yet fully billed, laid out as the mock's `bills-pending.sales` and
//! `bills-pending.purchase` states (`design/mock-v2/index.html`, `SCREENS['bills-pending']`).
//!
//! Source: the Purchase Bills Pending page (<https://help.tallysolutions.com/purchase-bills-pending/>,
//! read 2026-11-29) lists receipt notes not yet billed, and a partly billed note stays in it; the
//! delivery note page (<https://help.tallysolutions.com/delivery-note/>) names the sales side.
//! Every quantity is the engine's ([`ledgerly_api::Api::tracking_pending`]); the screen only
//! writes the party's and the item's names.

use egui::{Frame, Rect, Sense, Ui, vec2};
use ledgerly_api::{Api, TrackingPending, TrackingSide};
use ledgerly_core::{Date, Outcome, Qty};
use ledgerly_model::Books;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::note::{NoteKind, note};
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT};
use crate::ui::{bold_font, kind, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// Widths of the Tracking No., Item, Date, Noted, Billed and Pending columns; the Party column
/// takes the rest.
const WIDTHS: [f32; 6] = [140.0, 220.0, 120.0, 110.0, 110.0, 130.0];
/// Which columns are figures, set to the right.
const NUMERIC: [bool; 7] = [false, false, false, false, true, true, true];

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingFeed {
    /// The first answer has not come.
    Loading,
    /// The list.
    Rows(Vec<TrackingPending>),
    /// The engine does not support the list; the words say why.
    Unsupported(String),
    /// The call failed.
    Failed(String),
}

fn fetch(api: &mut Api, side: TrackingSide, on: Date) -> PendingFeed {
    // Voucher entry asks for the same list, so the report asks its own permission here.
    let allowed = api.allow_report(
        ledgerly_api::security::ReportFacility::StockSummary,
        ledgerly_api::security::Action::Display,
    );
    match allowed.and_then(|()| api.tracking_pending(side, on)) {
        Ok(Outcome::Value(rows)) => PendingFeed::Rows(rows),
        Ok(Outcome::Unsupported(u)) => PendingFeed::Unsupported(unsupported_text(&u)),
        Err(e) => PendingFeed::Failed(e.to_string()),
    }
}

/// The bills pending screen of one side.
pub struct BillsPendingScreen {
    side: TrackingSide,
    on: Date,
    feed: PendingFeed,
    call: Latest<PendingFeed>,
    wanted: bool,
    selected: usize,
    tr: Tr,
}

impl BillsPendingScreen {
    /// The list of `side` as on `on`.
    #[must_use]
    pub fn new(side: TrackingSide, on: Date) -> Self {
        Self {
            side,
            on,
            feed: PendingFeed::Loading,
            call: Latest::default(),
            wanted: true,
            selected: 0,
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &PendingFeed {
        &self.feed
    }

    /// Sets what the engine said (as its answer does; for tests without a worker).
    pub fn set_feed(&mut self, feed: PendingFeed) {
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
            TrackingSide::Sales => "Sales bills pending",
            TrackingSide::Purchase => "Purchase bills pending",
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        let notes = match self.side {
            TrackingSide::Sales => tr.lit("delivery notes not yet fully billed"),
            TrackingSide::Purchase => tr.lit("receipt notes not yet fully billed"),
        };
        format!(
            "{} {} \u{b7} {notes}",
            tr.lit("As on"),
            crate::ui::format::date_in(self.on, tr)
        )
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if let Some(worker) = worker
            && (self.wanted || self.call.is_stale())
        {
            self.wanted = false;
            let (side, on) = (self.side, self.on);
            self.call.start(worker, move |api| fetch(api, side, on));
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => self.feed = feed,
            Some(Done::Lost) => {
                self.feed = PendingFeed::Failed(self.tr.lit("The list was lost. Open it again."));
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
            PendingFeed::Rows(rows) => rows.len(),
            PendingFeed::Loading | PendingFeed::Unsupported(_) | PendingFeed::Failed(_) => 0,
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
            .id_salt("bills-pending-body")
            .auto_shrink([false, false])
            .show(ui, |ui| match &self.feed {
                PendingFeed::Loading => {
                    // The rows are on their way: a table skeleton, never a figure (s28).
                    crate::ui::card::card_flush(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        crate::ui::skeleton::table(
                            ui,
                            &crate::ui::skeleton::loading(&title),
                            &[
                                crate::ui::skeleton::Col::text(1.0, 0.7),
                                crate::ui::skeleton::Col::text(1.0, 0.6),
                                crate::ui::skeleton::Col::text(3.0, 0.55),
                                crate::ui::skeleton::Col::figure(1.0, 0.6),
                                crate::ui::skeleton::Col::figure(1.0, 0.6),
                            ],
                            8,
                        );
                    });
                }
                PendingFeed::Rows(rows) => {
                    draw_table(ui, rows, books, self.selected, &self.tr);
                    ui.add_space(10.0);
                    para(
                        ui,
                        &self
                            .tr
                            .lit("A negative pending quantity is a bill made before its goods."),
                        TEXT_META,
                        tokens(ui).text_2,
                    );
                }
                PendingFeed::Unsupported(text) | PendingFeed::Failed(text) => {
                    note(ui, NoteKind::Bad, text);
                }
            });
        action
    }
}

/// The columns of a line: Tracking No., Party (the rest), then the five fixed columns.
#[allow(clippy::float_arithmetic, reason = "laying out the columns")]
fn columns(line: Rect) -> [Rect; 7] {
    let [track, rest @ ..] = WIDTHS;
    let fixed: f32 = rest.iter().sum();
    let mut out = [line; 7];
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

/// The table card: headings and one line per tracking number and item.
fn draw_table(
    ui: &mut Ui,
    rows: &[TrackingPending],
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
                "Tracking No.",
                "Party",
                "Item",
                "Date",
                "Noted",
                "Billed",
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
                    r.tracking.clone(),
                    party,
                    item.map_or_else(String::new, |it| it.name.clone()),
                    crate::ui::format::date_in(r.first_date, tr),
                    qty_text(r.noted, &unit),
                    qty_text(r.billed, &unit),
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
                    // The date in the quiet ink, as the mock's `td.t2`.
                    let ink = if c == 3 { t.text_2 } else { t.text };
                    table::paint_cell_text(ui, cell, 1.0, &text, body.clone(), ink, place(right));
                }
            }
        });
}

impl Screen for BillsPendingScreen {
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
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.draw(ui, ctx.books.as_ref())
    }
}
