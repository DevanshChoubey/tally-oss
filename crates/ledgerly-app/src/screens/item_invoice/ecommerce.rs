//! The e-commerce operator of a sale (round s99, mock `sales-invoice.ecommerce`).
//!
//! A sale made through an online marketplace names the operator, a party ledger marked as an
//! e-commerce operator with the registration it collects tax at source under (the ledger form's
//! "E-commerce operator GSTIN"), and says which provision applies: CGST Act section 52, where the
//! operator collects tax at source and the seller pays the GST, or section 9(5), where the
//! operator pays the GST. The choice is the user's and is never worked out from the description
//! of the goods. The returns read it: GSTR-1 table 14 and GSTR-3B table 3.1.1.
//!
//! The row is shown on a sales invoice when the company has an operator ledger (or the invoice
//! already names one), so a company with none sees the screen as before. A credit note takes its
//! invoice's operator and asks nothing.

use egui::Ui;
use ledgerly_core::LedgerId;
use ledgerly_model::{EcommerceSection, EcommerceSupply, Masters};

use super::{InvoiceDraft, InvoiceError, InvoiceKind, ItemInvoiceScreen};
use crate::screens::voucher_sheet as sheet;

/// What the invoice says of its e-commerce operator, as chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EcommerceDraft {
    /// The operator's ledger; `None` for a sale not made through an operator.
    pub operator: Option<LedgerId>,
    /// Section 52 or section 9(5); asked once an operator is chosen.
    pub section: Option<EcommerceSection>,
}

impl EcommerceDraft {
    /// `true` when nothing is chosen.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.operator.is_none() && self.section.is_none()
    }
}

/// Whether an invoice of `kind` asks for an operator: a sales invoice does.
fn takes_operator(kind: InvoiceKind, gst_enabled: bool) -> bool {
    let sales = match kind {
        InvoiceKind::Sales => true,
        InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
    };
    sales && gst_enabled
}

/// The party ledgers marked as e-commerce operators, by name.
#[must_use]
pub fn operator_ledgers(masters: &Masters) -> Vec<(LedgerId, String)> {
    let mut out: Vec<(LedgerId, String)> = masters
        .ledgers
        .values()
        .filter(|l| {
            l.party
                .as_ref()
                .is_some_and(|p| p.ecommerce_operator.is_some())
        })
        .map(|l| (l.id, l.name.clone()))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    out
}

/// The words of a section as the invoice's list shows them.
fn section_key(section: EcommerceSection) -> &'static str {
    match section {
        EcommerceSection::Collects52 => "invoice.ecommerce.s52",
        EcommerceSection::Pays95 => "invoice.ecommerce.s95",
    }
}

impl InvoiceDraft {
    /// What the saved sale records of its operator: nothing unless it is a sales invoice that
    /// names one, so a choice left over from another kind is not saved.
    ///
    /// # Errors
    /// [`InvoiceError::EcommerceSection`] when an operator is named and the section is not.
    pub(super) fn ecommerce_supply(&self) -> Result<Option<EcommerceSupply>, InvoiceError> {
        if !takes_operator(self.kind, self.gst_enabled) {
            return Ok(None);
        }
        let Some(operator) = self.ecommerce.operator else {
            return Ok(None);
        };
        let Some(section) = self.ecommerce.section else {
            return Err(InvoiceError::EcommerceSection);
        };
        Ok(Some(EcommerceSupply { operator, section }))
    }
}

impl ItemInvoiceScreen {
    /// The choice of GSTIN on the invoice (round s110).
    pub fn registration_mut(&mut self) -> &mut crate::screens::gstin_choice::GstinChoice {
        &mut self.draft.registration
    }

    /// The operator the invoice names, if any.
    #[must_use]
    pub fn ecommerce_operator(&self) -> Option<LedgerId> {
        self.draft.ecommerce.operator
    }

    /// The section chosen for the operator, if any.
    #[must_use]
    pub fn ecommerce_section(&self) -> Option<EcommerceSection> {
        self.draft.ecommerce.section
    }

    /// Chooses the operator (a sales invoice only); `None` takes the choice off, section included.
    pub fn set_ecommerce_operator(&mut self, operator: Option<LedgerId>) {
        if !takes_operator(self.draft.kind, self.draft.gst_enabled) {
            return;
        }
        self.draft.ecommerce.operator = operator;
        if operator.is_none() {
            self.draft.ecommerce.section = None;
        }
    }

    /// Chooses the section for the operator (a sales invoice only).
    pub fn set_ecommerce_section(&mut self, section: Option<EcommerceSection>) {
        if takes_operator(self.draft.kind, self.draft.gst_enabled) {
            self.draft.ecommerce.section = section;
        }
    }

    /// The row under the head: the operator, then the section once an operator is chosen. A
    /// company with no operator ledger and an invoice that names none shows nothing.
    pub(super) fn draw_ecommerce(&mut self, ui: &mut Ui, masters: &Masters) {
        if !takes_operator(self.draft.kind, self.draft.gst_enabled) {
            return;
        }
        let operators = operator_ledgers(masters);
        if operators.is_empty() && self.draft.ecommerce.is_blank() {
            return;
        }
        let tr = crate::i18n::current();
        let none = tr.t("invoice.ecommerce.none");
        let label = tr.t("invoice.ecommerce.operator");
        let current = self.draft.ecommerce.operator;
        let shown = current
            .and_then(|id| operators.iter().find(|o| o.0 == id))
            .map_or_else(|| none.clone(), |o| o.1.clone());
        let mut chosen = current;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &label, None);
            ui.add_space(8.0);
            let combo = egui::ComboBox::from_id_salt("invoice-ecommerce-operator")
                .selected_text(shown)
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (id, name) in &operators {
                        if ui.selectable_label(current == Some(*id), name).clicked() {
                            chosen = Some(*id);
                        }
                    }
                    if ui.selectable_label(current.is_none(), &none).clicked() {
                        chosen = None;
                    }
                });
            crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
            if current.is_some() {
                self.draw_ecommerce_section(ui);
            }
        });
        if chosen != current {
            self.set_ecommerce_operator(chosen);
        }
        if current.is_some() && self.draft.ecommerce.section.is_none() {
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::hint(ui, &tr.t("invoice.ecommerce.choose_hint"));
            });
        }
    }

    /// The section list beside the operator.
    fn draw_ecommerce_section(&mut self, ui: &mut Ui) {
        let tr = crate::i18n::current();
        let label = tr.t("invoice.ecommerce.section");
        let current = self.draft.ecommerce.section;
        let shown = current.map_or_else(
            || tr.t("invoice.ecommerce.choose"),
            |s| tr.t(section_key(s)),
        );
        let mut picked: Option<EcommerceSection> = None;
        ui.add_space(12.0);
        sheet::caption(ui, &label, None);
        ui.add_space(8.0);
        let combo = egui::ComboBox::from_id_salt("invoice-ecommerce-section")
            .selected_text(shown)
            .width(320.0)
            .show_ui(ui, |ui| {
                for section in EcommerceSection::ALL {
                    if ui
                        .selectable_label(current == Some(section), tr.t(section_key(section)))
                        .clicked()
                    {
                        picked = Some(section);
                    }
                }
            });
        crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
        if let Some(section) = picked {
            self.set_ecommerce_section(Some(section));
        }
    }
}
