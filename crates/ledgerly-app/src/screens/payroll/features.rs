//! The company features of payroll (F11 on the payroll screen), laid out as the mock's
//! `payroll.features` and `payroll.features-refused` (`design/mock-v2/index.html`,
//! `payFeatures`): "Maintain Payroll" and "Enable Payroll Statutory", each Yes or No, as the
//! help names them (<https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read
//! 2026-11-30).
//!
//! The form holds only the two switches; saving goes through
//! [`ledgerly_api::Api::set_payroll_features`], which keeps every master and voucher and gives
//! the reason when it refuses.

use egui::{Align2, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use ledgerly_api::payroll::masters::PayrollFeatures;

use super::masters_draw::frame;
use super::masters_tab::MCmd;
use crate::i18n::Tr;
use crate::screens::masters::form_ui::{FIELD_HEIGHT, fld};
use crate::theme::{RADIUS_S, TEXT_INPUT, border_width};
use crate::ui::{kind, tokens};

/// The field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureField {
    /// "Maintain Payroll".
    Maintain,
    /// "Enable Payroll Statutory".
    Statutory,
}

/// The open F11 form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeaturesForm {
    /// The switches as they were when the form opened.
    pub opened: PayrollFeatures,
    /// The switches as set on the form.
    pub draft: PayrollFeatures,
    /// The field under the cursor.
    pub field: FeatureField,
}

impl FeaturesForm {
    /// The form, showing `features`, the cursor on "Maintain Payroll".
    #[must_use]
    pub fn new(features: PayrollFeatures) -> Self {
        Self {
            opened: features,
            draft: features,
            field: FeatureField::Maintain,
        }
    }

    /// Sets the field under the cursor to the other of Yes and No.
    pub fn toggle(&mut self) {
        match self.field {
            FeatureField::Maintain => self.draft.maintain = !self.draft.maintain,
            FeatureField::Statutory => self.draft.statutory = !self.draft.statutory,
        }
    }

    /// Moves the cursor to the other field.
    pub fn step(&mut self) {
        self.field = match self.field {
            FeatureField::Maintain => FeatureField::Statutory,
            FeatureField::Statutory => FeatureField::Maintain,
        };
    }
}

/// A key or click of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FCmd {
    /// Up, Down or Tab: the other field.
    Step,
    /// Space: Yes or No.
    Toggle,
    /// A click on a field's box: the cursor there, and Yes or No.
    Click(FeatureField),
    /// Ctrl+A: save.
    Save,
    /// Esc: close without saving.
    Cancel,
}

/// Reads the form's keys; the form has the keyboard while it is open.
pub(super) fn read_keys(ui: &Ui) -> Vec<FCmd> {
    use egui::{Key, Modifiers};
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            out.push(FCmd::Save);
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp)
            || i.consume_key(Modifiers::NONE, Key::ArrowDown)
            || i.consume_key(Modifiers::NONE, Key::Tab)
        {
            out.push(FCmd::Step);
        }
        if i.consume_key(Modifiers::NONE, Key::Space) {
            out.push(FCmd::Toggle);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(FCmd::Cancel);
        }
    });
    out
}

fn yes_no(on: bool, tr: &Tr) -> String {
    tr.t(if on { "payroll.yes" } else { "payroll.no" })
}

/// Draws the form under its heading and returns what was clicked.
pub(super) fn draw(ui: &mut Ui, form: &FeaturesForm, tr: &Tr) -> Vec<FCmd> {
    crate::screens::home::draw::title(ui, &tr.t("payroll.features.title"));
    ui.add_space(10.0);
    let mut sheet: Vec<MCmd> = Vec::new();
    let mut clicked = Vec::new();
    let width = ui.available_width().min(880.0);
    ui.allocate_ui_with_layout(
        vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            frame(ui, "payroll.features.foot", tr, &mut sheet, |ui, _| {
                for (field, key, on) in [
                    (
                        FeatureField::Maintain,
                        "payroll.features.maintain",
                        form.draft.maintain,
                    ),
                    (
                        FeatureField::Statutory,
                        "payroll.features.statutory",
                        form.draft.statutory,
                    ),
                ] {
                    let label = tr.t(key);
                    let value = yes_no(on, tr);
                    if switch_box(ui, &label, &value, form.field == field) {
                        clicked.push(FCmd::Click(field));
                    }
                }
            });
        },
    );
    if sheet.contains(&MCmd::Save) {
        clicked.push(FCmd::Save);
    }
    if sheet.contains(&MCmd::Close) {
        clicked.push(FCmd::Cancel);
    }
    clicked
}

/// A box drawn like the sheet's inputs holding Yes or No; `current` draws it with the accent
/// edge. Returns whether it was clicked.
fn switch_box(ui: &mut Ui, label: &str, value: &str, current: bool) -> bool {
    let mut hit = false;
    fld(ui, 1, label, |ui| {
        let t = tokens(ui);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), FIELD_HEIGHT), Sense::click());
        crate::ui::a11y::name(ui, &response, egui::accesskit::Role::ComboBox, label);
        let painter = ui.painter();
        painter.rect_filled(rect, RADIUS_S, t.surface);
        let edge = if current { t.accent } else { t.border_strong };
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
        hit = response.clicked();
    });
    hit
}
