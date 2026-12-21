//! The table of a group company's report: columns as wide as their figures, so none of them is ever
//! off the window or cut, the rows' fills and rules as the other reports have them, and the reason
//! of a provisional figure in a note under the table instead of in every cell it touches.

#![allow(
    clippy::float_arithmetic,
    reason = "layout arithmetic in points; no figure of the books is computed here"
)]

use egui::{FontId, Frame, Rect, Role, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use ledgerly_api::Cell;

use crate::i18n::lit;
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::badge::{BadgeKind, badge_width, paint_badge};
use crate::ui::table::{
    CELL_PAD_X, CellPlace, INDENT_STEP, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, T_TOTAL_HEIGHT,
    paint_cell_text, paint_head_rule, paint_row, paint_total_rules,
};
use crate::ui::{a11y, bold_font, format, kind, tokens};

/// What marks a provisional figure's text in a row; the table draws it as the badge the other
/// reports have.
const PROVISIONAL_MARK: &str = " (provisional)";
/// What a cell says when a member's figure is not supported; the reason is a note.
const UNSUPPORTED: &str = "Not supported yet";
/// The least width of the label column.
const LABEL_LEAST: f32 = 200.0;
/// Gap between the badge and the figure after it.
const BADGE_GAP: f32 = 6.0;

/// A cell as the table shows it: the figure as the engine gave it, without the reason it is
/// provisional or not supported, which [`reasons`] puts under the table.
pub(super) fn cell_text(cell: &Cell) -> String {
    match cell {
        Cell::Amount(a) => format::balance(*a),
        Cell::Signed(p) => format::amount(*p),
        Cell::Qty(q) => format::quantity(*q),
        Cell::Text(s) => s.clone(),
        Cell::Date(d) => format::date(*d),
        Cell::Empty => String::new(),
        Cell::Provisional { amount, .. } => {
            format!("{}{PROVISIONAL_MARK}", format::balance(*amount))
        }
        Cell::Unsupported(_) => UNSUPPORTED.to_owned(),
    }
}

/// The notes a report needs for the marks in its cells: each reason once, and none that a note of
/// the report already gives.
pub(super) fn reasons<'a>(cells: impl Iterator<Item = &'a Cell>, notes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for cell in cells {
        let (said, line) = match cell {
            Cell::Provisional { reason, .. } => (reason, format!("Provisional: {reason}")),
            Cell::Unsupported(u) => (
                &u.reason,
                format!("{UNSUPPORTED}: {} ({})", u.what, u.reason),
            ),
            Cell::Amount(_)
            | Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Empty => continue,
        };
        if !out.contains(&line) && !notes.iter().any(|note| note.contains(said.as_str())) {
            out.push(line);
        }
    }
    out
}

/// The figure of a cell's text, and whether it is provisional.
fn figure(text: &str) -> (&str, bool) {
    text.strip_suffix(PROVISIONAL_MARK)
        .map_or((text, false), |figure| (figure, true))
}

/// The words a cell draws: "Not supported yet" in the language on screen, a figure as it is.
fn drawn(text: &str) -> String {
    if text == UNSUPPORTED {
        lit(text)
    } else {
        text.to_owned()
    }
}

/// The table's lines, in the language on screen.
pub(super) struct Lines<'a> {
    /// The headings, the label column's first.
    pub heads: Vec<String>,
    /// The rows: the label, then one text per column.
    pub rows: &'a [Vec<String>],
    /// The totals row, or none.
    pub totals: Vec<String>,
}

/// Draws the table and returns the selected line's rectangle. It fills the page; when its columns
/// need more than that, it scrolls across.
pub(super) fn draw(ui: &mut Ui, lines: &Lines<'_>, selected: usize) -> Option<Rect> {
    let widths = column_widths(ui, lines);
    let page = ui.available_width() - 2.0 * border_width(kind(ui));
    let need: f32 = widths.iter().sum();
    let mut selected_rect = None;
    let mut body = |ui: &mut Ui| {
        let t = tokens(ui);
        let k = kind(ui);
        Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(k), t.border))
            .corner_radius(RADIUS_M)
            .shadow(shadow_1(k))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let spare = (page - need).max(0.0);
                selected_rect = draw_lines(ui, lines, &widths, need + spare, selected);
            });
    };
    if need > page {
        ScrollArea::horizontal()
            .id_salt("group-report-wide")
            .show(ui, body);
    } else {
        body(ui);
    }
    selected_rect
}

/// The width each column needs for its longest text; the label column takes what is left over.
fn column_widths(ui: &Ui, lines: &Lines<'_>) -> Vec<f32> {
    let bold = bold_font(ui, TEXT_BODY);
    let head = bold_font(ui, TEXT_META);
    let ink = tokens(ui).text;
    let text_width = |text: &str, font: &FontId| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), ink)
            .size()
            .x
    };
    let mark = BADGE_GAP + badge_width(ui, &lit("Provisional"));
    lines
        .heads
        .iter()
        .enumerate()
        .map(|(col, heading)| {
            let cells = lines
                .rows
                .iter()
                .chain(std::iter::once(&lines.totals))
                .filter_map(|line| line.get(col));
            let widest = cells
                .map(|text| {
                    if col == 0 {
                        let (words, indent) = label(text);
                        return text_width(words, &bold) + indent;
                    }
                    let (figure, provisional) = figure(text);
                    text_width(&drawn(figure), &bold) + if provisional { mark } else { 0.0 }
                })
                .fold(text_width(heading, &head), f32::max);
            let width = (widest + 2.0 * CELL_PAD_X).ceil();
            if col == 0 {
                width.max(LABEL_LEAST)
            } else {
                width
            }
        })
        .collect()
}

/// A row's label without the spaces that nest it, and the indent they stand for: two spaces a level.
fn label(text: &str) -> (&str, f32) {
    let words = text.trim_start_matches(' ');
    let spaces = u8::try_from(text.len().saturating_sub(words.len())).unwrap_or(u8::MAX);
    (words, INDENT_STEP * f32::from(spaces / 2))
}

/// The heading, the rows and the total, `total` points wide.
fn draw_lines(
    ui: &mut Ui,
    lines: &Lines<'_>,
    widths: &[f32],
    total: f32,
    selected: usize,
) -> Option<Rect> {
    let t = tokens(ui);
    let mut selected_rect = None;
    let (head, _) = ui.allocate_exact_size(vec2(total, T_HEAD_HEIGHT), Sense::hover());
    paint_head_rule(ui, head);
    let font = bold_font(ui, TEXT_META);
    for (col, (cell, text)) in cells(head, widths)
        .into_iter()
        .zip(&lines.heads)
        .enumerate()
    {
        let place = if col == 0 {
            CellPlace::Left(CELL_PAD_X)
        } else {
            CellPlace::Right
        };
        paint_cell_text(ui, cell, 1.0, text, font.clone(), t.text_3, place);
    }
    for (n, line) in lines.rows.iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(vec2(total, T_ROW_HEIGHT), Sense::hover());
        let state = RowState {
            selected: n == selected,
            hovered: response.hovered(),
            sub: false,
        };
        let parts: Vec<&str> = line.iter().map(|text| text.trim()).collect();
        a11y::name(ui, &response, Role::Row, &a11y::join(&parts));
        paint_row(ui, rect, state);
        let font = if state.selected {
            bold_font(ui, TEXT_BODY)
        } else {
            FontId::proportional(TEXT_BODY)
        };
        paint_line(ui, rect, widths, line, &font, 1.0);
        if state.selected {
            selected_rect = Some(rect);
        }
    }
    if !lines.totals.is_empty() {
        let (rect, _) = ui.allocate_exact_size(vec2(total, T_TOTAL_HEIGHT), Sense::hover());
        paint_total_rules(ui, rect);
        paint_line(
            ui,
            rect,
            widths,
            &lines.totals,
            &bold_font(ui, TEXT_BODY),
            3.0,
        );
    }
    selected_rect
}

/// The cells of `line`: the figure columns at the right, the label column over the rest.
fn cells(line: Rect, widths: &[f32]) -> Vec<Rect> {
    let mut out = Vec::with_capacity(widths.len());
    let mut right = line.right();
    for width in widths.iter().skip(1).rev() {
        out.push(Rect::from_min_max(
            pos2(right - width, line.top()),
            pos2(right, line.bottom()),
        ));
        right -= width;
    }
    out.push(Rect::from_min_max(line.min, pos2(right, line.bottom())));
    out.reverse();
    out
}

/// Paints a row's label and figures.
fn paint_line(ui: &Ui, rect: Rect, widths: &[f32], line: &[String], font: &FontId, rule: f32) {
    let t = tokens(ui);
    for (col, (cell, text)) in cells(rect, widths).into_iter().zip(line).enumerate() {
        if col == 0 {
            let (words, indent) = label(text);
            let place = CellPlace::Left(CELL_PAD_X + indent);
            paint_cell_text(ui, cell, rule, words, font.clone(), t.text, place);
            continue;
        }
        let (figure, provisional) = figure(text);
        let figure = drawn(figure);
        paint_cell_text(
            ui,
            cell,
            rule,
            &figure,
            font.clone(),
            t.text,
            CellPlace::Right,
        );
        if provisional {
            let word = lit("Provisional");
            let width = ui
                .painter()
                .layout_no_wrap(figure, font.clone(), t.text)
                .size()
                .x;
            let left = cell.right() - CELL_PAD_X - width - BADGE_GAP - badge_width(ui, &word);
            paint_badge(ui, left, cell.center().y, BadgeKind::Warn, &word);
        }
    }
}

#[cfg(test)]
mod tests {
    //! provenance: derived. The reason is a made-up sentence; what is checked is where it is said.
    use ledgerly_core::{DrCr, Paise, SignedAmount, Unsupported};

    use super::*;

    fn provisional() -> Cell {
        Cell::Provisional {
            amount: SignedAmount {
                amount: Paise::new(300_000),
                side: DrCr::Cr,
            },
            reason: "a purchase came late".to_owned(),
        }
    }

    #[test]
    fn a_provisional_cell_holds_its_figure_and_the_reason_is_said_once() {
        // derived: 3,00,000 paise are Rs 3,000.00.
        let cells = [provisional(), Cell::Empty, provisional()];
        assert_eq!(cell_text(&cells[0]), "3,000.00 Cr (provisional)");
        assert_eq!(figure("3,000.00 Cr (provisional)"), ("3,000.00 Cr", true));
        assert_eq!(
            reasons(cells.iter(), &[]),
            ["Provisional: a purchase came late"]
        );
        let said = ["Profit is provisional (a purchase came late).".to_owned()];
        assert_eq!(reasons(cells.iter(), &said), Vec::<String>::new());
    }

    #[test]
    fn an_unsupported_cell_says_so_and_its_reason_is_a_note() {
        let cell = Cell::Unsupported(Unsupported {
            what: "closing stock".to_owned(),
            reason: "no rate".to_owned(),
        });
        assert_eq!(cell_text(&cell), "Not supported yet");
        assert_eq!(
            reasons([cell].iter(), &[]),
            ["Not supported yet: closing stock (no rate)"]
        );
    }

    #[test]
    fn two_spaces_are_one_level_of_indent() {
        assert_eq!(label("    Cash"), ("Cash", 2.0 * INDENT_STEP));
        assert_eq!(label("Total"), ("Total", 0.0));
    }
}
