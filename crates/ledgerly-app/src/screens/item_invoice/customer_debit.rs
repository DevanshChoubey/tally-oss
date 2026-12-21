//! A debit note raised on a customer's invoice (round s105, mock `debit-note.customer`).
//!
//! A seller raises a debit note when the taxable value or the tax of an invoice was too low
//! (CGST Act s.34(3), <https://cbic-gst.gov.in/hindi/CGST-bill-e.html>, read 2026-12-20). The
//! product records it with the debit note voucher, the original invoice's number and date, no
//! quantity and no rate, and the party debited
//! (<https://help.tallysolutions.com/debit-note-post-sales-price-hike/>, read 2026-12-20).
//!
//! The same voucher type also holds a purchase return, so the user says which it is: Alt+U on a
//! debit note sets "Raised on a customer's invoice", and that stated fact, never the party, makes
//! the note an outward document. Set, the sheet is captioned as a note on a sale (sales ledger,
//! "Against sales invoice", the place of supply from the customer) and the engine taxes it as a
//! supply by the company. A quantity on it is refused when it is saved: a price rise moves no
//! stock.

use egui::Ui;
use ledgerly_model::Masters;

use super::{InvoiceDraft, InvoiceKind, ItemInvoiceScreen};
use crate::i18n::Tr;
use crate::screen::KeyHint;
use crate::screens::voucher_sheet as sheet;

/// Whether an invoice of `kind` can state the fact: a debit note of a company with GST.
fn takes_fact(kind: InvoiceKind, gst_enabled: bool) -> bool {
    match kind {
        InvoiceKind::DebitNote => gst_enabled,
        InvoiceKind::Sales | InvoiceKind::Purchase | InvoiceKind::CreditNote => false,
    }
}

impl InvoiceDraft {
    /// Whether the note is stated to be raised on a customer's invoice.
    #[must_use]
    pub fn customer_debit(&self) -> bool {
        takes_fact(self.kind, self.gst_enabled) && self.customer_debit_note
    }

    /// The kind whose words the sheet uses: a debit note raised on a customer reads as a note on
    /// a sale, so it takes a credit note's captions, ledgers and place of supply.
    #[must_use]
    pub(super) fn caption_kind(&self) -> InvoiceKind {
        if self.customer_debit() {
            InvoiceKind::CreditNote
        } else {
            self.kind
        }
    }
}

impl ItemInvoiceScreen {
    /// Whether the note is stated to be raised on a customer's invoice.
    #[must_use]
    pub fn customer_debit_note(&self) -> bool {
        self.draft.customer_debit()
    }

    /// States, or takes back, that the note is raised on a customer's invoice (a debit note of a
    /// company with GST only).
    pub fn set_customer_debit_note(&mut self, on: bool) {
        if takes_fact(self.draft.kind, self.draft.gst_enabled) {
            self.draft.customer_debit_note = on;
        }
    }

    /// The key hints of a credit or debit note: a debit note raised on a customer adds Alt+U
    /// (mock `debit-note.customer`).
    pub(super) fn note_keys(&self, tr: &Tr) -> Vec<KeyHint> {
        let mut hints = vec![
            KeyHint::new("Enter", tr.lit("Next field")),
            KeyHint::new("Alt+C", tr.lit("Create master")),
        ];
        if self.draft.customer_debit() {
            hints.push(KeyHint::new("Alt+U", tr.t("invoice.customer_debit.label")));
        }
        hints.extend(self.mark_hints(tr));
        hints.push(KeyHint::new("Ctrl+A", tr.lit("Save")));
        hints.push(KeyHint::new("Esc", tr.lit("Back")));
        hints
    }

    /// Alt+U: the opposite of what the note says now.
    ///
    /// The place of supply and the tax ledgers were chosen for the other kind of note, so they are
    /// asked again: a customer's state fills the place of a note on a customer, and a return has
    /// the place its goods were delivered at typed in.
    pub(super) fn toggle_customer_debit_note(&mut self, masters: &Masters) {
        let now = self.draft.customer_debit();
        self.set_customer_debit_note(!now);
        if self.draft.customer_debit() == now {
            return;
        }
        self.draft.place_text.clear();
        self.filled_place = None;
        self.tax_picks = ledgerly_api::TaxLedgerPicks::default();
        self.fill_place(masters);
    }

    /// The row under the head of a debit note: whether it is raised on a customer's invoice.
    pub(super) fn draw_customer_debit(&mut self, ui: &mut Ui, masters: &Masters) {
        if !takes_fact(self.draft.kind, self.draft.gst_enabled) {
            return;
        }
        let tr = crate::i18n::current();
        let on = self.draft.customer_debit();
        let label = tr.t("invoice.customer_debit.label");
        let mut ticked = on;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            sheet::caption(ui, &label, Some("Alt+U"));
            ui.add_space(8.0);
            let state = if on {
                tr.t("invoice.customer_debit.on")
            } else {
                tr.t("invoice.customer_debit.off")
            };
            let response = ui.checkbox(&mut ticked, state);
            crate::ui::a11y::name(ui, &response, egui::Role::CheckBox, &label);
        });
        if ticked != on {
            self.toggle_customer_debit_note(masters);
        }
        if on {
            ui.horizontal(|ui| {
                ui.add_space(sheet::PAD);
                sheet::hint(ui, &tr.t("invoice.customer_debit.hint"));
            });
        }
    }
}
