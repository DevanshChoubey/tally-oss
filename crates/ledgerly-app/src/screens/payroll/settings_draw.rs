//! Drawing the payroll settings form, as the mock's `payroll.settings` and
//! `payroll.settings-new` lay it out (`design/mock-v2/index.html`, `paySettings`): a heading per
//! section of the help, the fields on the four-column grid, and the income tax section read from
//! the company's TDS details.

use egui::{Align, Layout, RichText, Ui, vec2};
use ledgerly_api::tds::masters::DeductorDetails;

use super::masters_draw::{frame, text};
use super::masters_tab::{MCmd, SettingsForm};
use super::settings_form::income_tax_text;
use crate::i18n::Tr;
use crate::theme::TEXT_META;
use crate::ui::{bold_font, tokens};

/// The size of a section heading (the mock's `h3`, `--t-h3`).
const TEXT_H3: f32 = 14.0;

/// A line across the grid with no label above it (the mock's `grid-column:1/-1`).
pub(super) fn across(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let width = ui.max_rect().width();
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        body(ui);
    });
}

/// A section heading across the grid.
pub(super) fn heading(ui: &mut Ui, words: &str) {
    across(ui, |ui| {
        let t = tokens(ui);
        let font = bold_font(ui, TEXT_H3);
        ui.label(RichText::new(words).font(font).color(t.text));
    });
}

/// Draws the settings sheet.
pub(super) fn sheet(
    ui: &mut Ui,
    form: &mut SettingsForm,
    deductor: Option<&DeductorDetails>,
    tr: &Tr,
    clicked: &mut Vec<MCmd>,
) {
    frame(ui, "payroll.settings.foot", tr, clicked, |ui, _| {
        let mut focus = form.focus_first;
        let d = &mut form.draft;
        let mut field = |ui: &mut Ui, span: u8, key: &str, value: &mut String| {
            text(ui, span, &tr.t(key), value, &mut focus);
        };
        heading(ui, &tr.t("payroll.settings.pf"));
        field(ui, 1, "payroll.settings.field.pf_rate", &mut d.pf_rate);
        field(ui, 1, "payroll.settings.field.company_code", &mut d.pf_code);
        field(
            ui,
            1,
            "payroll.settings.field.account_group",
            &mut d.pf_account_group,
        );
        field(ui, 1, "payroll.settings.field.security", &mut d.pf_security);
        heading(ui, &tr.t("payroll.settings.esi"));
        field(
            ui,
            2,
            "payroll.settings.field.company_code",
            &mut d.esi_code,
        );
        field(
            ui,
            2,
            "payroll.settings.field.esi_branch",
            &mut d.esi_branch,
        );
        heading(ui, &tr.t("payroll.settings.nps"));
        field(
            ui,
            2,
            "payroll.settings.field.nps_registration",
            &mut d.nps_registration,
        );
        field(
            ui,
            2,
            "payroll.settings.field.nps_branch",
            &mut d.nps_branch,
        );
        heading(ui, &tr.t("payroll.settings.pt"));
        field(
            ui,
            2,
            "payroll.settings.field.pt_registration",
            &mut d.pt_registration,
        );
        heading(ui, &tr.t("payroll.settings.income_tax"));
        across(ui, |ui| {
            let t = tokens(ui);
            ui.add(
                egui::Label::new(
                    RichText::new(income_tax_text(deductor, tr))
                        .size(TEXT_META)
                        .color(t.text_2),
                )
                .wrap(),
            );
        });
        form.focus_first = focus;
    });
}
