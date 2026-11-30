//! Drawing the payroll screen's Masters tab, as the mock's `payroll.masters`,
//! `payroll.unit-create`, `payroll.group-create`, `payroll.type-create`,
//! `payroll.master-in-use`, `payroll.settings-view`, `payroll.employee-list` and
//! `payroll.pay-head-list` lay it out (`design/mock-v2/index.html`, `SCREENS.payroll`); the
//! settings form is `settings_draw`, the employee form `employee_draw`, the pay head form
//! `pay_head_draw`.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Align, Align2, Layout, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::rules::masters::AttendanceKind;
use ledgerly_api::tds::masters::DeductorDetails;

use super::masters_tab::{
    MCmd, MasterForm, MastersTab, PayMasterDraft, PayMasterKind, PickField, columns, options, rows,
    shown,
};
use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, GAP_X, GAP_Y, enter_moves_focus, fld, input};
use crate::theme::{RADIUS_S, SPACE_2, TEXT_BODY, TEXT_INPUT, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::{kind, para_text, tokens};

/// The widest the form grows (`style="max-width:880px"` on the mock's sheet).
const FORM_MAX_WIDTH: f32 = 880.0;

/// The widest the salary details form grows (`paySheet(…, 1100)`: its lines table is wider than
/// the other sheets).
const SALARY_FORM_MAX_WIDTH: f32 = 1100.0;

/// Draws the tab, with the masters and the company's TDS details, and returns what was clicked.
pub(super) fn draw(
    ui: &mut Ui,
    tab: &mut MastersTab,
    (m, deductor): (&PayrollMasters, Option<&DeductorDetails>),
    tr: &Tr,
) -> Vec<MCmd> {
    let mut clicked = Vec::new();
    if let Some(heading) = tab.form_title(tr) {
        title(ui, &heading);
        ui.add_space(10.0);
        if let Some(form) = tab.settings_mut() {
            let width = ui.available_width().min(FORM_MAX_WIDTH);
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                super::settings_draw::sheet(ui, form, deductor, tr, &mut clicked);
            });
        } else if let Some(form) = tab.employee_mut() {
            let width = ui.available_width().min(FORM_MAX_WIDTH);
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                super::employee_draw::sheet(ui, form, m, tr, &mut clicked);
            });
        } else if tab.pay_head().is_some() {
            let books = tab.books().clone();
            if let Some(form) = tab.pay_head_mut() {
                let width = ui.available_width().min(FORM_MAX_WIDTH);
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    super::pay_head_draw::sheet(ui, form, (m, &books), tr, &mut clicked);
                });
            }
        } else if tab.salary().is_some() {
            let books = tab.books().clone();
            if let Some(form) = tab.salary_mut() {
                let width = ui.available_width().min(SALARY_FORM_MAX_WIDTH);
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    let books = super::salary_draw::Books { m, books: &books };
                    super::salary_draw::sheet(ui, form, &books, tr, &mut clicked);
                });
            }
        } else if let Some(form) = tab.form_mut() {
            let width = ui.available_width().min(FORM_MAX_WIDTH);
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                sheet(ui, form, m, tr, &mut clicked);
            });
        }
        return clicked;
    }
    draw_kinds(ui, tab.kind(), tr, &mut clicked);
    if tab.kind() == PayMasterKind::Settings && tab.statutory_off() {
        crate::ui::note::note_with_icon(ui, NoteKind::Warn, Icon::Alert, |ui, ink| {
            let words = tr.t("payroll.settings.statutory_off");
            ui.add(egui::Label::new(para_text(&words, TEXT_BODY, ink)).wrap());
        });
        return clicked;
    }
    draw_keys(ui, tab.kind(), tr);
    if let Some(name) = tab.asking() {
        draw_question(ui, name, tr, &mut clicked);
        ui.add_space(SPACE_2);
    }
    draw_list(ui, tab, m, tr);
    if tab.kind() == PayMasterKind::Settings && m.config.is_some() {
        ui.add_space(10.0);
        let t = tokens(ui);
        let text = tr.tf(
            "payroll.settings.income_tax_line",
            &[("text", &super::settings_form::income_tax_text(deductor, tr))],
        );
        ui.add(egui::Label::new(para_text(&text, TEXT_META, t.text_2)).wrap());
    }
    clicked
}

fn draw_kinds(ui: &mut Ui, now: PayMasterKind, tr: &Tr, clicked: &mut Vec<MCmd>) {
    let labels = [
        tr.t("payroll.settings.kind"),
        tr.t("payroll.masters.units"),
        tr.t("payroll.masters.groups"),
        tr.t("payroll.masters.types"),
        tr.t("payroll.employee.kind"),
        tr.t("payroll.head.kind"),
        tr.t("payroll.salary.kind"),
    ];
    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
    let r = crate::ui::tabs::tabs(ui, &items, now.index());
    if let Some(k) = r.clicked.and_then(|i| PayMasterKind::ALL.get(i)) {
        clicked.push(MCmd::Kind(*k));
    }
}

/// The key line over the list (the mock's `p.meta`).
fn draw_keys(ui: &mut Ui, kind_now: PayMasterKind, tr: &Tr) {
    let t = tokens(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let all = [
            ("Alt+Left", None),
            ("Alt+Right", Some("payroll.masters.line.kind")),
            ("Alt+C", Some("payroll.masters.line.create")),
            ("Ctrl+Enter", Some("payroll.masters.line.alter")),
            ("Alt+D", Some("payroll.masters.line.delete")),
        ];
        // The settings are one record: altered, not created or deleted.
        let pairs: Vec<_> = all
            .into_iter()
            .filter(|(key, _)| {
                kind_now != PayMasterKind::Settings || !matches!(*key, "Alt+C" | "Alt+D")
            })
            .collect();
        for (key, words) in pairs {
            keycap(ui, key);
            if let Some(words) = words {
                ui.label(para_text(&tr.t(words), TEXT_META, t.text_2));
            }
        }
    });
    ui.add_space(10.0);
}

fn draw_question(ui: &mut Ui, name: &str, tr: &Tr, clicked: &mut Vec<MCmd>) {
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
                clicked.push(MCmd::Yes);
            }
            if button(
                ui,
                &tr.t("payroll.masters.key.keep"),
                Some("N"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicked.push(MCmd::No);
            }
        });
    });
}

fn draw_list(ui: &mut Ui, tab: &MastersTab, m: &PayrollMasters, tr: &Tr) {
    let kind_now = tab.kind();
    let lines = rows(m, tab.books(), kind_now, tr);
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        if lines.is_empty() {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let t = tokens(ui);
                    ui.label(para_text(
                        &tr.t("payroll.masters.none"),
                        TEXT_BODY,
                        t.text_2,
                    ));
                });
            return;
        }
        let head = columns(kind_now, tr);
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let widths = vec![Width::Rest; head.len()];
        let cells = lines
            .into_iter()
            .map(|r| {
                r.cells
                    .into_iter()
                    .map(mock_table::text_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
        let row = tab.row();
        mock_table::table_rows(ui, &widths, Some(&head), cells, Some(row));
    });
}

/// The form's sheet: the fields, a rule, and the foot with the note and the buttons.
fn sheet(ui: &mut Ui, form: &mut MasterForm, m: &PayrollMasters, tr: &Tr, clicked: &mut Vec<MCmd>) {
    frame(ui, "payroll.masters.foot", tr, clicked, |ui, clicked| {
        fields(ui, form, m, tr, clicked);
    });
}

/// A sheet: `body` lays out the fields on the four-column grid, then a rule, and the foot with
/// the note `foot_key` and the Cancel and Save buttons.
pub(super) fn frame(
    ui: &mut Ui,
    foot_key: &str,
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
    body: impl FnOnce(&mut Ui, &mut Vec<MCmd>),
) {
    let t = tokens(ui);
    let k = kind(ui);
    egui::Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(border_width(k), t.border))
        .corner_radius(crate::theme::RADIUS_M)
        .shadow(crate::theme::shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    enter_moves_focus(ui);
                    let width = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::left_to_right(Align::Min).with_main_wrap(true),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing = vec2(GAP_X, GAP_Y);
                            body(ui, clicked);
                        },
                    );
                });
            let rule = ui.available_rect_before_wrap();
            ui.painter().hline(
                rule.x_range(),
                rule.top() + 0.5,
                Stroke::new(border_width(k), t.border),
            );
            ui.add_space(1.0);
            foot(ui, foot_key, tr, clicked);
        });
}

fn foot(ui: &mut Ui, foot_key: &str, tr: &Tr, clicked: &mut Vec<MCmd>) {
    let t = tokens(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_2;
                let buttons_w = 340.0_f32.min(ui.available_width() / 2.0);
                let note_w = (ui.available_width() - buttons_w - 16.0).max(0.0);
                ui.allocate_ui_with_layout(vec2(note_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(note_w);
                    ui.label(
                        RichText::new(tr.t(foot_key))
                            .size(TEXT_META)
                            .color(t.text_2),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_icon(
                        ui,
                        Some(Icon::Save),
                        &tr.t("payroll.masters.key.save"),
                        Some("Ctrl+A"),
                        ButtonKind::Primary,
                    )
                    .clicked()
                    {
                        clicked.push(MCmd::Save);
                    }
                    if button(
                        ui,
                        &tr.t("payroll.masters.key.cancel"),
                        Some("Esc"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        clicked.push(MCmd::Close);
                    }
                });
            });
        });
}

/// A one-line text field; the first one takes the keyboard when the form opens.
pub(super) fn text(ui: &mut Ui, span: u8, label: &str, value: &mut String, focus: &mut bool) {
    fld(ui, span, label, |ui| {
        let response = input(ui, label, value);
        if *focus {
            response.request_focus();
            *focus = false;
        }
    });
}

/// A box drawn like an input showing the field's value; a click (or Enter or Space while it has
/// the keyboard) opens its pick list (the mock's `.ta`), drawn under it while open.
fn pick(
    ui: &mut Ui,
    form: &MasterForm,
    m: &PayrollMasters,
    tr: &Tr,
    (field, label): (PickField, &str),
    clicked: &mut Vec<MCmd>,
) {
    let value = shown(m, &form.draft, field, tr);
    fld(ui, 1, label, |ui| {
        let t = tokens(ui);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, label);
        let open = form.pick.filter(|(f, _)| *f == field);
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
            clicked.push(MCmd::Pick(field));
        }
        if let Some((_, at)) = open {
            let lines: Vec<String> = options(m, &form.draft, field, tr)
                .into_iter()
                .map(|(l, _)| l)
                .collect();
            let (_, chosen) = crate::screens::voucher_sheet::type_ahead(
                ui,
                ui.scope_id().with(("payroll-pick", label)),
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

fn fields(
    ui: &mut Ui,
    form: &mut MasterForm,
    m: &PayrollMasters,
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
) {
    let mut focus = form.focus_first;
    let snapshot = form.clone();
    let mut picks = |ui: &mut Ui, field: PickField, key: &str| {
        pick(ui, &snapshot, m, tr, (field, &tr.t(key)), clicked);
    };
    match &mut form.draft {
        PayMasterDraft::Unit(d) => {
            picks(ui, PickField::UnitType, "payroll.masters.field.type");
            if d.compound {
                picks(ui, PickField::FirstUnit, "payroll.masters.field.first_unit");
                let label = tr.t("payroll.masters.field.conversion");
                text(ui, 1, &label, &mut d.conversion, &mut focus);
                picks(
                    ui,
                    PickField::SecondUnit,
                    "payroll.masters.field.second_unit",
                );
            } else {
                let label = tr.t("payroll.masters.field.symbol");
                text(ui, 1, &label, &mut d.symbol, &mut focus);
                let label = tr.t("payroll.masters.field.formal_name");
                text(ui, 2, &label, &mut d.formal_name, &mut focus);
                let label = tr.t("payroll.masters.field.decimal_places");
                text(ui, 1, &label, &mut d.decimal_places, &mut focus);
            }
        }
        PayMasterDraft::Group(d) => {
            let label = tr.t("payroll.masters.field.name");
            text(ui, 2, &label, &mut d.name, &mut focus);
            picks(ui, PickField::GroupUnder, "payroll.masters.field.under");
            picks(
                ui,
                PickField::DefineSalary,
                "payroll.masters.field.define_salary",
            );
        }
        PayMasterDraft::Type(d) => {
            let label = tr.t("payroll.masters.field.name");
            text(ui, 2, &label, &mut d.name, &mut focus);
            picks(ui, PickField::TypeUnder, "payroll.masters.field.under");
            picks(
                ui,
                PickField::AttendanceKind,
                "payroll.masters.field.attendance_type",
            );
            // The unit is for a production type alone (the help page's field list).
            if d.kind == AttendanceKind::Production {
                picks(ui, PickField::Unit, "payroll.masters.field.unit");
            }
        }
    }
    form.focus_first = focus;
}
