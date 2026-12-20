//! The tax ledger of a head that several ledgers fit (round s77, mock `sales-invoice.tax-ledgers`).
//!
//! Many companies keep an input and an output ledger for each head. The product the app follows
//! has the user select the tax ledgers on each sales and purchase voucher ("Select the CGST and
//! SGST ledgers", <https://help.tallysolutions.com/tally-prime/gst-regular-sales/gst-sales-tally/>,
//! read 2026-12-20); it says nothing of filling them in or remembering them, and nothing of
//! input or output. So the invoice shows a field for a head (and its rates) only when the engine
//! says several ledgers fit, lists the candidates the engine gave, and cannot be saved until each
//! is chosen: while one is open the engine's answer is `Unsupported`, which `saveable` refuses.
//!
//! The screen decides nothing: the questions, the candidates and whether a choice still fits come
//! from [`ledgerly_api::Api::tax_ledger_questions`], asked with the invoice, so a change of party,
//! date or lines asks again and a choice that is no longer a candidate is not carried.

use egui::Ui;
use ledgerly_api::TaxLedgerQuestion;
use ledgerly_core::{Decimal, LedgerId};
use ledgerly_model::Masters;

use super::ItemInvoiceScreen;
use crate::screens::voucher_sheet as sheet;

/// The rates of a question as the screen words them: `9%`, or `2.5%, 9%`.
fn rates_text(rates: &[Decimal]) -> String {
    let each: Vec<String> = rates.iter().map(|r| r.normalize().to_string()).collect();
    format!("{}%", each.join(", "))
}

impl ItemInvoiceScreen {
    /// A choice of ledger under the head for each head and rate that several tax ledgers fit.
    pub(super) fn draw_tax_ledgers(&mut self, ui: &mut Ui, masters: &Masters) {
        let questions: Vec<TaxLedgerQuestion> = self.tax_ledger_questions(masters).to_vec();
        if questions.is_empty() {
            return;
        }
        let tr = crate::i18n::current();
        let mut picked: Vec<(usize, LedgerId)> = Vec::new();
        for (at, q) in questions.iter().enumerate() {
            let rates = rates_text(&q.rates);
            let label = tr.tf(
                "invoice.taxledger.label",
                &[("head", &q.head), ("rates", &rates)],
            );
            let shown = q
                .candidates
                .iter()
                .find(|c| Some(c.id) == q.chosen)
                .map_or_else(|| tr.t("invoice.taxledger.choose"), |c| c.name.clone());
            let hint = if q.chosen.is_some() {
                tr.t("invoice.taxledger.chosen")
            } else {
                tr.tf(
                    "invoice.taxledger.hint",
                    &[
                        ("count", &q.candidates.len().to_string()),
                        ("head", &q.head),
                    ],
                )
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::caption(ui, &label, None);
                ui.add_space(8.0);
                let combo = egui::ComboBox::from_id_salt(("invoice-tax-ledger", at))
                    .selected_text(shown)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for c in &q.candidates {
                            if ui
                                .selectable_label(q.chosen == Some(c.id), &c.name)
                                .clicked()
                            {
                                picked.push((at, c.id));
                            }
                        }
                    });
                crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
                ui.add_space(8.0);
                sheet::hint(ui, &hint);
            });
        }
        for (at, ledger) in picked {
            if let Some(q) = questions.get(at) {
                self.choose_tax_ledger(q, Some(ledger));
            }
        }
    }
}
