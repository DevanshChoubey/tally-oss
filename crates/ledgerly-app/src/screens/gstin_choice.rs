//! Which of the company's GSTINs a voucher belongs to, on the entry screens (round s110).
//!
//! Each registration is a distinct person (CGST Act s.25(4),
//! <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), with its own tax,
//! numbers and returns. A company with one GSTIN is asked nothing and sees nothing new. A company
//! with several chooses on every new voucher; none is filled in, because the wrong one gives the
//! wrong tax. A voucher saved before it could be recorded opens with none, and saving asks for it
//! (`shell::submit::gstin_missing`).

use egui::Ui;
use ledgerly_core::{Gstin, StateCode};
use ledgerly_model::{Company, Voucher};

use super::voucher_sheet as sheet;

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

    /// The list of the company's GSTINs, each with its State. Draws nothing when none is offered.
    pub(crate) fn combo(&mut self, ui: &mut Ui, salt: &str) {
        if !self.is_offered() {
            return;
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
            sheet::caption(ui, &crate::i18n::t("gstin_choice.label"), None);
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
