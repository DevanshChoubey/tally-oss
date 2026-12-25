//! Drawing the pay head form, as the mock's `payroll.pay-head-attendance`,
//! `payroll.pay-head-computed`, `payroll.pay-head-pt` and `payroll.pay-head-refused` lay it out
//! (`design/mock-v2/index.html`, `payHead`): the fields in the help's order, then the
//! calculation type and the fields it asks for, the slabs of a computed pay head, or the rule
//! pack's statement for a statutory pay type whose rates the law fixes.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align2, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::{
    CalcPeriod, PayHeadType, RoundingMethod, StatutoryType,
};

use super::masters_draw::{frame, text};
use super::masters_tab::MCmd;
use super::pay_head_form::{
    CalcKind, ComputeKind, HeadPick, PayHeadBooks, PayHeadDraft, PayHeadForm, PerDayKind, options,
    shown,
};
use super::settings_draw::{across, heading};
use crate::i18n::Tr;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld};
use crate::theme::{RADIUS_S, TEXT_INPUT, border_width};
use crate::ui::note::{NoteKind, note};
use crate::ui::{kind, tokens};

/// What a pick box needs to show its value and its list.
struct Picker<'a> {
    form: &'a PayHeadForm,
    m: &'a PayrollMasters,
    books: &'a PayHeadBooks,
    tr: &'a Tr,
}

impl Picker<'_> {
    /// A box drawn like an input showing the field's value; a click opens its pick list (the
    /// mock's `.ta`), drawn under it while open.
    fn pick(&self, ui: &mut Ui, field: HeadPick, label: &str, clicked: &mut Vec<MCmd>) {
        self.pick_span(ui, 1, field, label, clicked);
    }

    /// As [`Picker::pick`], `span` columns wide.
    fn pick_span(
        &self,
        ui: &mut Ui,
        span: u8,
        field: HeadPick,
        label: &str,
        clicked: &mut Vec<MCmd>,
    ) {
        let value = shown(self.m, self.books, &self.form.draft, field, self.tr);
        fld(ui, span, label, |ui| {
            let t = tokens(ui);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
            crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, label);
            let open = self.form.pick().filter(|(f, _)| *f == field);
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
                clicked.push(MCmd::HeadPick(field));
            }
            if let Some((_, at)) = open {
                let lines: Vec<String> =
                    options(self.m, self.books, &self.form.draft, field, self.tr)
                        .into_iter()
                        .map(|(l, _)| l)
                        .collect();
                let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
                    ui,
                    ui.scope_id().with(("payroll-head-pick", label)),
                    rect,
                    label,
                    &lines,
                    at,
                );
                if let Some(i) = chosen {
                    clicked.push(MCmd::PickLine(i));
                }
            }
        });
    }
}

/// A label for line `n` (from 0) of a repeated field: the field's own for the first, numbered
/// after it, so that each box has a name of its own.
fn numbered(base: &str, n: usize) -> String {
    if n == 0 {
        base.to_owned()
    } else {
        format!("{base} ({})", n + 1)
    }
}

/// Whether the help shows the statutory pay type for the pay head type.
fn statutory_kind(kind: Option<PayHeadType>) -> bool {
    matches!(
        kind,
        Some(
            PayHeadType::EmployeeStatutoryDeductions
                | PayHeadType::EmployerStatutoryContributions
                | PayHeadType::EmployerOtherCharges
        )
    )
}

/// Draws the pay head sheet.
pub(super) fn sheet(
    ui: &mut Ui,
    form: &mut PayHeadForm,
    (m, books): (&PayrollMasters, &PayHeadBooks),
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
) {
    if form.draft.calculation == Some(CalcKind::Computed) && !form.draft.from_rule_pack() {
        form.draft.keep_blank_lines();
    }
    frame(ui, "payroll.head.foot", tr, clicked, |ui, clicked| {
        let snapshot = form.clone();
        let p = Picker {
            form: &snapshot,
            m,
            books,
            tr,
        };
        let mut focus = form.focus_first;
        head_fields(ui, &mut form.draft, &p, &mut focus, clicked);
        heading(ui, &tr.t("payroll.head.sec.calculation"));
        p.pick(
            ui,
            HeadPick::Calculation,
            &tr.t("payroll.head.field.calculation"),
            clicked,
        );
        calculation(ui, &mut form.draft, &p, &mut focus, clicked);
        form.focus_first = focus;
    });
}

/// The fields before the calculation type, in the help's order.
fn head_fields(
    ui: &mut Ui,
    d: &mut PayHeadDraft,
    p: &Picker<'_>,
    focus: &mut bool,
    clicked: &mut Vec<MCmd>,
) {
    let tr = p.tr;
    let label = |key: &str| tr.t(key);
    text(ui, 2, &label("payroll.head.field.name"), &mut d.name, focus);
    p.pick_span(
        ui,
        2,
        HeadPick::Kind,
        &label("payroll.head.field.type"),
        clicked,
    );
    if statutory_kind(d.kind) || d.statutory.is_some() {
        p.pick(
            ui,
            HeadPick::Statutory,
            &label("payroll.head.field.statutory"),
            clicked,
        );
    }
    if d.statutory == Some(StatutoryType::ProfessionalTax) {
        let l = label("payroll.head.field.registration");
        text(ui, 1, &l, &mut d.registration, focus);
    }
    p.pick(
        ui,
        HeadPick::Income,
        &label("payroll.head.field.income"),
        clicked,
    );
    p.pick(
        ui,
        HeadPick::Under,
        &label("payroll.head.field.under"),
        clicked,
    );
    p.pick(
        ui,
        HeadPick::AffectsNet,
        &label("payroll.head.field.affects_net"),
        clicked,
    );
    let l = label("payroll.head.field.payslip");
    text(ui, 2, &l, &mut d.payslip_name, focus);
    // A reimbursement of what was spent on duty is told from one of the employee's own expenses.
    if d.kind
        .is_none_or(|k| k.is_earning() || k == PayHeadType::Reimbursements)
    {
        p.pick_span(
            ui,
            2,
            HeadPick::TaxComponent,
            &label("payroll.head.field.tax_component"),
            clicked,
        );
    }
    // The help shows gratuity and the income tax details for an earning.
    if d.kind.is_none_or(PayHeadType::is_earning) {
        p.pick(
            ui,
            HeadPick::Gratuity,
            &label("payroll.head.field.gratuity"),
            clicked,
        );
        p.pick(
            ui,
            HeadPick::Taxable,
            &label("payroll.head.field.taxable"),
            clicked,
        );
        p.pick(
            ui,
            HeadPick::NpsSalary,
            &label("payroll.head.field.nps_salary"),
            clicked,
        );
        p.pick_span(
            ui,
            2,
            HeadPick::TaxBasis,
            &label("payroll.head.field.tax_basis"),
            clicked,
        );
    }
}

/// The fields the calculation type asks for.
fn calculation(
    ui: &mut Ui,
    d: &mut PayHeadDraft,
    p: &Picker<'_>,
    focus: &mut bool,
    clicked: &mut Vec<MCmd>,
) {
    let tr = p.tr;
    let label = |key: &str| tr.t(key);
    match d.calculation {
        None | Some(CalcKind::FlatRate | CalcKind::IncomeTaxSlab) => {}
        // A value typed in the voucher is not rounded (the help shows no rounding for it).
        Some(CalcKind::UserDefined) => return,
        Some(CalcKind::OnAttendance) => attendance(ui, d, p, focus, clicked),
        Some(CalcKind::OnProduction) => p.pick(
            ui,
            HeadPick::Production,
            &label("payroll.head.field.production"),
            clicked,
        ),
        Some(CalcKind::Computed) => {
            p.pick(
                ui,
                HeadPick::Compute,
                &label("payroll.head.field.compute"),
                clicked,
            );
        }
    }
    rounding(ui, d, p, focus, clicked);
    if d.calculation == Some(CalcKind::Computed) {
        if d.compute == Some(ComputeKind::Formula) {
            formula(ui, d, p, clicked);
        }
        match d.statutory.and_then(StatutoryType::rule_pack_statement) {
            Some(statement) if d.from_rule_pack() => across(ui, |ui| {
                note(ui, NoteKind::Info, statement);
            }),
            Some(_) | None => slabs(ui, d, p, focus, clicked),
        }
    }
}

/// On Attendance: the attendance type, the period and, for a month's rate, the per day basis.
fn attendance(
    ui: &mut Ui,
    d: &mut PayHeadDraft,
    p: &Picker<'_>,
    focus: &mut bool,
    clicked: &mut Vec<MCmd>,
) {
    let tr = p.tr;
    let label = |key: &str| tr.t(key);
    p.pick(
        ui,
        HeadPick::Attendance,
        &label("payroll.head.field.attendance"),
        clicked,
    );
    p.pick(
        ui,
        HeadPick::Period,
        &label("payroll.head.field.period"),
        clicked,
    );
    if d.period == Some(CalcPeriod::Days) {
        return;
    }
    p.pick(
        ui,
        HeadPick::PerDay,
        &label("payroll.head.field.per_day"),
        clicked,
    );
    match d.per_day {
        Some(PerDayKind::UserDefined) => {
            let l = label("payroll.head.field.days");
            text(ui, 1, &l, &mut d.per_day_days, focus);
        }
        Some(PerDayKind::UserDefinedCalendar) => p.pick(
            ui,
            HeadPick::Calendar,
            &label("payroll.head.field.calendar"),
            clicked,
        ),
        Some(PerDayKind::CalendarPeriod) | None => {}
    }
}

fn rounding(
    ui: &mut Ui,
    d: &mut PayHeadDraft,
    p: &Picker<'_>,
    focus: &mut bool,
    clicked: &mut Vec<MCmd>,
) {
    let tr = p.tr;
    p.pick(
        ui,
        HeadPick::Rounding,
        &tr.t("payroll.head.field.rounding"),
        clicked,
    );
    if d.rounding
        .is_some_and(|r| r != RoundingMethod::NotApplicable)
    {
        let l = tr.t("payroll.head.field.limit");
        text(ui, 1, &l, &mut d.rounding_limit, focus);
    }
}

/// The formula's lines: the pay heads added, then those subtracted, each with a new line after
/// the last.
fn formula(ui: &mut Ui, d: &PayHeadDraft, p: &Picker<'_>, clicked: &mut Vec<MCmd>) {
    let tr = p.tr;
    heading(ui, &tr.t("payroll.head.sec.formula"));
    let add = tr.t("payroll.head.field.add");
    for i in 0..=d.add.len() {
        p.pick(ui, HeadPick::Add(i), &numbered(&add, i), clicked);
    }
    across(ui, |_| {});
    let subtract = tr.t("payroll.head.field.subtract");
    for i in 0..=d.subtract.len() {
        p.pick(ui, HeadPick::Subtract(i), &numbered(&subtract, i), clicked);
    }
}

/// The slab revisions: an Effective From date, then a line per slab (Amount Greater Than, Amount
/// Up To, Slab Type, Value).
fn slabs(
    ui: &mut Ui,
    d: &mut PayHeadDraft,
    p: &Picker<'_>,
    focus: &mut bool,
    clicked: &mut Vec<MCmd>,
) {
    let tr = p.tr;
    heading(ui, &tr.t("payroll.head.sec.slabs"));
    let (from, greater, up_to, slab_type, value) = (
        tr.t("payroll.head.field.from"),
        tr.t("payroll.head.field.greater_than"),
        tr.t("payroll.head.field.up_to"),
        tr.t("payroll.head.field.slab_type"),
        tr.t("payroll.head.field.value"),
    );
    // Slab lines are numbered across the revisions, so that every box has a name of its own.
    let mut n = 0;
    for (r, rev) in d.revisions.iter_mut().enumerate() {
        text(ui, 1, &numbered(&from, r), &mut rev.from, focus);
        across(ui, |_| {});
        for (j, s) in rev.slabs.iter_mut().enumerate() {
            text(ui, 1, &numbered(&greater, n), &mut s.greater_than, focus);
            text(ui, 1, &numbered(&up_to, n), &mut s.up_to, focus);
            p.pick(
                ui,
                HeadPick::SlabType(r, j),
                &numbered(&slab_type, n),
                clicked,
            );
            text(ui, 1, &numbered(&value, n), &mut s.value, focus);
            n += 1;
        }
    }
}
