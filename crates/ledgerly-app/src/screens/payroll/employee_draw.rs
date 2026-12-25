//! Drawing the employee form, as the mock's `payroll.employee-create` and
//! `payroll.employee-refused` lay it out (`design/mock-v2/index.html`, `payEmployee`): the name,
//! group and date of joining, then a section per part of the help (general information, bank
//! details, statutory details), previous employment, the tax claims and the
//! separation details.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align2, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::masters::PayrollMasters;

use super::employee_claims::row_label;
use super::employee_form::{EmpPick, EmployeeForm, options, shown};
use super::masters_draw::{frame, text};
use super::masters_tab::MCmd;
use super::settings_draw::heading;
use crate::i18n::Tr;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld};
use crate::theme::{RADIUS_S, TEXT_INPUT, border_width};
use crate::ui::{kind, tokens};

/// A box drawn like an input showing the field's value; a click opens its pick list (the mock's
/// `.ta`), drawn under it while open.
fn pick(
    ui: &mut Ui,
    form: &EmployeeForm,
    m: &PayrollMasters,
    tr: &Tr,
    (field, key): (EmpPick, &str),
    clicked: &mut Vec<MCmd>,
) {
    let label = match field.row() {
        Some(n) => row_label(n, key, tr),
        None => tr.t(key),
    };
    let value = shown(m, &form.draft, field, tr);
    fld(ui, 1, &label, |ui| {
        let t = tokens(ui);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, &label);
        let open = form.pick().filter(|(f, _)| *f == field);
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
            clicked.push(MCmd::EmpPick(field));
        }
        if let Some((_, at)) = open {
            let lines: Vec<String> = options(m, field, tr).into_iter().map(|(l, _)| l).collect();
            // The Under list names Alt+C, which creates a group on the fly (cp7).
            let caption = if field == EmpPick::Under {
                tr.tf("payroll.employee.under_caption", &[("label", &label)])
            } else {
                label.clone()
            };
            let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
                ui,
                ui.scope_id().with(("payroll-emp-pick", key, field.row())),
                rect,
                &caption,
                &lines,
                at,
            );
            if let Some(i) = chosen {
                clicked.push(MCmd::PickLine(i));
            }
        }
    });
}

/// Draws the employee sheet.
pub(super) fn sheet(
    ui: &mut Ui,
    form: &mut EmployeeForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
) {
    frame(ui, "payroll.employee.foot", tr, clicked, |ui, clicked| {
        let snapshot = form.clone();
        let mut focus = form.focus_first;
        let mut picks = |ui: &mut Ui, field: EmpPick, key: &str| {
            pick(ui, &snapshot, m, tr, (field, key), clicked);
        };
        let d = &mut form.draft;
        let mut field = |ui: &mut Ui, span: u8, key: &str, value: &mut String| {
            text(ui, span, &tr.t(key), value, &mut focus);
        };
        field(ui, 2, "payroll.employee.field.name", &mut d.name);
        picks(ui, EmpPick::Under, "payroll.employee.field.under");
        field(ui, 1, "payroll.employee.field.joined", &mut d.joined);
        picks(
            ui,
            EmpPick::DefineSalary,
            "payroll.masters.field.define_salary",
        );
        general(ui, d, tr, &mut field, &mut picks);
        bank(ui, d, tr, &mut field, &mut picks);
        statutory(ui, d, tr, &mut field, &mut picks);
        super::employee_previous::section(ui, &mut d.previous, tr, &mut focus);
        super::employee_claims::section(ui, &mut d.claims, tr, &mut focus, &mut picks);
        separation(ui, d, tr, &mut |ui, span, key, value| {
            text(ui, span, &tr.t(key), value, &mut focus);
        });
        form.focus_first = focus;
    });
}

type Field<'a> = dyn FnMut(&mut Ui, u8, &str, &mut String) + 'a;
type Picks<'a> = dyn FnMut(&mut Ui, EmpPick, &str) + 'a;

fn general(
    ui: &mut Ui,
    d: &mut super::employee_form::EmployeeDraft,
    tr: &Tr,
    field: &mut Field<'_>,
    picks: &mut Picks<'_>,
) {
    heading(ui, &tr.t("payroll.employee.sec.general"));
    let g = &mut d.general;
    field(ui, 1, "payroll.employee.field.number", &mut g.number);
    field(
        ui,
        1,
        "payroll.employee.field.designation",
        &mut g.designation,
    );
    field(ui, 1, "payroll.employee.field.location", &mut g.location);
    picks(ui, EmpPick::Gender, "payroll.employee.field.gender");
    field(
        ui,
        1,
        "payroll.employee.field.blood_group",
        &mut g.blood_group,
    );
    field(ui, 1, "payroll.employee.field.dob", &mut g.date_of_birth);
    field(ui, 2, "payroll.employee.field.address", &mut g.address);
}

fn bank(
    ui: &mut Ui,
    d: &mut super::employee_form::EmployeeDraft,
    tr: &Tr,
    field: &mut Field<'_>,
    picks: &mut Picks<'_>,
) {
    heading(ui, &tr.t("payroll.employee.sec.bank"));
    picks(ui, EmpPick::Bank, "payroll.employee.field.provide_bank");
    // The help shows the bank fields once "Provide bank details" is Yes.
    if d.bank.provide {
        let b = &mut d.bank;
        field(
            ui,
            1,
            "payroll.employee.field.account",
            &mut b.account_number,
        );
        field(ui, 1, "payroll.employee.field.ifsc", &mut b.ifsc);
        field(ui, 1, "payroll.employee.field.bank_name", &mut b.bank_name);
        field(ui, 1, "payroll.employee.field.branch", &mut b.branch);
        field(
            ui,
            2,
            "payroll.employee.field.transaction",
            &mut b.transaction_type,
        );
    }
}

fn statutory(
    ui: &mut Ui,
    d: &mut super::employee_form::EmployeeDraft,
    tr: &Tr,
    field: &mut Field<'_>,
    picks: &mut Picks<'_>,
) {
    heading(ui, &tr.t("payroll.employee.sec.statutory"));
    let s = &mut d.statutory;
    field(ui, 1, "payroll.employee.field.pan", &mut s.pan);
    field(ui, 1, "payroll.employee.field.aadhaar", &mut s.aadhaar);
    field(ui, 1, "payroll.employee.field.uan", &mut s.uan);
    field(ui, 1, "payroll.employee.field.pf_number", &mut s.pf_number);
    picks(ui, EmpPick::EpsMember, "payroll.employee.field.eps_member");
    field(
        ui,
        1,
        "payroll.employee.field.eps_number",
        &mut s.eps_number,
    );
    field(
        ui,
        1,
        "payroll.employee.field.eps_joined",
        &mut s.eps_joined,
    );
    picks(
        ui,
        EmpPick::OutsideEps,
        "payroll.employee.field.outside_eps",
    );
    field(ui, 1, "payroll.employee.field.pf_joined", &mut s.pf_joined);
    field(
        ui,
        1,
        "payroll.employee.field.esi_number",
        &mut s.esi_number,
    );
    field(
        ui,
        1,
        "payroll.employee.field.dispensary",
        &mut s.dispensary,
    );
    picks(
        ui,
        EmpPick::EsiDisabled,
        "payroll.employee.field.esi_disabled",
    );
    field(ui, 1, "payroll.employee.field.pran", &mut s.pran);
    picks(ui, EmpPick::PtState, "payroll.employee.field.pt_state");
    picks(ui, EmpPick::TaxRegime, "payroll.employee.field.regime");
    picks(ui, EmpPick::Resident, "payroll.employee.field.resident");
}

fn separation(
    ui: &mut Ui,
    d: &mut super::employee_form::EmployeeDraft,
    tr: &Tr,
    field: &mut Field<'_>,
) {
    heading(ui, &tr.t("payroll.employee.sec.separation"));
    let s = &mut d.separation;
    field(ui, 1, "payroll.employee.field.resigned", &mut s.resigned);
    field(
        ui,
        2,
        "payroll.employee.field.leaving",
        &mut s.leaving_reason,
    );
    field(
        ui,
        1,
        "payroll.employee.field.pf_relieved",
        &mut s.pf_relieved,
    );
}
