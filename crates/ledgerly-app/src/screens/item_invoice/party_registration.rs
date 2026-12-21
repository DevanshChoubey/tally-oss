//! A party whose GST registration is not set (round s110).
//!
//! A ledger with no party details says nothing of the party's registration: that is not the same
//! as an unregistered one, and the GST returns hold its vouchers back until it is set. The product
//! the app follows has the user choose it on the ledger: "Select the Registration Type : for
//! example, Composite, Regular, Unregistered"
//! (<https://help.tallysolutions.com/india-gst-creating-party-ledgers-for-gst-tally/>, read
//! 2026-12-21). So the invoice says that it is not set, and Ctrl+Enter or the button opens the
//! ledger over the invoice: "To alter a master during voucher entry", Ctrl+Enter
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-21). Nothing
//! is chosen for the user, and the invoice can still be saved.

use egui::{Event, Key, Modifiers, Ui};
use ledgerly_core::LedgerId;
use ledgerly_model::Masters;

use super::{Field, ItemInvoiceScreen};
use crate::Screen;
use crate::screens::masters::MastersScreen;
use crate::screens::voucher_entry::is_cash_or_bank;
use crate::screens::voucher_sheet as sheet;
use crate::ui::button::{ButtonKind, button};

/// Whether `party` is a ledger that says nothing of its GST registration. Cash or a bank as the
/// party is a sale over the counter: it has no registration to set.
pub(super) fn registration_unset(masters: &Masters, party: LedgerId) -> bool {
    masters
        .ledgers
        .get(&party)
        .is_some_and(|l| l.party.is_none() && !is_cash_or_bank(masters, l))
}

impl ItemInvoiceScreen {
    /// The party of a GST invoice whose registration is not set, if that is so.
    #[must_use]
    pub fn party_without_registration(&self, masters: &Masters) -> Option<LedgerId> {
        self.draft
            .party
            .filter(|party| self.draft.gst_enabled && registration_unset(masters, *party))
    }

    /// Ctrl+Enter with the keyboard on the party, or anywhere while the invoice says that the
    /// party's registration is not set: the party's ledger is wanted.
    pub(super) fn read_party_key(&mut self, ui: &Ui, masters: &Masters) {
        if self.draft.party.is_none()
            || (self.focus != Field::Party && self.party_without_registration(masters).is_none())
        {
            return;
        }
        let pressed = ui.ctx().input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|e| {
                !matches!(
                    e,
                    Event::Key { key: Key::Enter, modifiers, pressed: true, repeat: false, .. }
                        if modifiers.matches_exact(Modifiers::COMMAND)
                )
            });
            i.events.len() != before
        });
        self.party_wanted |= pressed;
    }

    /// The line that says the registration is not set, with the button that opens the ledger.
    pub(super) fn draw_party_registration(&mut self, ui: &mut Ui, masters: &Masters) {
        let Some(ledger) = self
            .party_without_registration(masters)
            .and_then(|id| masters.ledgers.get(&id))
        else {
            return;
        };
        let tr = crate::i18n::current();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            let label = tr.t("invoice.registration.set");
            self.party_wanted |=
                button(ui, &label, Some("Ctrl+Enter"), ButtonKind::Secondary).clicked();
            ui.add_space(8.0);
            sheet::hint(
                ui,
                &tr.tf("invoice.registration.unset", &[("party", &ledger.name)]),
            );
        });
    }

    /// The party's ledger to open over the invoice, when it was asked for. The tax is asked for
    /// again afterwards: it depends on the registration set there.
    pub(super) fn take_party_form(&mut self) -> Option<Box<dyn Screen>> {
        if !std::mem::take(&mut self.party_wanted) {
            return None;
        }
        let party = self.draft.party?;
        self.answer = None;
        self.requested = None;
        self.computing = None;
        self.focus_pending = true;
        Some(Box::new(MastersScreen::altering_ledger(party)))
    }
}
