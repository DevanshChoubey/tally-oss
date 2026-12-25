//! Which of the company's GSTINs a voucher belongs to, on the entry screens (round s110).
//!
//! Each registration is a distinct person (CGST Act s.25(4),
//! <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), with its own tax,
//! numbers and returns. A company with one GSTIN is asked nothing and sees nothing new. A company
//! with several chooses on every new voucher; none is filled in, because the wrong one gives the
//! wrong tax. A voucher saved before it could be recorded opens with none, and saving asks for it
//! (`shell::submit::gstin_missing`).

use egui::{Key, Modifiers, Ui};
use ledgerly_core::{Gstin, StateCode};
use ledgerly_model::{Company, Voucher};

use super::voucher_sheet as sheet;

/// The key of the list: the next GSTIN, the first when none is chosen. The list is no part of the
/// entry screens' field order, so without a key a voucher that must have a GSTIN could not be
/// entered from the keyboard. Our own choice, beside F3, the company.
pub(crate) const NEXT_KEY: &str = "Alt+F3";

/// Whether [`NEXT_KEY`] was pressed; the press is taken. Nothing is taken while `ui` is off (a
/// question is open over the screen).
pub(crate) fn next_pressed(ui: &Ui) -> bool {
    ui.is_enabled() && ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::F3))
}

/// The caption of the list, with its key.
pub(crate) fn caption(ui: &mut Ui) {
    let label = crate::i18n::t("gstin_choice.label");
    sheet::caption(ui, &label, Some(NEXT_KEY));
}

/// The company's GSTINs, when it has several, and the one chosen for the voucher on screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GstinChoice {
    /// Empty for a company with one GSTIN or none, or with GST off.
    held: Vec<Gstin>,
    /// The one the voucher records; kept as stored even when none is offered.
    chosen: Option<Gstin>,
}

impl GstinChoice {
    /// The choice for a new voucher of `company`: none made.
    #[must_use]
    pub fn of(company: &Company) -> Self {
        let several = company.features.gst && company.registrations.len() > 1;
        Self {
            held: company
                .registrations
                .iter()
                .filter(|_| several)
                .map(|r| r.gstin.clone())
                .collect(),
            chosen: None,
        }
    }

    /// The choice as saved voucher `v` records it.
    #[must_use]
    pub fn recorded(company: &Company, v: &Voucher) -> Self {
        Self {
            chosen: v.rare.gst_registration.clone(),
            ..Self::of(company)
        }
    }

    /// The same company's choice for another voucher: none made.
    #[must_use]
    pub fn unmade(&self) -> Self {
        Self {
            held: self.held.clone(),
            chosen: None,
        }
    }

    /// Whether the user is asked: the company has several GSTINs.
    #[must_use]
    pub fn is_offered(&self) -> bool {
        !self.held.is_empty()
    }

    /// Whether the user is asked and has not answered.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        self.is_offered() && self.chosen.is_none()
    }

    /// Whether `gstin` is one of the several the company holds.
    #[must_use]
    pub fn holds(&self, gstin: &Gstin) -> bool {
        self.held.contains(gstin)
    }

    /// The GSTIN chosen, if any.
    #[must_use]
    pub fn chosen(&self) -> Option<&Gstin> {
        self.chosen.as_ref()
    }

    /// The State of the GSTIN chosen, if any.
    #[must_use]
    pub fn state(&self) -> Option<StateCode> {
        self.chosen.as_ref().and_then(Gstin::state)
    }

    /// Chooses `gstin`; one the company does not hold changes nothing.
    pub fn choose(&mut self, gstin: &Gstin) {
        if self.held.contains(gstin) {
            self.chosen = Some(gstin.clone());
        }
    }

    /// Chooses the GSTIN after the one chosen, in the company's order and round again; the first when
    /// none is chosen. Nothing for a company that is not asked.
    pub fn choose_next(&mut self) {
        let at = self
            .chosen
            .as_ref()
            .and_then(|c| self.held.iter().position(|g| g == c))
            .map_or(0, |at| at.saturating_add(1));
        if let Some(next) = self.held.get(at).or_else(|| self.held.first()) {
            self.chosen = Some(next.clone());
        }
    }

    /// The list of the company's GSTINs, each with its State. Draws nothing when none is offered.
    pub(crate) fn combo(&mut self, ui: &mut Ui, salt: &str) {
        if !self.is_offered() {
            return;
        }
        if next_pressed(ui) {
            self.choose_next();
        }
        let shown = self
            .chosen
            .as_ref()
            .map_or_else(|| crate::i18n::t("gstin_choice.choose"), gstin_label);
        let mut picked = None;
        let combo = egui::ComboBox::from_id_salt(salt)
            .selected_text(shown)
            .width(260.0)
            .show_ui(ui, |ui| {
                for gstin in &self.held {
                    let on = self.chosen.as_ref() == Some(gstin);
                    if ui.selectable_label(on, gstin_label(gstin)).clicked() {
                        picked = Some(gstin.clone());
                    }
                }
            });
        crate::ui::a11y::name(
            ui,
            &combo.response,
            egui::Role::ComboBox,
            &crate::i18n::t("gstin_choice.label"),
        );
        if let Some(gstin) = picked {
            self.chosen = Some(gstin);
        }
    }

    /// The row under a voucher's head: the caption and the list, and `hint` while none is chosen.
    pub(crate) fn row(&mut self, ui: &mut Ui, salt: &str, hint: &str) {
        if !self.is_offered() {
            return;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            caption(ui);
            ui.add_space(8.0);
            self.combo(ui, salt);
        });
        if self.is_missing() {
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::hint(ui, hint);
            });
        }
    }
}

/// A GSTIN as the lists show it: with its State.
pub(crate) fn gstin_label(gstin: &Gstin) -> String {
    gstin.state().map_or_else(
        || gstin.to_string(),
        |state| format!("{gstin} \u{b7} {}", state.name()),
    )
}
