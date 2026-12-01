//! Drawing Multi Create, as the mock's `payroll.group-multi-create` and
//! `payroll.employee-multi-create` lay it out: the title, "Under employee group" (and, for
//! employees, the four choices made once for every row), then a line per row with a blank line
//! last to type the next one in, and the form's foot (Ctrl+A saves, Esc closes).

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align2, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::masters::PayrollMasters;

use super::employee_form::EmpPick;
use super::masters_draw::frame;
use super::masters_tab::MCmd;
use super::multi_create::{MPick, MuCmd, MultiCreate, MultiKind, MultiRow};
use super::settings_draw::heading;
use crate::i18n::Tr;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld, input};
use crate::theme::{RADIUS_S, TEXT_INPUT, border_width};
use crate::ui::{kind, tokens};

/// The four choices of an employee batch, with their labels.
const CHOICES: [(EmpPick, &str); 4] = [
    (EmpPick::EpsMember, "payroll.employee.field.eps_member"),
    (EmpPick::EsiDisabled, "payroll.employee.field.esi_disabled"),
    (EmpPick::TaxRegime, "payroll.employee.field.regime"),
    (EmpPick::Resident, "payroll.employee.field.resident"),
];

/// A box drawn like an input showing `field`'s value; a click opens its list, drawn under it.
fn pick(
    ui: &mut Ui,
    mc: &MultiCreate,
    m: &PayrollMasters,
    tr: &Tr,
    (field, span, label): (MPick, u8, &str),
    out: &mut Vec<MuCmd>,
) {
    let value = mc.shown(m, field, tr);
    fld(ui, span, label, |ui| {
        let t = tokens(ui);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        let name = if label.is_empty() { "Under" } else { label };
        crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, name);
        let open = mc.pick.filter(|(f, _)| *f == field);
        let painter = ui.painter();
        painter.rect_filled(rect, RADIUS_S, t.surface);
        let edge = if open.is_some() || response.has_focus() {
            t.accent
        } else {
            t.border_strong
        };
        painter.rect_stroke(
            rect,
            RADIUS_S,
            Stroke::new(border_width(kind(ui)), edge),
            StrokeKind::Inside,
        );
        painter.text(
            pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            &value,
            egui::FontId::proportional(TEXT_INPUT),
            t.text,
        );
        if response.clicked() {
            out.push(MuCmd::Pick(field));
        }
        if let Some((_, at)) = open {
            let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
                ui,
                ui.scope_id().with(("payroll-multi-pick", field_key(field))),
                rect,
                name,
                &mc.open_lines(m, tr),
                at,
            );
            if let Some(i) = chosen {
                out.push(MuCmd::Line(i));
            }
        }
    });
}

/// A number naming `field`, for its list's id.
fn field_key(field: MPick) -> usize {
    match field {
        MPick::Every => 0,
        MPick::Choice(f) => 1 + CHOICES.iter().position(|(c, _)| *c == f).unwrap_or(0),
        MPick::Row(i) => 10 + i,
    }
}

/// A one-line text cell of a row, labelled on the first row only.
fn cell(ui: &mut Ui, span: u8, (label, first): (&str, bool), value: &mut String) {
    fld(ui, span, if first { label } else { "" }, |ui| {
        input(ui, label, value);
    });
}

/// Draws the open Multi Create; the keys of its foot and its clicks come back.
pub(super) fn draw(ui: &mut Ui, mc: &mut MultiCreate, m: &PayrollMasters, tr: &Tr) -> Vec<MuCmd> {
    // A blank line last, to type the next row in.
    if mc.rows.last().is_none_or(|r| *r != MultiRow::default()) {
        mc.rows.push(MultiRow::default());
    }
    let mut out = Vec::new();
    let mut foot = Vec::new();
    heading(ui, &tr.t(mc.title_key()));
    frame(ui, "payroll.multi.foot", tr, &mut foot, |ui, _| {
        let snapshot = MultiCreate::view_of(mc);
        let every = tr.t("payroll.multi.every");
        pick(ui, &snapshot, m, tr, (MPick::Every, 2, &every), &mut out);
        if mc.kind == MultiKind::Employees {
            for (field, key) in CHOICES {
                pick(
                    ui,
                    &snapshot,
                    m,
                    tr,
                    (MPick::Choice(field), 1, &tr.t(key)),
                    &mut out,
                );
            }
        }
        rows(ui, mc, &snapshot, (m, tr), &mut out);
    });
    // The foot gives Save and Close only.
    if foot.contains(&MCmd::Save) {
        out.push(MuCmd::Save);
    }
    if foot.contains(&MCmd::Close) {
        out.push(MuCmd::Close);
    }
    out
}

/// The rows: Name and Under (while "Under employee group" is All Items), and for employees the
/// date of joining and the PAN.
fn rows(
    ui: &mut Ui,
    mc: &mut MultiCreate,
    snapshot: &MultiCreate,
    (m, tr): (&PayrollMasters, &Tr),
    out: &mut Vec<MuCmd>,
) {
    let each = mc.every.is_none();
    let (name, cols) = match mc.kind {
        MultiKind::Groups => ("payroll.multi.group_name", 2),
        MultiKind::Employees => ("payroll.multi.employee_name", 1),
    };
    let (name, under) = (tr.t(name), tr.t("payroll.multi.under"));
    let (joined, pan) = (
        tr.t("payroll.employee.field.joined"),
        tr.t("payroll.multi.pan"),
    );
    for (i, row) in mc.rows.iter_mut().enumerate() {
        let first = i == 0;
        ui.end_row();
        cell(ui, cols, (&name, first), &mut row.name);
        if each {
            let label = if first { under.as_str() } else { "" };
            pick(ui, snapshot, m, tr, (MPick::Row(i), cols, label), out);
        }
        if mc.kind == MultiKind::Employees {
            cell(ui, 1, (&joined, first), &mut row.joined);
            cell(ui, 1, (&pan, first), &mut row.pan);
        }
    }
}
