//! The day book (mock v2: `day-book.default`, `day-book.month`, `day-book.empty`; render at
//! index.html lines 1636-1660, the `table.t` rules at lines 148-158).
//!
//! The engine's day book is one row per voucher with the columns `Date`, `Voucher type`,
//! `Voucher no.`, `Amount` and `Status`, and the row label is the party (or the first ledger when
//! there is no party). This module maps those columns by their heading and draws them in the
//! mock's order, with the party as the Particulars column, in a card painted to the mock's
//! `table.t` lines ([`crate::ui::table::paint_row`]).
//!
//! The facade adds three columns after those (`ledgerly-api` `day_book_meta`): `Narration`,
//! `Entered by` and `Origin`. The screen draws the narration as a second line under the party
//! (index.html:1651, `div.meta`), Entered by in the secondary ink and the origin as the mock does:
//! `Typed` in the meta ink, an accepted AI draft as an AI badge with the reader's words
//! ("Plain-words draft, accepted"). What the engine does not record is not drawn (no attachment or
//! bank rule is stored, so no "Image attached" or "Bank rule").
//! The engine's `Status` column is empty for a regular voucher; any other status is a badge at the
//! right of the Origin cell, and is spoken last.
//!
//! Period tabs: `Day` is the single day that ends the report's period; the month tab (named after
//! that day's month, as the mock's "November") runs from the first of that month to the same day.
//! A period that is neither selects no tab. Both are plain periods handed to the engine; no
//! voucher is counted here.

use egui::{Frame, Rect, Role, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use ledgerly_api::{AiFeature, EntryOrigin};
use ledgerly_core::{Date, DrCr, Period};

use super::text::{amount_on_side, cell_text};
use super::{TableEvents, ViewCell, ViewReport, ViewRow};
use crate::keymap::Action;
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_H2, TEXT_META, border_width, shadow_1};
use crate::ui::badge::{BadgeKind, badge_width, paint_badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::Icon;
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, T_TOTAL_HEIGHT};
use crate::ui::{a11y, format};
use crate::ui::{bold_font, kind, tokens};

/// The footnote under the table (index.html:1657, without the Ctrl+I sentence: the original
/// proposal is not shown from the day book yet).
pub const NOT_RECORDED: &str = "An AI badge means a person accepted an AI draft; the voucher itself is ordinary and the engine computed its figures.";

/// The lines under the table: the engine's notes, then [`NOT_RECORDED`] when the release has the
/// assistant. With no AI in the release no voucher carries an AI badge, so the sentence about
/// the badge is left out (UX review F-24).
#[must_use]
pub fn foot_lines(notes: &[String]) -> Vec<&str> {
    let ai = crate::release::ai_enabled().then_some(NOT_RECORDED);
    notes.iter().map(String::as_str).chain(ai).collect()
}

/// Index of the `Day` tab.
pub const DAY_TAB: usize = 0;
/// Index of the month tab.
pub const MONTH_TAB: usize = 1;

/// Where the day book's columns sit in the engine's report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayColumns {
    /// Column of the voucher date.
    pub date: usize,
    /// Column of the voucher type.
    pub kind: usize,
    /// Column of the voucher number.
    pub number: usize,
    /// Column of the voucher amount.
    pub amount: usize,
    /// Column of the status.
    pub status: usize,
}

/// Finds the day book's columns by their headings. `None` when any of them is missing, so the
/// caller draws the report as it is rather than showing a figure under the wrong heading.
#[must_use]
pub fn day_columns(columns: &[String]) -> Option<DayColumns> {
    let find = |name: &str| columns.iter().position(|column| column.as_str() == name);
    Some(DayColumns {
        date: find("Date")?,
        kind: find("Voucher type")?,
        number: find("Voucher no.")?,
        amount: find("Amount")?,
        status: find("Status")?,
    })
}

/// Where the facade's extra columns sit, when the report has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtraColumns {
    /// Column of the narration.
    pub narration: Option<usize>,
    /// Column of who entered the voucher.
    pub by: Option<usize>,
    /// Column of how it was entered.
    pub origin: Option<usize>,
}

/// Finds the `Narration`, `Entered by` and `Origin` columns by heading; each is `None` when the
/// report does not carry it.
#[must_use]
pub fn extra_columns(columns: &[String]) -> ExtraColumns {
    let find = |name: &str| columns.iter().position(|column| column.as_str() == name);
    ExtraColumns {
        narration: find("Narration"),
        by: find("Entered by"),
        origin: find("Origin"),
    }
}

/// The labels of the two tabs: `Day`, and the month of the day the period ends on, in full
/// (index.html:1645: "November").
#[must_use]
pub fn tab_labels(period: Period) -> [String; 2] {
    [crate::i18n::lit("Day"), month_name(period.to())]
}

/// The month of `d` in full, as the mock's tab writes it.
fn month_name(d: Date) -> String {
    crate::ui::format::month_name_in(d.month(), &crate::i18n::current())
}

/// The tab that shows `period`: `Day` for a single day, the month tab for the first of a month
/// to a later day of it, and `None` for any other period.
#[must_use]
pub fn tab_of(period: Period) -> Option<usize> {
    if period.from() == period.to() {
        Some(DAY_TAB)
    } else if period_of_tab(period, MONTH_TAB) == Some(period) {
        Some(MONTH_TAB)
    } else {
        None
    }
}

/// The period a tab shows, ending on the day `period` ends on. `None` only if the calendar cannot
/// hold the date, which the caller then ignores.
#[must_use]
pub fn period_of_tab(period: Period, tab: usize) -> Option<Period> {
    let end = period.to();
    let start = if tab == DAY_TAB {
        end
    } else {
        Date::from_calendar_date(end.year(), end.month(), 1).ok()?
    };
    Period::new(start, end).ok()
}

/// One piece of the page subtitle: text, or a key drawn as a keycap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubPart {
    /// Plain text.
    Text(String),
    /// A key, drawn as a keycap.
    Key(&'static str),
}

/// The page subtitle in pieces: for a day, the day and how to change it with keycaps
/// (index.html:1644: "20 Nov 2026 · F2 another date · Alt+F2 a period"); for a range, the range
/// (index.html:1644: "1 to 21 Nov 2026 · every voucher, in order").
#[must_use]
pub fn subtitle_parts(period: Period) -> Vec<SubPart> {
    let (from, to) = (period.from(), period.to());
    if from == to {
        return vec![
            SubPart::Text(format!("{} \u{00B7} ", format::date(to))),
            SubPart::Key("F2"),
            SubPart::Text(format!(
                " {} \u{00B7} ",
                crate::i18n::t("daybook.another_date")
            )),
            SubPart::Key("Alt+F2"),
            SubPart::Text(format!(" {}", crate::i18n::t("daybook.a_period"))),
        ];
    }
    let range = if from.year() == to.year() && from.month() == to.month() {
        crate::i18n::tf(
            "daybook.range",
            &[("from", &from.day().to_string()), ("to", &format::date(to))],
        )
    } else {
        crate::i18n::tf(
            "daybook.range",
            &[("from", &format::date(from)), ("to", &format::date(to))],
        )
    };
    vec![SubPart::Text(crate::i18n::tf(
        "daybook.every_voucher",
        &[("range", &range)],
    ))]
}

/// [`subtitle_parts`] with the one voucher type listed first, once F4 has chosen it.
#[must_use]
pub fn subtitle_of_type(period: Period, voucher_type: Option<&str>) -> Vec<SubPart> {
    let mut parts = subtitle_parts(period);
    if let Some(name) = voucher_type {
        parts.insert(0, SubPart::Text(format!("{name} \u{00B7} ")));
    }
    parts
}

/// The page subtitle as plain text (keys by name).
#[must_use]
pub fn subtitle(period: Period) -> String {
    subtitle_parts(period)
        .into_iter()
        .map(|part| match part {
            SubPart::Text(text) => text,
            SubPart::Key(key) => key.to_owned(),
        })
        .collect()
}

/// The title of the empty state: no vouchers on the day, or in the range.
#[must_use]
pub fn empty_title(period: Period) -> String {
    if period.from() == period.to() {
        crate::i18n::tf("s111.day.none_on", &[("day", &format::date(period.to()))])
    } else {
        crate::i18n::tf(
            "s111.day.none_between",
            &[
                ("from", &format::date(period.from())),
                ("to", &format::date(period.to())),
            ],
        )
    }
}

/// [`empty_title`], which names the one voucher type listed once F4 has chosen it.
#[must_use]
pub fn empty_title_of_type(period: Period, voucher_type: Option<&str>) -> String {
    let title = empty_title(period);
    match voucher_type {
        Some(name) => format!("{name}: {title}"),
        None => title,
    }
}

/// The sentence under the empty title: what to do next, with the voucher keys.
pub const EMPTY_SENTENCE: &str =
    "Start with a voucher key. Every voucher you save lands here, with who entered it.";

/// The buttons under the empty day book, each with the voucher it opens and its key
/// (index.html:1646: Sales F8, Purchase F9, Payment F5, Receipt F6).
pub const EMPTY_ACTIONS: [(&str, &str, Action); 4] = [
    ("Sales", "F8", Action::NewSales),
    ("Purchase", "F9", Action::NewPurchase),
    ("Payment", "F5", Action::NewPayment),
    ("Receipt", "F6", Action::NewReceipt),
];

/// Draws the empty day book in a card (index.html:1646): the book icon, the title, the sentence
/// and the four voucher buttons, then the footnote under it. Returns the voucher the user chose
/// to start, and the footnote's rectangle.
pub(super) fn draw_empty(
    ui: &mut Ui,
    report: &ViewReport,
    voucher_type: Option<&str>,
) -> (Option<Action>, Rect) {
    let t = tokens(ui);
    let k = kind(ui);
    let mut chosen = None;
    Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(border_width(k), t.border))
        .corner_radius(RADIUS_M)
        .shadow(shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                crate::ui::icon::paint(ui.painter(), icon_rect, Icon::Book, t.text_3);
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(empty_title_of_type(report.params.period, voucher_type))
                        .font(bold_font(ui, TEXT_H2))
                        .color(t.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(crate::i18n::lit(EMPTY_SENTENCE))
                        .size(TEXT_BODY)
                        .color(t.text_2),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let widths: f32 = EMPTY_ACTIONS
                        .iter()
                        .map(|(label, key, _)| {
                            button_width(ui, &crate::i18n::lit(label), key) + 8.0
                        })
                        .sum();
                    ui.add_space(((ui.available_width() - widths) / 2.0).max(0.0));
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for (label, key, action) in EMPTY_ACTIONS {
                        let label = crate::i18n::lit(label);
                        if button(ui, &label, Some(key), ButtonKind::Secondary).clicked() {
                            chosen = Some(action);
                        }
                    }
                });
                ui.add_space(40.0);
            });
        });
    ui.add_space(6.0);
    let foot = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
            for line in foot_lines(&report.notes) {
                ui.label(
                    egui::RichText::new(crate::ui::format::dates_in_text(&crate::i18n::lit(line)))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
            }
        })
        .response
        .rect;
    (chosen, foot)
}

/// The width a button reading `label` with `key` takes, so a row of buttons can be centred.
fn button_width(ui: &Ui, label: &str, key: &str) -> f32 {
    let font = egui::FontId::proportional(TEXT_BODY);
    let galley = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), tokens(ui).text)
            .size()
            .x
    };
    // 12 px padding each side, 8 between the label and the keycap, 14 of keycap padding.
    galley(label) + galley(key) + 12.0 * 2.0 + 8.0 + 14.0
}

/// The Date cell as the mock writes dates (`fmtDate`, "20 Nov 2026"); any other cell as
/// [`cell_text`] writes it.
#[must_use]
pub fn date_text(cell: &ViewCell) -> String {
    match cell {
        ViewCell::Date(d) => format::date(*d),
        ViewCell::Amount(_)
        | ViewCell::Signed(_)
        | ViewCell::Qty(_)
        | ViewCell::Text(_)
        | ViewCell::Empty
        | ViewCell::Provisional { .. }
        | ViewCell::Unsupported(_) => cell_text(cell),
    }
}

/// The Amount cell: the voucher's total with no side word, as the mock's `inr(vTotal(v))`. The
/// engine writes a voucher's amount as its debit total, so only a credit figure keeps its side.
#[must_use]
pub fn amount_text(cell: &ViewCell) -> String {
    amount_on_side(cell, DrCr::Dr)
}

/// The total row's label: the number of vouchers (index.html:1655: "5 vouchers").
#[must_use]
pub fn total_label(count: usize) -> String {
    if count == 1 {
        crate::i18n::t("daybook.one_voucher")
    } else {
        crate::i18n::tf("daybook.n_vouchers", &[("count", &count.to_string())])
    }
}

/// The height of each line of the table, top to bottom: the heading, `rows` vouchers, and the
/// total when there is one (the `table.t` geometry, see [`crate::ui::table`]).
#[must_use]
pub fn line_heights(rows: usize, total: bool) -> Vec<f32> {
    let mut out = Vec::with_capacity(rows.saturating_add(2));
    out.push(T_HEAD_HEIGHT);
    out.extend(std::iter::repeat_n(T_ROW_HEIGHT, rows));
    if total {
        out.push(T_TOTAL_HEIGHT);
    }
    out
}

/// Fixed column widths, left to right: Date, Type, No.; Particulars takes what is left, then
/// Amount, Entered by and Origin. Read off the mock's capture at 1280 by 800 (the Amount column
/// ends at x 973, Entered by at 1080, Origin runs to the card edge).
const DATE_W: f32 = 133.0;
const TYPE_W: f32 = 100.0;
const NUMBER_W: f32 = 100.0;
const AMOUNT_W: f32 = 130.0;
const BY_W: f32 = 107.0;
const ORIGIN_W: f32 = 175.0;
const PARTICULARS_MIN: f32 = 160.0;
/// The columns of fixed width, all but Particulars.
const FIXED_W: f32 = DATE_W + TYPE_W + NUMBER_W + AMOUNT_W + BY_W + ORIGIN_W;
/// What the narration line adds to a row's height (the mock's rows are 51 and 33 tall).
const META_LINE: f32 = 17.0;
/// The padding over and under a cell's text.
const PAD_Y: f32 = 7.0;

/// The seven column rectangles of a line, left to right: Date, Type, No., Particulars, Amount,
/// Entered by, Origin.
fn column_rects(rect: Rect) -> [Rect; 7] {
    let particulars = (rect.width() - FIXED_W).max(PARTICULARS_MIN);
    let widths = [
        DATE_W,
        TYPE_W,
        NUMBER_W,
        particulars,
        AMOUNT_W,
        BY_W,
        ORIGIN_W,
    ];
    let mut x = rect.left();
    widths.map(|w| {
        let r = Rect::from_min_max(pos2(x, rect.top()), pos2(x + w, rect.bottom()));
        x += w;
        r
    })
}

/// The text of the cell at `index`, empty when the column is absent or the cell is not text.
fn text_at(row: &ViewRow, index: Option<usize>) -> String {
    index
        .and_then(|i| row.cells.get(i))
        .map_or_default(cell_text)
}

/// The height of a voucher line: one text line, plus the narration line when there is one.
#[must_use]
pub fn row_height(has_narration: bool) -> f32 {
    if has_narration {
        T_ROW_HEIGHT + META_LINE
    } else {
        T_ROW_HEIGHT
    }
}

/// Draws the vouchers in a card that hugs them (index.html:1650-1656), then the footnote under
/// the card in the mock's `meta` style. A list taller than the screen scrolls inside the card,
/// with the footnote still in view (B7). Clicking a row selects it and double-clicking opens it.
/// Returns the events and the footnote's rectangle.
pub(super) fn draw(
    ui: &mut Ui,
    report: &ViewReport,
    columns: DayColumns,
    selected: usize,
    scroll_to_selected: bool,
) -> (TableEvents, Rect) {
    let t = tokens(ui);
    let k = kind(ui);
    let mut events = TableEvents::default();
    let foot_id = ui.make_persistent_id(("u7-day-book-foot", report.token.0.as_str()));
    let foot_height = ui.data(|d| d.get_temp::<f32>(foot_id)).unwrap_or(40.0);
    let room = (ui.available_height() - foot_height - T_HEAD_HEIGHT - 8.0).max(T_ROW_HEIGHT * 3.0);
    let least = FIXED_W + PARTICULARS_MIN;
    let wide = least > ui.available_width() - 2.0 * border_width(k);
    let mut body = |ui: &mut Ui| {
        let card = Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(k), t.border))
            .corner_radius(RADIUS_M)
            .shadow(shadow_1(k));
        card.show(ui, |ui| {
            let width = ui.available_width().max(least);
            ui.set_min_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
            paint_heading(ui, head);
            events = draw_rows(ui, report, columns, selected, scroll_to_selected, room);
        });
    };
    // Narrower than its columns, the table scrolls sideways (round s111: on a 1024 window the
    // Origin column was cut at the edge and could not be reached).
    if wide {
        crate::ui::sideways::table(ui, "u7-day-book-wide", body);
    } else {
        body(ui);
    }
    ui.add_space(6.0);
    let foot = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
            for line in foot_lines(&report.notes) {
                ui.label(
                    egui::RichText::new(crate::ui::format::dates_in_text(&crate::i18n::lit(line)))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
            }
        })
        .response
        .rect;
    ui.data_mut(|d| d.insert_temp(foot_id, foot.height()));
    (events, foot)
}

/// The heading line in the `th` style.
fn paint_heading(ui: &Ui, rect: Rect) {
    let t = tokens(ui);
    table::paint_head_rule(ui, rect);
    let font = bold_font(ui, TEXT_META);
    let [date, kind, number, particulars, amount, by, origin] = column_rects(rect);
    let left = CellPlace::Left(table::CELL_PAD_X);
    for (r, label) in [
        (date, "Date"),
        (kind, "Type"),
        (number, "No."),
        (particulars, "Particulars"),
        (by, "Entered by"),
        (origin, "Origin"),
    ] {
        table::paint_cell_text(
            ui,
            r,
            1.0,
            &crate::i18n::lit(label),
            font.clone(),
            t.text_3,
            left,
        );
    }
    table::paint_cell_text(
        ui,
        amount,
        1.0,
        &crate::i18n::lit("Amount"),
        font,
        t.text_3,
        CellPlace::Right,
    );
}

/// The voucher rows and the total, in a scroll area at most `max_height` tall.
fn draw_rows(
    ui: &mut Ui,
    report: &ViewReport,
    columns: DayColumns,
    selected: usize,
    scroll_to_selected: bool,
    max_height: f32,
) -> TableEvents {
    let mut events = TableEvents::default();
    ScrollArea::vertical()
        .id_salt(("u7-day-book-rows", report.token.0.as_str()))
        .max_height(max_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            let extra = extra_columns(&report.columns);
            for (index, row) in report.rows.iter().enumerate() {
                let height = row_height(!text_at(row, extra.narration).is_empty());
                let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
                let state = RowState {
                    selected: index == selected,
                    hovered: response.hovered(),
                    sub: false,
                };
                let name = paint_voucher(ui, rect, report, columns, index, state);
                a11y::name(ui, &response, Role::Row, &name);
                a11y::focus_ring(ui, &response, rect);
                if state.selected && scroll_to_selected {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    events.clicked = Some(index);
                }
                if response.double_clicked() {
                    events.opened = Some(index);
                }
            }
            if !report.totals.is_empty() {
                let (rect, _) = ui.allocate_exact_size(vec2(width, T_TOTAL_HEIGHT), Sense::hover());
                paint_total(ui, rect, report, columns);
            }
        });
    events
}

/// One voucher: date, type, number, party with its narration under it, amount, who entered it
/// and how. Type and Entered by are in the mock's secondary ink (`td.t2`); a status other than
/// regular is a badge at the right of the Origin cell.
///
/// Returns what a screen reader says for the row: the words and the figure as drawn, in column
/// order, the status last.
fn paint_voucher(
    ui: &Ui,
    rect: Rect,
    report: &ViewReport,
    columns: DayColumns,
    index: usize,
    state: RowState,
) -> String {
    let Some(row) = report.rows.get(index) else {
        return String::new();
    };
    let t = tokens(ui);
    table::paint_row(ui, rect, state);
    let font = egui::FontId::proportional(TEXT_BODY);
    let cell = |i: usize| row.cells.get(i);
    let [date, kind, number, particulars, amount, by, origin] = column_rects(rect);
    let left = CellPlace::Left(table::CELL_PAD_X);
    let extra = extra_columns(&report.columns);
    // The cells as text, once each, so the spoken name and the painted cells agree.
    let date_text_of = cell(columns.date).map_or_default(date_text);
    let kind_text_of = cell(columns.kind).map_or_default(cell_text);
    let number_text_of = cell(columns.number).map_or_default(cell_text);
    let status_text_of = cell(columns.status).map_or_default(cell_text);
    let figure = cell(columns.amount).map_or_default(amount_text);
    let narration = text_at(row, extra.narration);
    let by_text = text_at(row, extra.by);
    let origin_text = text_at(row, extra.origin);
    // Spoken in the order the columns are drawn: date, type, number, particulars, narration,
    // amount, entered by, origin; the status last.
    let name = a11y::join(&[
        date_text_of.as_str(),
        kind_text_of.as_str(),
        number_text_of.as_str(),
        row.label.as_str(),
        narration.as_str(),
        figure.as_str(),
        by_text.as_str(),
        origin_text.as_str(),
        status_text_of.as_str(),
    ]);
    for (r, text, ink) in [
        (date, date_text_of, t.text),
        (kind, kind_text_of, t.text_2),
        (number, number_text_of, t.text),
        (by, by_text, t.text_2),
    ] {
        table::paint_cell_text(ui, r, 1.0, &text, font.clone(), ink, left);
    }
    paint_particulars(ui, particulars, &row.label, &narration);
    table::paint_cell_text(ui, amount, 1.0, &figure, font, t.text, CellPlace::Right);
    paint_origin(ui, origin, &origin_text, &status_text_of);
    name
}

/// The party, with the narration under it in the meta ink when there is one.
fn paint_particulars(ui: &Ui, rect: Rect, label: &str, narration: &str) {
    let t = tokens(ui);
    let font = egui::FontId::proportional(TEXT_BODY);
    let left = CellPlace::Left(table::CELL_PAD_X);
    if narration.is_empty() {
        table::paint_cell_text(ui, rect, 1.0, label, font, t.text, left);
        return;
    }
    // `td{padding:7px 10px}`: the two lines sit between the paddings, not on the row's rule.
    let middle = rect.bottom() - 1.0 - PAD_Y - META_LINE;
    let top = Rect::from_min_max(
        pos2(rect.left(), rect.top() + PAD_Y),
        pos2(rect.right(), middle),
    );
    let bottom = Rect::from_min_size(pos2(rect.left(), middle), vec2(rect.width(), META_LINE));
    table::paint_cell_text(ui, top, 0.0, label, font, t.text, left);
    table::paint_cell_text(
        ui,
        bottom,
        0.0,
        narration,
        egui::FontId::proportional(TEXT_META),
        t.text_3,
        left,
    );
}

/// The badge the Origin cell draws for `origin` (the facade's [`EntryOrigin::label`]), with its
/// words in the current language: an accepted draft is an AI badge (an accept the log does not
/// tie to a feature reads "AI draft, accepted"), an import or a voucher from a bank rule a neutral
/// one. `None` is meta text.
fn origin_badge(origin: &str) -> Option<(BadgeKind, String)> {
    if origin == EntryOrigin::AiDraft.label() {
        return Some((BadgeKind::Ai, crate::i18n::lit("AI draft, accepted")));
    }
    if origin == EntryOrigin::Imported.label() {
        return Some((BadgeKind::Neutral, crate::i18n::lit("Imported")));
    }
    if origin == EntryOrigin::BankRule.label() {
        return Some((BadgeKind::Neutral, crate::i18n::lit("Bank rule")));
    }
    AiFeature::ALL
        .into_iter()
        .map(|feature| EntryOrigin::AcceptedDraft(feature).label())
        .find(|label| *label == origin)
        .map(|label| (BadgeKind::Ai, crate::i18n::lit(label)))
}

/// The origin: `Typed` as meta text, an accepted AI draft as the AI badge, an import as a neutral
/// badge, and any other word the engine gives as meta text. A status other than regular is a
/// neutral badge at the right edge. An origin badge with no room beside it is meta text instead,
/// cut to the room there is, so the two never overlap.
fn paint_origin(ui: &Ui, rect: Rect, origin: &str, status: &str) {
    let t = tokens(ui);
    let x = rect.left() + table::CELL_PAD_X;
    let y = rect.center().y;
    let status_left = (!status.is_empty()).then(|| status_left(rect, badge_width(ui, status)));
    let room = Rect::from_min_max(
        rect.min,
        pos2(status_left.unwrap_or(rect.right()), rect.bottom()),
    );
    let badge = origin_badge(origin);
    let words = match &badge {
        Some((_, words)) => words.clone(),
        None => super::generic::fixed_words(origin).unwrap_or_else(|| origin.to_owned()),
    };
    if let Some((kind, words)) =
        badge.filter(|(_, words)| status_left.is_none() || badge_fits(room, badge_width(ui, words)))
    {
        paint_badge(ui, x, y, kind, &words);
    } else {
        table::paint_cell_text(
            ui,
            room,
            1.0,
            &words,
            egui::FontId::proportional(TEXT_META),
            t.text_3,
            CellPlace::Left(table::CELL_PAD_X),
        );
    }
    if let Some(left) = status_left {
        paint_badge(ui, left, y, BadgeKind::Neutral, status);
    }
}

/// The left edge of a status badge `width` wide, at the right of the Origin cell `cell`.
fn status_left(cell: Rect, width: f32) -> f32 {
    (cell.right() - table::CELL_PAD_X - width).max(cell.left() + table::CELL_PAD_X)
}

/// Whether an origin badge `width` wide fits in `room`, the part of the Origin cell left of the
/// status badge, with the cell's padding on both sides.
fn badge_fits(room: Rect, width: f32) -> bool {
    width + 2.0 * table::CELL_PAD_X <= room.width()
}

/// Whether every listed voucher is of one voucher type, so the engine's total is that type's.
///
/// The product's Day Book shows a total once it lists one voucher type ("Day Book > F4 (Voucher
/// Type), and select the Debit Note voucher type. You can also see the Total amount from your
/// debit notes.", <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05). Its help
/// names no total over types mixed together.
fn one_voucher_type(report: &ViewReport, columns: DayColumns) -> bool {
    let mut kinds = report.rows.iter().map(|r| r.cells.get(columns.kind));
    let Some(first) = kinds.next() else {
        return false;
    };
    first.is_some() && kinds.all(|kind| kind == first)
}

/// The total row: the number of vouchers, semibold between the total rules, and the engine's total
/// when every voucher is of one type ([`one_voucher_type`]). A mixed list shows no amount: one
/// figure adding receipts, payments, sales and journals together means nothing (UX review F-24).
fn paint_total(ui: &Ui, rect: Rect, report: &ViewReport, columns: DayColumns) {
    let t = tokens(ui);
    table::paint_total_rules(ui, rect);
    let font = bold_font(ui, TEXT_BODY);
    let [date, _, _, _, amount, _, _] = column_rects(rect);
    let label_rect = Rect::from_min_max(date.min, pos2(amount.left(), rect.bottom()));
    table::paint_cell_text(
        ui,
        label_rect,
        3.0,
        &total_label(report.rows.len()),
        font.clone(),
        t.text,
        CellPlace::Left(table::CELL_PAD_X),
    );
    if one_voucher_type(report, columns) {
        let figure = report
            .totals
            .get(columns.amount)
            .map_or_default(amount_text);
        table::paint_cell_text(ui, amount, 3.0, &figure, font, t.text, CellPlace::Right);
    }
}

#[cfg(test)]
mod a11y_names {
    //! Card S7: a voucher row reads its cells in the order they are drawn, so a screen reader
    //! hears the same sequence as the eye.
    //!
    //! derived: the day book draws Date, Voucher type, Voucher no., particulars (the row label),
    //! Amount and Status from left to right (`column_rects`). The spoken name follows that order.
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::screens::report_view::{ReportToken, ViewDetail, ViewParams, ViewRow, ViewRowKind};
    use crate::ui::table::RowState;
    use egui::{RawInput, pos2, vec2};
    use ledgerly_core::{Paise, Period, SignedAmount};
    use time::macros::date;

    fn voucher_report() -> ViewReport {
        ViewReport {
            token: ReportToken("day book".to_owned()),
            title: "Day Book".to_owned(),
            params: ViewParams {
                period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
                detail: ViewDetail::Condensed,
            },
            columns: ["Date", "Voucher type", "Voucher no.", "Amount", "Status"]
                .map(str::to_owned)
                .to_vec(),
            rows: vec![ViewRow {
                key: None,
                label: "Sharma Traders".to_owned(),
                depth: 0,
                kind: ViewRowKind::Voucher,
                cells: vec![
                    ViewCell::Date(date!(2026 - 11 - 20)),
                    ViewCell::Text("Sales".to_owned()),
                    ViewCell::Text("12".to_owned()),
                    ViewCell::Amount(SignedAmount::dr(Paise::new(120_000))),
                    ViewCell::Text("Paid".to_owned()),
                ],
            }],
            totals: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// What `paint_voucher` returns for the first row of `report`, drawn in a headless context.
    fn spoken(report: &ViewReport) -> String {
        let columns = day_columns(&report.columns).expect("the day book headings");
        let ctx = egui::Context::default();
        let mut name = String::new();
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 24.0));
            let state = RowState {
                selected: false,
                hovered: false,
                sub: false,
            };
            name = paint_voucher(ui, rect, report, columns, 0, state);
        });
        out.drop_without_applying_deltas();
        name
    }

    #[test]
    fn a_voucher_row_reads_its_cells_in_column_order() {
        // derived: the cells in drawn order are the date, the type, the number, the particulars,
        // the amount and then the status. The amount is the voucher total (1,200.00, debit, so no
        // side word), and the date is written as the mock writes it (20 Nov 2026).
        assert_eq!(
            spoken(&voucher_report()),
            "20 Nov 2026, Sales, 12, Sharma Traders, 1,200.00, Paid"
        );
    }

    #[test]
    fn an_accepted_draft_of_a_named_reader_is_an_ai_badge_with_its_words() {
        // provenance: the mock's day book Origin cell (index.html, `day-book` render) draws
        // `badge(v.ai + ", accepted", "b-ai", "spark")`; PY/0315 has `ai:'Plain-words draft'` and
        // PB/0141 `ai:'Bill photo draft'`. An import is a neutral badge; Typed is meta text.
        assert_eq!(
            origin_badge("Plain-words draft, accepted"),
            Some((BadgeKind::Ai, "Plain-words draft, accepted".to_owned()))
        );
        assert_eq!(
            origin_badge("Bill photo draft, accepted"),
            Some((BadgeKind::Ai, "Bill photo draft, accepted".to_owned()))
        );
        assert_eq!(
            origin_badge("AI draft"),
            Some((BadgeKind::Ai, "AI draft, accepted".to_owned()))
        );
        assert_eq!(
            origin_badge("Imported"),
            Some((BadgeKind::Neutral, "Imported".to_owned()))
        );
        assert_eq!(origin_badge("Typed"), None);
    }

    #[test]
    fn an_origin_badge_never_reaches_the_status_badge() {
        // derived: in an Origin cell 175 wide from x 100 with 10 of padding, a status badge 85
        // wide starts at 100 + 175 - 10 - 85 = 180, so 80 is left for the origin. A badge 80 wide
        // needs 80 + 2 x 10 = 100: it does not fit. One 60 wide needs exactly 80: it fits.
        let cell = Rect::from_min_max(pos2(100.0, 0.0), pos2(275.0, 32.0));
        let left = status_left(cell, 85.0);
        assert!((left - 180.0).abs() < 0.01, "{left}");
        let room = Rect::from_min_max(cell.min, pos2(left, cell.bottom()));
        assert!(!badge_fits(room, 80.0));
        assert!(badge_fits(room, 60.0));
    }

    #[test]
    fn a_voucher_from_a_bank_rule_is_a_neutral_bank_rule_badge() {
        // provenance: the mock's day book Origin cell (index.html, `day-book` render) draws
        // `badge('Bank rule','b-n','check')` for `v.ai==='Bank rule'` (round s48).
        assert_eq!(
            origin_badge("Bank rule"),
            Some((BadgeKind::Neutral, "Bank rule".to_owned()))
        );
    }
}

#[cfg(test)]
mod total_and_footnote {
    //! UX review F-24: the day book's total row adds receipts, payments, sales and journals into
    //! one figure that means nothing, and its footnote explains AI badges in a release with no AI.
    //!
    //! derived: a sale of 1,200.00 and a payment of 800.00, with the engine's total 2,000.00. The
    //! total row reads "2 vouchers" and shows no 2,000.00. Two sales of the same amounts show it
    //! ("You can also see the Total amount from your debit notes",
    //! <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05). The badge sentence is
    //! there only when the release has the assistant.
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "test code: the fixture is known to build"
    )]

    use super::*;
    use crate::release::set_ai_enabled;
    use crate::screens::report_view::{
        ReportToken, ViewDetail, ViewParams, ViewReport, ViewRow, ViewRowKind,
    };
    use egui::RawInput;
    use ledgerly_core::{Paise, Period, SignedAmount};
    use time::macros::date;

    fn voucher(kind: &str, party: &str, number: &str, paise: i64) -> ViewRow {
        ViewRow {
            key: None,
            label: party.to_owned(),
            depth: 0,
            kind: ViewRowKind::Voucher,
            cells: vec![
                ViewCell::Date(date!(2026 - 11 - 20)),
                ViewCell::Text(kind.to_owned()),
                ViewCell::Text(number.to_owned()),
                ViewCell::Amount(SignedAmount::dr(Paise::new(paise))),
                ViewCell::Text(String::new()),
            ],
        }
    }

    fn report(second_kind: &str) -> ViewReport {
        ViewReport {
            token: ReportToken("day book".to_owned()),
            title: "Day Book".to_owned(),
            params: ViewParams {
                period: Period::new(date!(2026 - 11 - 20), date!(2026 - 11 - 20)).unwrap(),
                detail: ViewDetail::Condensed,
            },
            columns: ["Date", "Voucher type", "Voucher no.", "Amount", "Status"]
                .map(str::to_owned)
                .to_vec(),
            rows: vec![
                voucher("Sales", "Sharma Traders", "12", 120_000),
                voucher(second_kind, "Patil Agencies", "13", 80_000),
            ],
            totals: vec![
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Empty,
                ViewCell::Amount(SignedAmount::dr(Paise::new(200_000))),
                ViewCell::Empty,
            ],
            notes: Vec::new(),
        }
    }

    fn painted(second_kind: &str) -> Vec<String> {
        let report = report(second_kind);
        let columns = day_columns(&report.columns).expect("the day book headings");
        let ctx = egui::Context::default();
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _drawn = draw(ui, &report, columns, 0, false);
        });
        let texts = out
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::epaint::Shape::Text(t) = &clipped.shape {
                    Some(t.galley.text().to_owned())
                } else {
                    None
                }
            })
            .collect();
        out.drop_without_applying_deltas();
        texts
    }

    #[test]
    fn the_total_row_counts_the_vouchers_and_adds_no_amounts() {
        set_ai_enabled(false);
        let texts = painted("Payment");
        assert!(texts.iter().any(|t| t == "2 vouchers"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "1,200.00"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("2,000")), "{texts:?}");
    }

    #[test]
    fn a_list_of_one_voucher_type_shows_its_total() {
        set_ai_enabled(false);
        let texts = painted("Sales");
        assert!(texts.iter().any(|t| t == "2 vouchers"), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("2,000.00")), "{texts:?}");
    }

    #[test]
    fn the_ai_badge_sentence_is_only_in_a_release_with_the_assistant() {
        set_ai_enabled(false);
        assert!(!painted("Payment").iter().any(|t| t == NOT_RECORDED));
        assert_eq!(foot_lines(&[]), Vec::<&str>::new());
        set_ai_enabled(true);
        assert!(painted("Payment").iter().any(|t| t == NOT_RECORDED));
        assert_eq!(foot_lines(&["n".to_owned()]), ["n", NOT_RECORDED]);
    }
}
