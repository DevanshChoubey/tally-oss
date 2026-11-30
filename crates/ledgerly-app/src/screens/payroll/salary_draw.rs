//! Drawing the salary details form, as the mock's `payroll.salary-edit`, `payroll.salary-copy`
//! and `payroll.salary-refused` lay it out (`design/mock-v2/index.html`, `paySalary` and
//! `paySalLines`): the owner, Effective From and, on a new revision, Copy from; then the lines
//! (`table.lines`, fixed columns of 230, 130, 80, 260 and 170 points and the rest), each with
//! its pay head, its Rate where the pay head takes one, and the pay head's Per, Pay Head Type,
//! Calculation Type and Computed On, read-only; a blank line after the last adds one. No
//! amount is drawn.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{
    Align, Align2, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use ledgerly_api::payroll::masters::PayrollMasters;

use super::masters_draw::{frame, text};
use super::masters_tab::MCmd;
use super::pay_head_form::PayHeadBooks;
use super::salary_form::{SalPick, SalaryForm, labels, options, shown, takes_rate};
use super::settings_draw::across;
use crate::i18n::Tr;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld};
use crate::screens::voucher_sheet::{InputSpec, Look};
use crate::theme::{RADIUS_S, TEXT_BODY, TEXT_INPUT, TEXT_META, border_width};
use crate::ui::{kind, tokens};

/// The heading line's height (`table.lines th`, as the voucher sheet's).
const HEAD_HEIGHT: f32 = 34.0;
/// A body line's height: a 30 point cell input and 4 points above and below, and the rule.
const LINE_HEIGHT: f32 = 39.0;
/// A cell input's height (`table.lines td input`).
const CELL_HEIGHT: f32 = 30.0;
/// The cells' padding across and down (`padding:4px 8px`).
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 4.0;
/// The fixed columns (the mock's `colgroup`); the last column takes the rest.
const FIXED: [f32; 5] = [230.0, 130.0, 80.0, 260.0, 170.0];
/// The narrowest the last column gets before every column is narrowed with it.
const REST_MIN: f32 = 60.0;

/// What the sheet reads besides the form.
pub(super) struct Books<'a> {
    /// The payroll masters.
    pub(super) m: &'a PayrollMasters,
    /// The ledgers the pay heads are named by.
    pub(super) books: &'a PayHeadBooks,
}

/// A label for line `n` (from 0) of a repeated field: the field's own for the first, numbered
/// after it (the mock's `payNum`).
fn numbered(base: &str, n: usize) -> String {
    if n == 0 {
        base.to_owned()
    } else {
        format!("{base} ({})", n + 1)
    }
}

/// Draws the salary details sheet.
pub(super) fn sheet(
    ui: &mut Ui,
    form: &mut SalaryForm,
    books: &Books<'_>,
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
) {
    frame(ui, "payroll.salary.foot", tr, clicked, |ui, clicked| {
        let snapshot = form.clone();
        pick_box(
            ui,
            2,
            (&snapshot, books, tr),
            (SalPick::Owner, &tr.t("payroll.salary.field.owner")),
            clicked,
        );
        let mut focus = form.focus_first;
        let label = tr.t("payroll.salary.field.from");
        text(ui, 1, &label, &mut form.draft.from, &mut focus);
        form.focus_first = focus;
        if form.draft.alters.is_none() {
            pick_box(
                ui,
                1,
                (&snapshot, books, tr),
                (SalPick::CopyFrom, &tr.t("payroll.salary.field.copy")),
                clicked,
            );
        }
        across(ui, |ui| table(ui, form, books, tr, clicked));
    });
}

/// A box drawn like an input showing the field's value; a click opens its pick list (the mock's
/// `.ta`), drawn under it while open.
fn pick_box(
    ui: &mut Ui,
    span: u8,
    (form, books, tr): (&SalaryForm, &Books<'_>, &Tr),
    (field, label): (SalPick, &str),
    clicked: &mut Vec<MCmd>,
) {
    let value = shown(books.m, books.books, &form.draft, field, tr);
    fld(ui, span, label, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        boxed(
            ui,
            rect,
            &response,
            form,
            (field, label, &value),
            Look::Boxed,
        );
        if response.clicked() {
            clicked.push(MCmd::SalPick(field));
        }
        list(ui, rect, form, books, tr, (field, label), clicked);
    });
}

/// Paints a pick box at `rect`: bordered (`Look::Boxed`), or bare until the pointer or its list
/// is on it (`Look::Cell`), and names it for assistive technology.
fn boxed(
    ui: &Ui,
    rect: Rect,
    response: &egui::Response,
    form: &SalaryForm,
    (field, label, value): (SalPick, &str, &str),
    look: Look,
) {
    crate::ui::a11y::name(ui, response, egui::accesskit::Role::ComboBox, label);
    let t = tokens(ui);
    let open = form.pick().is_some_and(|(f, _)| f == field);
    let lit = open || response.has_focus();
    let (fill, edge) = match (look, lit, response.hovered()) {
        (_, true, _) => (t.surface, t.accent),
        (Look::Boxed, false, _) => (t.surface, t.border_strong),
        (Look::Cell, false, true) => (egui::Color32::TRANSPARENT, t.border),
        (Look::Cell, false, false) => (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS_S, fill);
    painter.rect_stroke(
        rect,
        RADIUS_S,
        Stroke::new(border_width(kind(ui)), edge),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        value,
        egui::FontId::proportional(TEXT_INPUT),
        t.text,
    );
}

/// The open pick list of `field`, under `rect`.
fn list(
    ui: &Ui,
    rect: Rect,
    form: &SalaryForm,
    books: &Books<'_>,
    tr: &Tr,
    (field, label): (SalPick, &str),
    clicked: &mut Vec<MCmd>,
) {
    let Some((_, at)) = form.pick().filter(|(f, _)| *f == field) else {
        return;
    };
    let lines: Vec<String> = options(books.m, books.books, &form.draft, field, tr)
        .into_iter()
        .map(|(l, _)| l)
        .collect();
    let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
        ui,
        ui.scope_id().with(("payroll-salary-pick", label)),
        rect,
        label,
        &lines,
        at,
    );
    if let Some(i) = chosen {
        clicked.push(MCmd::PickLine(i));
    }
}

/// The columns' widths for a table `total` points wide.
fn widths(total: f32) -> [f32; 6] {
    let fixed: f32 = FIXED.iter().sum();
    let scale = if total >= fixed + REST_MIN {
        1.0
    } else {
        (total / (fixed + REST_MIN)).max(0.0)
    };
    let mut out = [0.0; 6];
    let mut used = 0.0;
    for (slot, w) in out.iter_mut().zip(FIXED) {
        *slot = w * scale;
        used += *slot;
    }
    if let Some(rest) = out.last_mut() {
        *rest = (total - used).max(0.0);
    }
    out
}

/// The lines table.
fn table(ui: &mut Ui, form: &mut SalaryForm, books: &Books<'_>, tr: &Tr, clicked: &mut Vec<MCmd>) {
    let t = tokens(ui);
    // The lines sit edge to edge, as the table's rows do.
    ui.spacing_mut().item_spacing.y = 0.0;
    let total = ui.available_width();
    let widths = widths(total);
    let (head, _) = ui.allocate_exact_size(vec2(total, HEAD_HEIGHT), Sense::hover());
    ui.painter().rect_filled(head, 0.0, t.surface_2);
    rule_under(ui, head);
    let heads = [
        "payroll.salary.col.head",
        "payroll.salary.col.rate",
        "payroll.salary.col.per",
        "payroll.salary.col.type",
        "payroll.salary.col.calculation",
        "payroll.salary.col.computed_on",
    ];
    let mut x = head.left();
    for (i, (key, w)) in heads.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(x, head.top()), vec2(w, HEAD_HEIGHT));
        let (pos, anchor) = if i == 1 {
            (
                pos2(rect.right() - PAD_X, rect.center().y),
                Align2::RIGHT_CENTER,
            )
        } else {
            (
                pos2(rect.left() + PAD_X, rect.center().y),
                Align2::LEFT_CENTER,
            )
        };
        ui.painter().text(
            pos,
            anchor,
            tr.t(key),
            crate::ui::bold_font(ui, TEXT_META),
            t.text_3,
        );
        x += w;
    }
    let count = form.draft.lines.len();
    for n in 0..=count {
        line(ui, form, books, tr, (n, &widths), clicked);
    }
}

/// Line `n` of the table (the blank line after the last when `n` is the number of lines).
fn line(
    ui: &mut Ui,
    form: &mut SalaryForm,
    books: &Books<'_>,
    tr: &Tr,
    (n, widths): (usize, &[f32; 6]),
    clicked: &mut Vec<MCmd>,
) {
    let t = tokens(ui);
    let total: f32 = widths.iter().sum();
    let (row, _) = ui.allocate_exact_size(vec2(total, LINE_HEIGHT), Sense::hover());
    let blank = n >= form.draft.lines.len();
    if n == form.line && !blank {
        ui.painter().rect_filled(row, 0.0, t.accent_soft);
    }
    rule_under(ui, row);
    let mut cells = [Rect::NOTHING; 6];
    let mut x = row.left();
    for (cell, w) in cells.iter_mut().zip(widths) {
        let at = Rect::from_min_size(pos2(x, row.top()), vec2(*w, LINE_HEIGHT - 1.0));
        *cell = at.shrink2(vec2(PAD_X, PAD_Y));
        x += w;
    }
    let [head_at, rate_at, per_at, type_at, calc_at, on_at] = cells;
    // The pay head: a pick box, bare as the mock's cell inputs.
    let field = SalPick::PayHead(n);
    let label = numbered(&tr.t("payroll.salary.col.head"), n);
    let value = shown(books.m, books.books, &form.draft, field, tr);
    let rect = Rect::from_min_size(head_at.min, vec2(head_at.width(), CELL_HEIGHT));
    let response = ui.interact(rect, ui.scope_id().with(("salary-head", n)), Sense::click());
    boxed(
        ui,
        rect,
        &response,
        form,
        (field, &label, &value),
        Look::Cell,
    );
    if response.clicked() {
        clicked.push(MCmd::SalPick(field));
    }
    list(ui, rect, form, books, tr, (field, &label), clicked);
    let Some(head) = form.draft.lines.get(n).map(|l| l.pay_head) else {
        return;
    };
    if takes_rate(books.m, head) {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rate_at)
                .layout(Layout::right_to_left(Align::Center)),
        );
        let label = numbered(&tr.t("payroll.salary.col.rate"), n);
        let id = ui.scope_id().with(("salary-rate", n));
        if let Some(l) = form.draft.lines.get_mut(n) {
            let spec = InputSpec {
                id,
                hint: "",
                look: Look::Cell,
                numeric: true,
                invalid: false,
                bad_ink: false,
                width: None,
            };
            let response = crate::screens::voucher_sheet::input(&mut child, &mut l.rate, &spec);
            crate::ui::a11y::name(&child, &response, egui::accesskit::Role::TextInput, &label);
            if response.gained_focus() {
                clicked.push(MCmd::SalLine(n));
            }
        }
    }
    let [per, of, calc, on] = labels(books.m, books.books, head, tr);
    for (at, words) in [(per_at, per), (type_at, of), (calc_at, calc), (on_at, on)] {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(at)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.add(egui::Label::new(RichText::new(words).size(TEXT_BODY).color(t.text)).truncate());
    }
}

/// The rule under a line (`border-bottom:var(--bw) solid var(--border)`).
fn rule_under(ui: &Ui, rect: Rect) {
    let t = tokens(ui);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(border_width(kind(ui)), t.border),
    );
}
