//! Drawing the attendance tab's vouchers, as the mock's `payroll.attendance-list`,
//! `payroll.attendance-voucher`, `payroll.attendance-autofill` and `payroll.attendance-refused`
//! lay them out (`design/mock-v2/index.html`, `payAttList`, `payAttVoucher` and `payAttFill`):
//! the card of the period's vouchers beside the attendance sheet, the voucher's sheet (number,
//! date, the lines with their employee, type, value and unit, and the narration) and the
//! Autofill's sheet. No figure is added up: the values are as typed.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{
    Align, Align2, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::vouchers::AttendanceVoucher;

use super::attendance_form::{AttPick, AttendanceForm, shown, unit};
use super::attendance_tab::{ACmd, cells};
use super::masters_draw::{frame, text};
use super::masters_tab::MCmd;
use super::settings_draw::across;
use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld};
use crate::screens::voucher_sheet::{InputSpec, Look};
use crate::theme::{RADIUS_S, SPACE_2, TEXT_BODY, TEXT_INPUT, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::{kind, para, para_text, tokens};

/// The heading line's height (`table.lines th`).
const HEAD_HEIGHT: f32 = 34.0;
/// A body line's height: a 30 point cell input, 4 points above and below, and the rule.
const LINE_HEIGHT: f32 = 39.0;
/// A cell input's height.
const CELL_HEIGHT: f32 = 30.0;
/// The cells' padding across and down.
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 4.0;
/// The fixed columns (the mock's `colgroup`): employee, type, value; the unit takes the rest.
const FIXED: [f32; 3] = [260.0, 260.0, 130.0];
/// The widest the sheet grows (`paySheet`'s 880 points).
pub(super) const FORM_MAX_WIDTH: f32 = 880.0;

/// A label for line `n` (from 0) of a repeated field (the mock's `payNum`).
fn numbered(base: &str, n: usize) -> String {
    if n == 0 {
        base.to_owned()
    } else {
        format!("{base} ({})", n + 1)
    }
}

/// The sheet's Save and Cancel, and nothing else, as the attendance tab's commands.
fn tab_cmds(cmds: Vec<MCmd>) -> impl Iterator<Item = ACmd> {
    cmds.into_iter().filter_map(|c| match c {
        MCmd::Save => Some(ACmd::Save),
        MCmd::Close => Some(ACmd::Close),
        MCmd::PrevKind
        | MCmd::NextKind
        | MCmd::Kind(_)
        | MCmd::Create
        | MCmd::Alter
        | MCmd::Delete
        | MCmd::Yes
        | MCmd::No
        | MCmd::Pick(_)
        | MCmd::PickUp
        | MCmd::PickDown
        | MCmd::PickChoose
        | MCmd::PickLine(_)
        | MCmd::PickClose
        | MCmd::EmpPick(_)
        | MCmd::HeadPick(_)
        | MCmd::SalPick(_)
        | MCmd::SalLine(_)
        | MCmd::LineUp
        | MCmd::LineDown
        | MCmd::PickCreate => None,
    })
}

/// Draws the open form under its title (`heading`): the Autofill while it is open, else the
/// voucher.
pub(super) fn form(
    ui: &mut Ui,
    heading: &str,
    form: &mut AttendanceForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<ACmd>,
) {
    title(ui, heading);
    ui.add_space(10.0);
    let width = ui.available_width().min(FORM_MAX_WIDTH);
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        let mut picks = Vec::new();
        let foot = if form.fill.is_some() {
            "payroll.voucher.fill.foot"
        } else if form.draft.alters.is_some() {
            "payroll.voucher.alter_foot"
        } else {
            "payroll.voucher.foot"
        };
        let mut sheet_cmds = Vec::new();
        frame(ui, foot, tr, &mut sheet_cmds, |ui, _| {
            if form.fill.is_some() {
                fill_fields(ui, form, m, tr, &mut picks);
            } else {
                voucher_fields(ui, form, m, tr, &mut picks);
            }
        });
        clicked.extend(tab_cmds(sheet_cmds));
        clicked.extend(picks);
    });
}

/// The voucher: number, date, the lines, the narration.
fn voucher_fields(
    ui: &mut Ui,
    form: &mut AttendanceForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<ACmd>,
) {
    fixed(
        ui,
        &tr.t("payroll.voucher.field.number"),
        &form.draft.number.to_string(),
    );
    let mut focus = form.focus_first;
    text(
        ui,
        1,
        &tr.t("payroll.voucher.field.date"),
        &mut form.draft.date,
        &mut focus,
    );
    form.focus_first = focus;
    across(ui, |ui| table(ui, form, m, tr, clicked));
    let mut none = false;
    text(
        ui,
        4,
        &tr.t("payroll.voucher.field.narration"),
        &mut form.draft.narration,
        &mut none,
    );
}

/// The Autofill: the help's fields in its order.
fn fill_fields(
    ui: &mut Ui,
    form: &mut AttendanceForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<ACmd>,
) {
    let snapshot = form.clone();
    fixed(
        ui,
        &tr.t("payroll.voucher.fill.kind"),
        &tr.t("payroll.voucher.fill.kind_value"),
    );
    let mut focus = form.focus_first;
    if let Some(fill) = form.fill.as_mut() {
        text(
            ui,
            1,
            &tr.t("payroll.voucher.fill.date"),
            &mut fill.date,
            &mut focus,
        );
    }
    form.focus_first = focus;
    pick_box(
        ui,
        (&snapshot, m, tr),
        (AttPick::FillGroup, &tr.t("payroll.voucher.fill.group")),
        clicked,
    );
    pick_box(
        ui,
        (&snapshot, m, tr),
        (AttPick::FillType, &tr.t("payroll.voucher.fill.type")),
        clicked,
    );
    if let Some(fill) = form.fill.as_mut() {
        let mut none = false;
        text(
            ui,
            1,
            &tr.t("payroll.voucher.fill.value"),
            &mut fill.value,
            &mut none,
        );
    }
    pick_box(
        ui,
        (&snapshot, m, tr),
        (AttPick::FillOrder, &tr.t("payroll.voucher.fill.order")),
        clicked,
    );
}

/// A read-only box showing `value` (the voucher number, the type of transaction).
fn fixed(ui: &mut Ui, label: &str, value: &str) {
    fld(ui, 1, label, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::hover());
        crate::ui::a11y::name(ui, &response, egui::accesskit::Role::TextInput, label);
        let t = tokens(ui);
        let painter = ui.painter();
        painter.rect_filled(rect, RADIUS_S, t.surface);
        painter.rect_stroke(
            rect,
            RADIUS_S,
            Stroke::new(border_width(kind(ui)), t.border_strong),
            StrokeKind::Inside,
        );
        painter.text(
            pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            value,
            egui::FontId::proportional(TEXT_INPUT),
            t.text,
        );
    });
}

/// A box drawn like an input showing the field's value; a click opens its pick list, drawn
/// under it while open.
fn pick_box(
    ui: &mut Ui,
    (form, m, tr): (&AttendanceForm, &PayrollMasters, &Tr),
    (field, label): (AttPick, &str),
    clicked: &mut Vec<ACmd>,
) {
    let value = shown(m, form, field, tr);
    fld(ui, 1, label, |ui| {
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
            clicked.push(ACmd::Pick(field));
        }
        list(ui, rect, (form, m, tr), (field, label), clicked);
    });
}

/// Paints a pick box at `rect`: bordered (`Look::Boxed`), or bare until the pointer or its list
/// is on it (`Look::Cell`), and names it for assistive technology.
fn boxed(
    ui: &Ui,
    rect: Rect,
    response: &egui::Response,
    form: &AttendanceForm,
    (field, label, value): (AttPick, &str, &str),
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
    (form, m, tr): (&AttendanceForm, &PayrollMasters, &Tr),
    (field, label): (AttPick, &str),
    clicked: &mut Vec<ACmd>,
) {
    let Some((_, at)) = form.pick().filter(|(f, _)| *f == field) else {
        return;
    };
    let lines: Vec<String> = super::attendance_form::options(m, form, field, tr)
        .into_iter()
        .map(|(l, _)| l)
        .collect();
    let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
        ui,
        ui.scope_id().with(("payroll-attendance-pick", label)),
        rect,
        label,
        &lines,
        at,
    );
    if let Some(i) = chosen {
        clicked.push(ACmd::PickLine(i));
    }
}

/// The columns' widths for a table `total` points wide.
fn widths(total: f32) -> [f32; 4] {
    let fixed: f32 = FIXED.iter().sum();
    let scale = if total >= fixed + 60.0 {
        1.0
    } else {
        (total / (fixed + 60.0)).max(0.0)
    };
    let mut out = [0.0; 4];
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
fn table(
    ui: &mut Ui,
    form: &mut AttendanceForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<ACmd>,
) {
    let t = tokens(ui);
    ui.spacing_mut().item_spacing.y = 0.0;
    let total = ui.available_width();
    let widths = widths(total);
    let (head, _) = ui.allocate_exact_size(vec2(total, HEAD_HEIGHT), Sense::hover());
    ui.painter().rect_filled(head, 0.0, t.surface_2);
    rule_under(ui, head);
    let heads = [
        "payroll.voucher.col.employee",
        "payroll.voucher.col.type",
        "payroll.voucher.col.value",
        "payroll.voucher.col.unit",
    ];
    let mut x = head.left();
    for (i, (key, w)) in heads.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(x, head.top()), vec2(w, HEAD_HEIGHT));
        let (pos, anchor) = if i == 2 {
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
    for n in 0..=form.draft.lines.len() {
        line(ui, form, (m, tr), (n, &widths), clicked);
    }
}

/// Line `n` of the table (the blank line after the last when `n` is the number of lines).
fn line(
    ui: &mut Ui,
    form: &mut AttendanceForm,
    (m, tr): (&PayrollMasters, &Tr),
    (n, widths): (usize, &[f32; 4]),
    clicked: &mut Vec<ACmd>,
) {
    let t = tokens(ui);
    let total: f32 = widths.iter().sum();
    let (row, _) = ui.allocate_exact_size(vec2(total, LINE_HEIGHT), Sense::hover());
    let blank = n >= form.draft.lines.len();
    if n == form.line && !blank {
        ui.painter().rect_filled(row, 0.0, t.accent_soft);
    }
    rule_under(ui, row);
    let mut cells = [Rect::NOTHING; 4];
    let mut x = row.left();
    for (cell, w) in cells.iter_mut().zip(widths) {
        let at = Rect::from_min_size(pos2(x, row.top()), vec2(*w, LINE_HEIGHT - 1.0));
        *cell = at.shrink2(vec2(PAD_X, PAD_Y));
        x += w;
    }
    let [employee_at, type_at, value_at, unit_at] = cells;
    let snapshot = form.clone();
    let mut picks: Vec<(AttPick, String, Rect)> = vec![(
        AttPick::Employee(n),
        numbered(&tr.t("payroll.voucher.col.employee"), n),
        employee_at,
    )];
    if !blank {
        picks.push((
            AttPick::Type(n),
            numbered(&tr.t("payroll.voucher.col.type"), n),
            type_at,
        ));
    }
    for (field, label, at) in picks {
        let value = shown(m, &snapshot, field, tr);
        let rect = Rect::from_min_size(at.min, vec2(at.width(), CELL_HEIGHT));
        let response = ui.interact(
            rect,
            ui.scope_id().with(("attendance-pick", &label)),
            Sense::click(),
        );
        boxed(
            ui,
            rect,
            &response,
            &snapshot,
            (field, &label, &value),
            Look::Cell,
        );
        if response.clicked() {
            clicked.push(ACmd::Pick(field));
        }
        list(ui, rect, (&snapshot, m, tr), (field, &label), clicked);
    }
    if !blank {
        value_cells(ui, form, (m, tr), n, (value_at, unit_at));
    }
}

/// Line `n`'s value, as typed, and the unit of its type.
fn value_cells(
    ui: &mut Ui,
    form: &mut AttendanceForm,
    (m, tr): (&PayrollMasters, &Tr),
    n: usize,
    (value_at, unit_at): (Rect, Rect),
) {
    let t = tokens(ui);
    let label = numbered(&tr.t("payroll.voucher.col.value"), n);
    let id = ui.scope_id().with(("attendance-value", n));
    if let Some(l) = form.draft.lines.get_mut(n) {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(value_at)
                .layout(Layout::right_to_left(Align::Center)),
        );
        let spec = InputSpec {
            id,
            hint: "",
            look: Look::Cell,
            numeric: true,
            invalid: false,
            bad_ink: false,
            width: None,
        };
        let response = crate::screens::voucher_sheet::input(&mut child, &mut l.value, &spec);
        crate::ui::a11y::name(&child, &response, egui::accesskit::Role::TextInput, &label);
        let words = unit(m, l.attendance_type, tr);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(unit_at)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child
            .add(egui::Label::new(RichText::new(words).size(TEXT_BODY).color(t.text_2)).truncate());
    }
}

/// The rule under a line.
fn rule_under(ui: &Ui, rect: Rect) {
    let t = tokens(ui);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(border_width(kind(ui)), t.border),
    );
}

/// The Y/N question before a delete.
pub(super) fn question(ui: &mut Ui, name: &str, tr: &Tr, clicked: &mut Vec<ACmd>) {
    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        note(
            ui,
            NoteKind::Warn,
            &tr.tf("payroll.masters.delete_question", &[("name", name)]),
        );
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            if button(
                ui,
                &tr.t("payroll.masters.key.delete"),
                Some("Y"),
                ButtonKind::Danger,
            )
            .clicked()
            {
                clicked.push(ACmd::Yes);
            }
            if button(
                ui,
                &tr.t("payroll.masters.key.keep"),
                Some("N"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicked.push(ACmd::No);
            }
        });
    });
}

/// The card of the period's vouchers: its title, the keys, the vouchers (number, date, number
/// of lines, narration) with the cursor row, and the help line.
pub(super) fn list_card(ui: &mut Ui, listed: &[&AttendanceVoucher], row: usize, tr: &Tr) {
    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("payroll.attendance.title"));
        ui.add_space(6.0);
        let t = tokens(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (key, words) in [
                ("Alt+C", "payroll.masters.line.create"),
                ("Ctrl+Enter", "payroll.masters.line.alter"),
                ("Alt+D", "payroll.masters.line.delete"),
            ] {
                keycap(ui, key);
                ui.label(para_text(&tr.t(words), TEXT_META, t.text_2));
            }
        });
        ui.add_space(8.0);
        if listed.is_empty() {
            para(ui, &tr.t("payroll.voucher.none"), TEXT_BODY, t.text_2);
        } else {
            let head = [
                tr.t("payroll.voucher.col.number"),
                tr.t("payroll.voucher.col.date"),
                tr.t("payroll.voucher.col.lines"),
                tr.t("payroll.voucher.col.narration"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let widths = [
                Width::Fixed(80.0),
                Width::Fixed(110.0),
                Width::Fixed(70.0),
                Width::Rest,
            ];
            let rows = listed
                .iter()
                .map(|v| {
                    cells(v)
                        .into_iter()
                        .map(mock_table::text_owned)
                        .collect::<Vec<_>>()
                })
                .collect();
            let row = row.min(listed.len().saturating_sub(1));
            mock_table::table_rows(ui, &widths, Some(&head), rows, Some(row));
        }
        ui.add_space(10.0);
        para(ui, &tr.t("payroll.attendance.help"), TEXT_BODY, t.text_2);
    });
}
