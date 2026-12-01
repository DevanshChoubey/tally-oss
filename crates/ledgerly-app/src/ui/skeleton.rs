//! Skeleton: rounded blocks shaped like the screen that is loading, with a soft band sweeping
//! across them left to right (`.skel` in mock v2, DESIGN.md "Skeleton").
//!
//! A skeleton never carries a figure: the blocks hold no text, no digit and no fake data, and a
//! stale result is never drawn as if it were current. Each group of blocks is one progress node
//! for a screen reader, named for what loads ("Loading Balance sheet"); the blocks themselves are
//! not in the accessibility tree.
//!
//! The band. The mock paints each block with one gradient fixed to the window
//! (`background-attachment: fixed`), `300%` of the window wide with stops at 40, 50 and 60%, and
//! moves it from `background-position: 100%` to `0%` in 1.4 s, linearly. For a window `V` points
//! wide and a phase `p` in `0..1` that puts the band's centre at `V * (2p - 0.5)` and its half
//! width at `0.3V`, the same for every block, so the bands of all blocks line up. The mock rests
//! at `background-position: 55%`, which is phase 0.45: the centre at 40% of the window.
//!
//! Motion. [`Motion::Animated`] moves the band and asks for the next frame, only while a group is
//! on screen. [`Motion::Still`] (the Reduce motion setting) draws the plain blocks and asks for
//! nothing. [`Motion::Fixed`] rests the band at one phase (snapshots).

use egui::accesskit::Role;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Context, CornerRadius, Id, Pos2, Rect, Stroke, Ui, Vec2, WidgetInfo};

use super::tokens;
use crate::theme::{RADIUS_S, RADIUS_XS, SPACE_2, SPACE_4};

/// Height of one placeholder bar, in points.
pub const BAR_HEIGHT: f32 = 12.0;
/// Height of a bar in a table's header row, in points (`.skel-th .skel{height:10px}`).
pub const HEAD_BAR_HEIGHT: f32 = 10.0;
/// The gap between stacked lines, in points (`.skel{margin:12px 0}`).
pub const LINE_GAP: f32 = 12.0;
/// One sweep of the band, in seconds (`animation: skel 1.4s linear infinite`).
pub const CYCLE_SECS: f64 = 1.4;
/// The phase the mock rests at (`background-position: 55%`): the band's centre at 40%.
pub const SETTLED_PHASE: f32 = 0.45;

const HEADER_ROW: f32 = 30.0;
const BODY_ROW: f32 = 36.0;
const CELL_PAD: f32 = 12.0;
const FIELD_BOX: f32 = 34.0;
const FIELD_LABEL: f32 = 10.0;
const FIELD_GAP_X: f32 = 16.0;
const FIELD_GAP_Y: f32 = 14.0;
/// Samples taken across each rounded end of a block, so the band follows the curve.
const CORNER_SAMPLES: u8 = 4;

/// `n` as an `f32` for layout sums (counts here are small; a huge one saturates).
fn count(n: usize) -> f32 {
    u16::try_from(n).map_or(f32::from(u16::MAX), f32::from)
}

/// How skeletons move.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Motion {
    /// The band sweeps across the blocks (the default).
    #[default]
    Animated,
    /// No band and no repaint: Reduce motion is on.
    Still,
    /// The band rests at this phase (`0..1`) and nothing repaints: snapshots.
    Fixed(f32),
}

fn motion_id() -> Id {
    Id::unique("ledgerly.skeleton.motion")
}

fn shown_id() -> Id {
    Id::unique("ledgerly.skeleton.shown")
}

fn books_problem_id() -> Id {
    Id::unique("ledgerly.skeleton.books_problem")
}

/// The shell says, each frame, whether reading the open company's books failed. A screen that
/// waits for the books then says so in words instead of drawing a skeleton that never ends.
pub fn note_books_problem(ctx: &Context, problem: bool) {
    ctx.data_mut(|d| d.insert_temp(books_problem_id(), problem));
}

fn books_problem(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(books_problem_id()))
        .unwrap_or(false)
}

/// What a screen draws without books: with a company open and its books on their way, a form
/// skeleton named for `title`; with no company, or a read that failed, `sentence`.
pub fn waiting_for_books(ui: &mut Ui, company_open: bool, title: &str, sentence: &str) {
    if company_open && !books_problem(ui.ctx()) {
        // As the mock's `sales-invoice.loading`: the page head stays, then a card of four
        // fields and four item lines.
        crate::ui::page_head::page_head(ui, title, None, |_| {});
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            group(ui, &loading(title), |ui| {
                form_body(ui, 4, 2);
                ui.add_space(16.0);
                table_body(ui, &LINE_COLS, 4);
            });
        });
    } else {
        ui.label(sentence);
    }
}

/// As [`waiting_for_books`], for a screen that is a list: a table skeleton of `cols`.
pub fn waiting_for_books_list(
    ui: &mut Ui,
    company_open: bool,
    title: &str,
    sentence: &str,
    cols: &[Col],
) {
    if company_open && !books_problem(ui.ctx()) {
        ui.add_space(SPACE_4);
        table(ui, &loading(title), cols, 10);
    } else {
        ui.label(sentence);
    }
}

/// Sets how skeletons move from now on in `ctx`.
pub fn set_motion(ctx: &Context, motion: Motion) {
    ctx.data_mut(|d| d.insert_temp(motion_id(), motion));
}

/// How skeletons move in `ctx` ([`Motion::Animated`] until [`set_motion`] says otherwise).
#[must_use]
pub fn motion(ctx: &Context) -> Motion {
    ctx.data(|d| d.get_temp(motion_id())).unwrap_or_default()
}

/// The accessible name of a skeleton for `what` ("Loading Balance sheet"), in the current
/// language.
#[must_use]
pub fn loading(what: &str) -> String {
    crate::i18n::tf("skeleton.loading", &[("what", what)])
}

/// Whether Reduce motion is on: skeletons are drawn still.
#[must_use]
pub fn reduced(ctx: &Context) -> bool {
    motion(ctx) == Motion::Still
}

/// How long a wait leaves between two polls of its answer while Reduce motion is on.
pub const STILL_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// Asks for a frame to poll a wait (a worker ticket or a file job): the next frame, or one after
/// [`STILL_POLL`] with Reduce motion on, so a still screen is not redrawn every frame while it
/// waits. Use it only for polling; a frame asked for because something just changed on screen
/// stays [`Context::request_repaint`].
pub fn poll_repaint(ctx: &Context) {
    if reduced(ctx) {
        ctx.request_repaint_after(STILL_POLL);
    } else {
        ctx.request_repaint();
    }
}

/// The names of the skeleton groups drawn in the current pass, or in the pass that just ended
/// when none was drawn yet in this one. Empty when the last pass drew none.
#[must_use]
pub fn shown(ctx: &Context) -> Vec<String> {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<String>)>(shown_id()))
        .filter(|(pass, _)| pass.saturating_add(1) >= now)
        .map_or_else(Vec::new, |(_, names)| names)
}

fn note_shown(ctx: &Context, name: &str) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<(u64, Vec<String>)>(shown_id());
        if entry.0 != now {
            *entry = (now, Vec::new());
        }
        entry.1.push(name.to_owned());
    });
}

/// The band for one frame: its centre and half width in screen points, and the two colours.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Band {
    centre: f32,
    half: f32,
    base: Color32,
    high: Color32,
}

impl Band {
    /// The band for a window from `left` to `left + width` at `phase` (`0..1`).
    fn new(left: f32, width: f32, phase: f32, base: Color32, high: Color32) -> Self {
        Self {
            centre: left + width * (2.0 * phase - 0.5),
            half: 0.3 * width,
            base,
            high,
        }
    }

    /// The colour at `x`: the highlight at the centre, fading linearly to the base at either edge
    /// (the gradient's 40-50-60% stops), mixed in gamma space as CSS gradients are.
    fn at(&self, x: f32) -> Color32 {
        if self.half <= 0.0 {
            return self.base;
        }
        let d = ((x - self.centre).abs() / self.half).min(1.0);
        self.high.lerp_to_gamma(self.base, d)
    }

    fn start(&self) -> f32 {
        self.centre - self.half
    }

    fn end(&self) -> f32 {
        self.centre + self.half
    }
}

/// How far in from the top (and bottom) a block with rounded ends of `radius` is at `x`.
fn inset_at(rect: Rect, radius: f32, x: f32) -> f32 {
    let r = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    if r <= 0.0 {
        return 0.0;
    }
    let dx = if x < rect.min.x + r {
        rect.min.x + r - x
    } else if x > rect.max.x - r {
        x - (rect.max.x - r)
    } else {
        return 0.0;
    };
    let dx = dx.min(r);
    r - (r * r - dx * dx).max(0.0).sqrt()
}

/// The band over one block as a mesh of vertical strips, or `None` when the band misses it.
fn band_mesh(rect: Rect, radius: f32, band: Band) -> Option<Mesh> {
    let inner = rect.shrink(0.5);
    let left = inner.min.x.max(band.start());
    let right = inner.max.x.min(band.end());
    if right <= left || inner.height() <= 0.0 {
        return None;
    }
    let corner = radius.min(inner.height() / 2.0).min(inner.width() / 2.0);
    let mut xs = vec![left, right];
    if band.centre > left && band.centre < right {
        xs.push(band.centre);
    }
    for i in 0..=CORNER_SAMPLES {
        let step = corner * f32::from(i) / f32::from(CORNER_SAMPLES);
        for x in [inner.min.x + step, inner.max.x - step] {
            if x > left && x < right {
                xs.push(x);
            }
        }
    }
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let mut mesh = Mesh::default();
    for x in &xs {
        let inset = inset_at(inner, corner, *x);
        let colour = band.at(*x);
        mesh.vertices.push(Vertex {
            pos: Pos2::new(*x, inner.min.y + inset),
            uv: WHITE_UV,
            color: colour,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(*x, inner.max.y - inset),
            uv: WHITE_UV,
            color: colour,
        });
    }
    let count = u32::try_from(xs.len()).ok()?;
    for i in 0..count.saturating_sub(1) {
        let (top, bottom, next_top, next_bottom) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        mesh.add_triangle(top, bottom, next_top);
        mesh.add_triangle(next_top, bottom, next_bottom);
    }
    Some(mesh)
}

/// The band to paint this frame, or `None` with Reduce motion on.
fn frame_band(ui: &Ui) -> Option<Band> {
    let phase = match motion(ui.ctx()) {
        Motion::Still => return None,
        Motion::Fixed(phase) => phase,
        Motion::Animated => {
            let time = ui.input(|i| i.time);
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a phase in 0..1 fits an f32 without loss that matters"
            )]
            let phase = ((time / CYCLE_SECS).fract()) as f32;
            phase
        }
    };
    let t = tokens(ui);
    let window = ui.ctx().content_rect();
    Some(Band::new(
        window.min.x,
        window.width(),
        phase,
        t.skel,
        t.skel_hi,
    ))
}

/// Paints one skeleton block over `rect` with corners of `radius`, without allocating space.
pub fn paint_block(ui: &Ui, rect: Rect, radius: u8) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let t = tokens(ui);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(radius), t.skel);
    if let Some(mesh) = frame_band(ui).and_then(|band| band_mesh(rect, f32::from(radius), band)) {
        painter.add(mesh);
    }
}

/// Allocates `size` and paints one skeleton block in it. Returns the block's rectangle.
pub fn block(ui: &mut Ui, size: Vec2, radius: u8) -> Rect {
    let (_, rect) = ui.allocate_space(size);
    paint_block(ui, rect, radius);
    rect
}

/// Draws one placeholder bar `width` points wide.
pub fn skeleton_bar(ui: &mut Ui, width: f32) {
    let _ = block(ui, Vec2::new(width.max(0.0), BAR_HEIGHT), RADIUS_XS);
}

/// Draws `rows` placeholder bars stacked with the usual gap, each `width` points wide.
pub fn skeleton_rows(ui: &mut Ui, rows: usize, width: f32) {
    ui.vertical(|ui| {
        for _ in 0..rows {
            skeleton_bar(ui, width);
            ui.add_space(SPACE_2);
        }
    });
}

/// Paints a bar `width` points wide, centred vertically at the left of `rect` (a table cell).
pub fn cell_bar(ui: &Ui, rect: Rect, width: f32) {
    let bar = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.center().y - BAR_HEIGHT / 2.0),
        Vec2::new(width.min(rect.width()).max(0.0), BAR_HEIGHT),
    );
    paint_block(ui, bar, RADIUS_XS);
}

/// One group of skeleton blocks, named for what loads: one progress node, and the next frame
/// asked for while the band moves and the group is on screen.
pub fn group<R>(ui: &mut Ui, name: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let inner = ui.scope(body);
    let response = inner.response;
    response.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, name));
    note_shown(ui.ctx(), name);
    if motion(ui.ctx()) == Motion::Animated && ui.is_rect_visible(response.rect) {
        ui.ctx().request_repaint();
    }
    inner.inner
}

/// One column of a table skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Col {
    /// The column's share of the table width.
    pub fraction: f32,
    /// The bar's longest width, as a share of the cell.
    pub bar: f32,
    /// A figure column: the bar sits at the right, as amounts do.
    pub figure: bool,
}

impl Col {
    /// A text column.
    #[must_use]
    pub const fn text(fraction: f32, bar: f32) -> Self {
        Self {
            fraction,
            bar,
            figure: false,
        }
    }

    /// A figure column (bar at the right).
    #[must_use]
    pub const fn figure(fraction: f32, bar: f32) -> Self {
        Self {
            fraction,
            bar,
            figure: true,
        }
    }
}

/// The columns of a report while it computes: the name, then two figures (`RL_COLS`).
pub const REPORT_COLS: [Col; 3] = [
    Col::text(3.0, 0.55),
    Col::figure(1.0, 0.7),
    Col::figure(1.0, 0.7),
];

/// The bar's share of the cell in body row `row`, column `col`: the column's bar, shortened by
/// up to three tenths in a fixed pattern so rows do not look ruled (the mock's
/// `max(20, bar - ((r*3+i*2)%4)*10)`).
fn row_bar(bar: f32, row: usize, col: usize) -> f32 {
    let step = (row.wrapping_mul(3).wrapping_add(col.wrapping_mul(2))) % 4;
    let step = count(step);
    (bar - step * 0.1).max(0.2)
}

/// The item lines of a voucher form: the item, then quantity, rate and amount (the mock's
/// `sales-invoice.loading` lines).
const LINE_COLS: [Col; 4] = [
    Col::text(3.0, 0.55),
    Col::figure(1.0, 0.5),
    Col::figure(1.0, 0.5),
    Col::figure(1.0, 0.6),
];

/// A table skeleton: a header row and `rows` body rows with `cols`, full width.
pub fn table(ui: &mut Ui, name: &str, cols: &[Col], rows: usize) {
    group(ui, name, |ui| table_body(ui, cols, rows));
}

/// The rows of a table skeleton, drawn inside a [`group`].
fn table_body(ui: &mut Ui, cols: &[Col], rows: usize) {
    let t = tokens(ui);
    let width = ui.available_width();
    let total: f32 = cols
        .iter()
        .map(|c| c.fraction)
        .sum::<f32>()
        .max(f32::EPSILON);
    // As the mock's `.skel-th` and `.skel-tr`: the padded row, then its bottom border (none
    // under the last row).
    let border = crate::theme::border_width(crate::ui::kind(ui));
    let draw_row = |ui: &mut Ui, height: f32, header: bool, row: usize| {
        let last = !header && row + 1 == rows;
        let line = if last { 0.0 } else { border };
        let (_, outer) = ui.allocate_space(Vec2::new(width, height + line));
        let rect = Rect::from_min_size(outer.min, Vec2::new(width, height));
        if header {
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, t.surface_2);
        }
        if !last {
            ui.painter().hline(
                outer.x_range(),
                outer.max.y - border / 2.0,
                Stroke::new(border, t.border),
            );
        }
        let inner = width - CELL_PAD;
        let mut x = rect.min.x + CELL_PAD;
        for (i, col) in cols.iter().enumerate() {
            let cell_w = inner * col.fraction / total - CELL_PAD;
            let share = if header {
                col.bar.min(0.6)
            } else {
                row_bar(col.bar, row, i)
            };
            let bar_w = (cell_w * share).max(0.0);
            let bar_h = if header { HEAD_BAR_HEIGHT } else { BAR_HEIGHT };
            let left = if col.figure { x + cell_w - bar_w } else { x };
            let bar = Rect::from_min_size(
                Pos2::new(left, rect.center().y - bar_h / 2.0),
                Vec2::new(bar_w, bar_h),
            );
            paint_block(ui, bar, RADIUS_XS);
            x += cell_w + CELL_PAD;
        }
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    draw_row(ui, HEADER_ROW, true, 0);
    for row in 0..rows {
        draw_row(ui, BODY_ROW, false, row);
    }
}

/// A form skeleton: `fields` label-and-box pairs, `per_row` to a row, full width.
pub fn form(ui: &mut Ui, name: &str, fields: usize, per_row: usize) {
    group(ui, name, |ui| form_body(ui, fields, per_row));
}

/// The fields of a form skeleton, drawn inside a [`group`].
pub fn form_body(ui: &mut Ui, fields: usize, per_row: usize) {
    let per_row = per_row.max(1);
    let width = ui.available_width();
    let gaps = count(per_row - 1) * FIELD_GAP_X;
    let field_w = (width - gaps) / count(per_row);
    let field_h = FIELD_LABEL + SPACE_2 + FIELD_BOX;
    let rows = fields.div_ceil(per_row);
    ui.spacing_mut().item_spacing.y = 0.0;
    for row in 0..rows {
        let (_, rect) = ui.allocate_space(Vec2::new(width, field_h));
        for col in 0..per_row {
            if row * per_row + col >= fields {
                break;
            }
            let x = rect.min.x + count(col) * (field_w + FIELD_GAP_X);
            let label = Rect::from_min_size(
                Pos2::new(x, rect.min.y),
                Vec2::new(field_w * 0.38, FIELD_LABEL),
            );
            paint_block(ui, label, RADIUS_XS);
            let field = Rect::from_min_size(
                Pos2::new(x, rect.min.y + FIELD_LABEL + SPACE_2),
                Vec2::new(field_w, FIELD_BOX),
            );
            paint_block(ui, field, RADIUS_S);
        }
        if row + 1 < rows {
            ui.add_space(FIELD_GAP_Y);
        }
    }
}

/// Lines of text to come: one bar for each of `widths` (shares of the width), stacked.
pub fn lines(ui: &mut Ui, name: &str, widths: &[f32]) {
    group(ui, name, |ui| {
        let width = ui.available_width();
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, share) in widths.iter().enumerate() {
            if i > 0 {
                ui.add_space(LINE_GAP);
            }
            let _ = block(ui, Vec2::new(width * share, BAR_HEIGHT), RADIUS_XS);
        }
    });
}

/// A page head to come: a title bar and a shorter line under it (`.skel-head`). Draw it inside a
/// [`group`].
pub fn head(ui: &mut Ui) {
    let width = ui.available_width();
    ui.spacing_mut().item_spacing.y = 0.0;
    let _ = block(ui, Vec2::new(width * 0.34, 22.0), RADIUS_S);
    ui.add_space(SPACE_2);
    let _ = block(ui, Vec2::new(width * 0.52, BAR_HEIGHT), RADIUS_XS);
    ui.add_space(SPACE_4);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp, reason = "test code")]

    use super::*;

    const BASE: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
    const HIGH: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);

    #[test]
    fn the_band_rests_at_40_percent_and_spans_60_percent_of_the_window() {
        // derived: centre V(2*0.45 - 0.5) = 0.4V, half width 0.3V (stops 40-60% of 300%).
        let band = Band::new(0.0, 1000.0, SETTLED_PHASE, BASE, HIGH);
        assert!((band.centre - 400.0).abs() < 1e-3);
        assert!((band.half - 300.0).abs() < 1e-3);
        assert_eq!(band.at(400.0), HIGH);
        assert_eq!(band.at(100.0), BASE);
        assert_eq!(band.at(700.0), BASE);
        assert_eq!(band.at(0.0), BASE);
    }

    #[test]
    fn the_band_enters_from_the_left_and_leaves_at_the_right() {
        // derived: phase 0 -> centre -0.5V (off the left), phase 1 -> 1.5V (off the right).
        assert!(Band::new(0.0, 100.0, 0.0, BASE, HIGH).end() <= 0.0);
        assert!(Band::new(0.0, 100.0, 1.0, BASE, HIGH).start() >= 100.0);
    }

    #[test]
    fn rounded_ends_are_inset_at_the_edge_and_flat_in_the_middle() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 12.0));
        assert!((inset_at(rect, 4.0, 0.0) - 4.0).abs() < 1e-3);
        assert_eq!(inset_at(rect, 4.0, 4.0), 0.0);
        assert_eq!(inset_at(rect, 4.0, 50.0), 0.0);
        assert!((inset_at(rect, 4.0, 100.0) - 4.0).abs() < 1e-3);
    }

    #[test]
    fn the_row_pattern_shortens_bars_by_tenths_and_never_below_a_fifth() {
        // derived from the mock: max(20, 55 - ((r*3+i*2)%4)*10) for r = 0..3, i = 0.
        let got: Vec<f32> = (0..4).map(|r| row_bar(0.55, r, 0)).collect();
        let want = [0.55, 0.25, 0.35, 0.45];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-5, "{got:?}");
        }
        assert!((row_bar(0.25, 1, 0) - 0.2).abs() < 1e-5);
    }

    #[test]
    fn a_band_that_misses_the_block_paints_no_mesh() {
        let rect = Rect::from_min_size(Pos2::new(900.0, 0.0), Vec2::new(50.0, 12.0));
        let band = Band::new(0.0, 1000.0, SETTLED_PHASE, BASE, HIGH);
        assert!(band_mesh(rect, 4.0, band).is_none());
        let hit = Rect::from_min_size(Pos2::new(300.0, 0.0), Vec2::new(200.0, 12.0));
        let mesh = band_mesh(hit, 4.0, band).unwrap();
        assert!(mesh.vertices.iter().any(|v| v.color == HIGH));
    }
}
