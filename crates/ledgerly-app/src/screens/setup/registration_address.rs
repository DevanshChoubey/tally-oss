//! The card of a further GSTIN on the GSTINs screen (round s111): its address, which its invoices,
//! delivery challans, e-invoices and e-way bills show, and its removal. The first GSTIN's address
//! is the company's own, kept in the Company details.

use ledgerly_core::Gstin;
use ledgerly_model::{Address, Company, GstRegistration, registration_address};

use super::{FIELD_GAP_X, FIELD_GAP_Y, company_form, field, field_column, hint, input, line, span};
use crate::screens::gstin_choice::gstin_label;
use crate::theme::TEXT_INPUT;
use crate::ui::button::{ButtonKind, button};
use crate::ui::mock_table::panel_title;
use crate::ui::pick::PickOption;

/// An address as typed: its lines and PIN code.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AddressText {
    /// The lines, one under the other.
    pub lines: String,
    /// The PIN code.
    pub pincode: String,
}

impl AddressText {
    fn of(address: Option<&Address>) -> Self {
        address.map_or_else(Self::default, |a| Self {
            lines: a.lines.join("\n"),
            pincode: a.pincode.clone().unwrap_or_default(),
        })
    }

    /// The address typed; the engine trims it, checks it and gives it the GSTIN's State.
    #[must_use]
    pub fn read(&self) -> Address {
        Address {
            lines: self.lines.lines().map(str::to_owned).collect(),
            pincode: Some(self.pincode.clone()),
            state: None,
            country: String::new(),
        }
    }
}

/// The further GSTIN chosen, and its address as typed.
#[derive(Debug, Default)]
pub struct FurtherGstin {
    /// The place of the GSTIN chosen in the company's list.
    chosen: Option<usize>,
    /// The address, to change as typing does.
    pub text: AddressText,
    /// The GSTIN and the address the fields were filled from.
    filled: Option<(Gstin, Option<Address>)>,
}

/// What was asked of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardAsk {
    /// Save the address.
    Save,
    /// Remove the GSTIN.
    Remove,
}

impl FurtherGstin {
    /// Chooses `gstin`, as picking it does.
    pub fn choose(&mut self, company: &Company, gstin: &Gstin) {
        self.chosen = company.registrations.iter().position(|r| r.gstin == *gstin);
        self.fill(company);
    }

    /// The registration chosen: the company's only further one without asking.
    #[must_use]
    pub fn of<'a>(&self, company: &'a Company) -> Option<&'a GstRegistration> {
        match (company.registrations.as_slice(), self.chosen) {
            ([_, only], _) => Some(only),
            (all, Some(place @ 1..)) => all.get(place),
            (_, _) => None,
        }
    }

    /// Puts the address the company holds in the fields, when another GSTIN is chosen or the
    /// address kept has changed.
    pub(super) fn fill(&mut self, company: &Company) {
        let now = self
            .of(company)
            .map(|r| (r.gstin.clone(), r.address.clone()));
        if self.filled != now {
            let address = now.as_ref().and_then(|(_, address)| address.as_ref());
            self.text = AddressText::of(address);
            self.filled = now;
        }
    }

    /// Forgets the choice: the places in the company's list have moved.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Draws the card.
    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        company: &Company,
        busy: bool,
    ) -> Option<CardAsk> {
        panel_title(ui, None, &crate::i18n::t("gstins.address_title"));
        ui.add_space(FIELD_GAP_Y);
        hint(ui, &crate::i18n::t("gstins.address_hint"));
        ui.add_space(FIELD_GAP_Y);
        let col = field_column(ui);
        let name = crate::i18n::t("gstin_choice.label");
        let mut chosen = self.of(company).and_then(|own| {
            company
                .registrations
                .iter()
                .position(|r| r.gstin == own.gstin)
        });
        let mut picked = false;
        field(ui, span(col, 2), &name, |ui, w| {
            let options: Vec<PickOption<usize>> = company
                .registrations
                .iter()
                .enumerate()
                .skip(1)
                .map(|(place, r)| PickOption::new(place, gstin_label(&r.gstin)))
                .collect();
            picked = crate::ui::pick::pick(
                ui,
                company_form(),
                egui::Id::unique("gst-registrations-address-of"),
                &name,
                w,
                &mut chosen,
                &options,
                &crate::i18n::t("gstin_choice.choose"),
            )
            .chosen;
        });
        self.chosen = chosen;
        if picked {
            // The list moves on to the next field it knew, that of a GSTIN to add: the address
            // of the one just chosen comes first.
            let address = address_id("gst-registrations-address");
            ui.memory_mut(|m| m.request_focus(address));
        }
        self.fill(company);
        let own = self.of(company)?;
        ui.add_space(FIELD_GAP_Y);
        address_fields(ui, "gst-registrations-address", col, &mut self.text);
        ui.add_space(FIELD_GAP_Y);
        let mut ask = None;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let label = crate::i18n::t("gstins.save_address");
                if button(ui, &label, Some("Alt+S"), ButtonKind::Primary).clicked() {
                    ask = Some(CardAsk::Save);
                }
                let words = [("gstin", own.gstin.as_str())];
                let label = crate::i18n::tf("gstins.remove_one", &words);
                if button(ui, &label, Some("Alt+D"), ButtonKind::Secondary).clicked() {
                    ask = Some(CardAsk::Remove);
                }
            });
        });
        ask
    }
}

/// The address field of the card `salt`.
fn address_id(salt: &str) -> egui::Id {
    egui::Id::unique(salt).with("lines")
}

/// The address and PIN code fields; `salt` tells those of one card from another's.
pub(super) fn address_fields(ui: &mut egui::Ui, salt: &str, col: f32, text: &mut AddressText) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP_X;
        let name = crate::i18n::t("masters.field.address");
        field(ui, span(col, 2), &name, |ui, w| {
            // Enter starts a new line here; Tab moves on.
            let r = ui.add(
                egui::TextEdit::multiline(&mut text.lines)
                    .id(address_id(salt))
                    .margin(egui::Margin::symmetric(10, 7))
                    .font(egui::FontId::proportional(TEXT_INPUT))
                    .desired_rows(2)
                    .desired_width(w),
            );
            crate::ui::a11y::name(ui, &r, egui::accesskit::Role::MultilineTextInput, &name);
        });
        let name = crate::i18n::t("company.pincode");
        field(ui, col, &name, |ui, w| {
            let edit = input(&mut text.pincode).desired_width(w);
            let r = crate::ui::a11y::text_edit(ui, &name, edit);
            line(ui, &r);
        });
    });
}

/// The address the documents of `own` show, on one line; that it is not entered, when it is not.
pub(super) fn shown_address(company: &Company, own: &GstRegistration) -> String {
    let kept = registration_address(company, own).map_or_else(
        |_| String::new(),
        |a| {
            let parts = a.lines.iter().chain(a.pincode.as_ref());
            let parts = parts.map(|p| p.trim()).filter(|p| !p.is_empty());
            parts.collect::<Vec<_>>().join(", ")
        },
    );
    if kept.is_empty() {
        return crate::i18n::t("gstins.address_none");
    }
    kept
}
