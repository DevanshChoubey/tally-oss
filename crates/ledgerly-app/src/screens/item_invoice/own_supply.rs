//! A sales invoice to another GSTIN of the company (round s111): what its value rests on.
//!
//! Such an invoice is a supply between distinct persons (CGST Act s.25(4), Schedule I para 2), and
//! rule 28 of the CGST Rules says how it is valued; the sources are in
//! `ledgerly_gst::own_supply`, through the API. The books cannot tell which part of the rule the
//! typed value rests on, so the row asks, and the engine refuses the invoice until it is said. The
//! row is shown only when the party holds another GSTIN of the company, so every other invoice
//! looks as before.

use egui::Ui;
use ledgerly_api::{RULE_28_KEY, Rule28Value};
use ledgerly_model::Masters;

use super::{InvoiceDraft, InvoiceKind, ItemInvoiceScreen};
use crate::screens::voucher_sheet as sheet;

/// The words of an answer as the list shows them.
fn value_key(value: Rule28Value) -> &'static str {
    match value {
        Rule28Value::FullCredit => "invoice.own_supply.full_credit",
        Rule28Value::OpenMarket => "invoice.own_supply.open_market",
        Rule28Value::LikeKind => "invoice.own_supply.like_kind",
        Rule28Value::NinetyPercent => "invoice.own_supply.ninety_percent",
        Rule28Value::Cost => "invoice.own_supply.cost",
        Rule28Value::Residual => "invoice.own_supply.residual",
    }
}

impl InvoiceDraft {
    /// Whether the invoice is a sale to another GSTIN of the company.
    fn is_own_supply(&self, masters: &Masters) -> bool {
        let sales = match self.kind {
            InvoiceKind::Sales => true,
            InvoiceKind::Purchase | InvoiceKind::CreditNote | InvoiceKind::DebitNote => false,
        };
        let party = self
            .party
            .and_then(|id| masters.ledgers.get(&id))
            .and_then(|l| l.party.as_ref())
            .and_then(|p| p.gstin.as_ref());
        sales
            && party.is_some_and(|g| {
                self.registration.holds(g) && self.registration.chosen() != Some(g)
            })
    }

    /// The field the saved invoice keeps of the answer: none unless it is such an invoice, so an
    /// answer left over from another party is not saved.
    pub(super) fn own_supply_field(&self, masters: &Masters) -> Option<(String, String)> {
        let value = self.own_supply.filter(|_| self.is_own_supply(masters))?;
        Some((RULE_28_KEY.to_owned(), value.mark().to_owned()))
    }
}

impl ItemInvoiceScreen {
    /// What the value of an invoice to another GSTIN of the company rests on, as chosen.
    #[must_use]
    pub fn own_supply_value(&self) -> Option<Rule28Value> {
        self.draft.own_supply
    }

    /// Chooses what the value of an invoice to another GSTIN of the company rests on.
    pub fn set_own_supply_value(&mut self, value: Option<Rule28Value>) {
        self.draft.own_supply = value;
    }

    /// The row under the GSTIN: the ground of the value, and why it is asked while none is chosen.
    pub(super) fn draw_own_supply(&mut self, ui: &mut Ui, masters: &Masters) {
        if !self.draft.is_own_supply(masters) {
            return;
        }
        let tr = crate::i18n::current();
        let label = tr.t("invoice.own_supply.label");
        let current = self.draft.own_supply;
        let shown =
            current.map_or_else(|| tr.t("invoice.own_supply.choose"), |v| tr.t(value_key(v)));
        let mut picked = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &label, None);
            ui.add_space(8.0);
            let combo = egui::ComboBox::from_id_salt("invoice-own-supply")
                .selected_text(shown)
                .width(420.0)
                .show_ui(ui, |ui| {
                    for value in Rule28Value::ALL {
                        let on = current == Some(value);
                        if ui.selectable_label(on, tr.t(value_key(value))).clicked() {
                            picked = Some(value);
                        }
                    }
                });
            crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
        });
        if picked.is_some() {
            self.draft.own_supply = picked;
        }
        if self.draft.own_supply.is_none() {
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::hint(ui, &tr.t("invoice.own_supply.hint"));
            });
        }
    }
}
