//! A `table.t` drawn the way the mock lays it out (index.html:148-150): columns of fixed or
//! remaining width, a bold heading line over a rule, then body lines whose height follows their
//! tallest cell (text wraps, as in a browser), each with a rule under it.
//!
//! `TableBuilder` gives every row one height and clips long text, so it cannot draw the mock's
//! wrapping rows. Here each cell is a closure drawn into its own column, and the line takes the
//! height of the tallest. The table fills the width it is given; put it in [`super::card::card_flush`]
//! for a table that runs edge to edge, or in a padded card for one inside a panel.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align, Label, Layout, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2};

use super::switch::switch;
use super::table::{CELL_PAD_X, SELECTED_BAR, T_HEAD_HEIGHT, T_ROW_HEIGHT, paint_cell_rule};
use super::{bold_font, para_text, tokens};
use crate::theme::{TEXT_BODY, TEXT_META};

/// Vertical padding of a body cell (`td{padding:7px 10px}`).
const PAD_Y: f32 = 7.0;

/// The width of one column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Width {
    /// Exactly this many points, padding included.
    Fixed(f32),
    /// An equal share of what the fixed columns leave.
    Rest,
}

/// One cell: draws itself into a top-down `Ui` as wide as its column less the padding.
pub type Cell<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A cell of body text.
pub fn text(value: &str) -> Cell<'_> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(Label::new(para_text(value, TEXT_BODY, t.text)).wrap());
    })
}

/// A cell of secondary text (`.t2`).
pub fn muted(value: &str) -> Cell<'_> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(Label::new(para_text(value, TEXT_BODY, t.text_2)).wrap());
    })
}

/// A cell of body text it owns.
pub fn text_owned<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(Label::new(para_text(&value, TEXT_BODY, t.text)).wrap());
    })
}

/// A cell of secondary text it owns (`.t2`).
pub fn muted_owned<'a>(value: String) -> Cell<'a> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(Label::new(para_text(&value, TEXT_BODY, t.text_2)).wrap());
    })
}

/// A cell holding a read-only switch named `name`.
pub fn switch_cell(on: bool, name: &str) -> Cell<'_> {
    Box::new(move |ui| {
        switch(ui, on, Sense::hover(), name);
    })
}

/// Draws the table at the cursor and returns where it was drawn.
pub fn table(
    ui: &mut Ui,
    widths: &[Width],
    head: Option<&[&str]>,
    rows: Vec<Vec<Cell<'_>>>,
) -> Rect {
    table_rows(ui, widths, head, rows, None).0
}

/// Draws the table like [`table`], with the line at `selected` filled and marked (`tr.sel`), and
/// returns where the table was drawn and where each body line was.
pub fn table_rows(
    ui: &mut Ui,
    widths: &[Width],
    head: Option<&[&str]>,
    rows: Vec<Vec<Cell<'_>>>,
    selected: Option<usize>,
) -> (Rect, Vec<Rect>) {
    let need = least_width(widths);
    let room = ui.available_width();
    if need <= room + 0.5 {
        return lay_out(ui, widths, head, rows, selected, room);
    }
    let salt = ("mock-table", ui.next_auto_id());
    egui::ScrollArea::horizontal()
        .id_salt(salt)
        .show(ui, |ui| lay_out(ui, widths, head, rows, selected, need))
        .inner
}

/// The narrowest a [`Width::Rest`] column is drawn: a name of a few words wraps in it by words, not
/// by letters.
const REST_MIN: f32 = 90.0;

/// The width a table needs: its fixed columns, and [`REST_MIN`] for each of the others. A table
/// with less room than this scrolls sideways (round s110: before, its flexible columns shrank to
/// one letter and the fixed ones ran over them).
fn least_width(widths: &[Width]) -> f32 {
    widths
        .iter()
        .map(|w| match w {
            Width::Fixed(x) => *x,
            Width::Rest => REST_MIN,
        })
        .sum()
}

/// [`table_rows`] in `total` points of width.
fn lay_out(
    ui: &mut Ui,
    widths: &[Width],
    head: Option<&[&str]>,
    rows: Vec<Vec<Cell<'_>>>,
    selected: Option<usize>,
    total: f32,
) -> (Rect, Vec<Rect>) {
    let t = tokens(ui);
    let fixed: f32 = widths
        .iter()
        .map(|w| if let Width::Fixed(x) = w { *x } else { 0.0 })
        .sum();
    let flexible = widths.iter().filter(|w| **w == Width::Rest).count();
    let share = if flexible == 0 {
        0.0
    } else {
        ((total - fixed) / f32::from(u8::try_from(flexible).unwrap_or(u8::MAX))).max(0.0)
    };
    let cols: Vec<f32> = widths
        .iter()
        .map(|w| match w {
            Width::Fixed(x) => *x,
            Width::Rest => share,
        })
        .collect();
    let left = ui.cursor().min.x;
    let top = ui.cursor().min.y;
    let mut y = top;
    if let Some(head) = head {
        let mut x = left;
        for (label, w) in head.iter().zip(&cols) {
            ui.painter().text(
                pos2(x + CELL_PAD_X, y + T_HEAD_HEIGHT / 2.0 - 0.5),
                egui::Align2::LEFT_CENTER,
                label,
                bold_font(ui, TEXT_META),
                t.text_3,
            );
            x += w;
        }
        paint_cell_rule(
            ui,
            Rect::from_min_size(pos2(left, y), vec2(total, T_HEAD_HEIGHT)),
        );
        y += T_HEAD_HEIGHT;
    }
    let mut lines = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        // The fill goes under the cells, whose height is not known until they are drawn.
        let fill = ui.painter().add(egui::Shape::Noop);
        let mut content = 0.0_f32;
        let mut x = left;
        for (cell, w) in row.into_iter().zip(&cols) {
            let area = Rect::from_min_size(
                pos2(x + CELL_PAD_X, y + PAD_Y),
                vec2((w - 2.0 * CELL_PAD_X).max(1.0), 1000.0),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(Layout::top_down(Align::Min)),
            );
            cell(&mut child);
            content = content.max(child.min_rect().height());
            x += w;
        }
        let height = (content + 2.0 * PAD_Y + 1.0).max(T_ROW_HEIGHT);
        let line = Rect::from_min_size(pos2(left, y), vec2(total, height));
        if selected == Some(index) {
            ui.painter()
                .set(fill, egui::Shape::rect_filled(line, 0.0, t.accent_soft));
            let bar = Rect::from_min_size(line.min, vec2(SELECTED_BAR, height));
            ui.painter().rect_filled(bar, 0.0, t.accent);
        }
        paint_cell_rule(ui, line);
        lines.push(line);
        y += height;
    }
    let (_, rect) = ui.allocate_space(vec2(total, y - top));
    (rect, lines)
}

/// A heading for a panel (`h2` in a `.card.pad`): the bold 16 point title, with an optional icon.
pub fn panel_title(ui: &mut Ui, glyph: Option<super::icon::Icon>, title: &str) {
    let t = tokens(ui);
    ui.horizontal(|ui| {
        if let Some(glyph) = glyph {
            super::icon::icon(ui, glyph, t.text_2);
            ui.add_space(6.0);
        }
        ui.label(
            RichText::new(title)
                .font(bold_font(ui, crate::theme::TEXT_H2))
                .color(t.text),
        );
    });
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::{Cell, Width, least_width, table_rows, text};

    // derived: 90 + 110 fixed and one flexible column of at least 90 need 290 points. In 200
    // points the table keeps 290 and scrolls, so the name has a column to wrap in; in 500 it
    // fills the 500.
    #[test]
    fn a_table_with_too_little_room_scrolls_and_never_squeezes_a_name() {
        let widths = [Width::Fixed(90.0), Width::Rest, Width::Fixed(110.0)];
        assert!((least_width(&widths) - 290.0).abs() < 0.01);
        for (room, expected) in [(200.0, 290.0), (500.0, 500.0)] {
            let ctx = egui::Context::default();
            let mut drawn = 0.0;
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(room);
                let row: Vec<Cell<'_>> = vec![
                    text("JV/0001"),
                    text("Deccan Civil Contractors"),
                    text("900.00"),
                ];
                drawn = table_rows(ui, &widths, None, vec![row], None).0.width();
            });
            out.drop_without_applying_deltas();
            assert!((drawn - expected).abs() < 0.5, "{drawn} for {room}");
        }
    }
}
