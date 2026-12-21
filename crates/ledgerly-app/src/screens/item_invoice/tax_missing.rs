//! The tax ledgers an invoice needs and the books do not have (round s110).
//!
//! The user makes the tax ledgers: "Create the necessary tax ledgers based on your business
//! transactions", CGST and SGST for a sale inside the state and IGST for one outside it
//! (<https://help.tallysolutions.com/set-up-tax-ledgers-for-gst/>, last updated 2026-09-01, read
//! 2026-12-21). So a new company has none, and nothing here adds one by itself: the invoice names
//! the heads that have no ledger and offers to create just those, and creates them only after a
//! Yes. A ledger that already has the head's name but cannot take the head is named for the user
//! to set right; it is never changed from here.
//!
//! Which heads are missing is the engine's answer ([`ledgerly_api::Api::missing_tax_ledgers`]),
//! asked with the invoice.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Command, MissingTaxLedger};
use ledgerly_model::{Ledger, Masters, ReservedGroup, TaxDetails};

use super::{GstStatus, ItemInvoiceScreen, Notice};
use crate::AppCtx;
use crate::i18n::Tr;
use crate::screens::voucher_entry::{CreateLedgerRequest, created_ledger, new_ledger};
use crate::screens::voucher_sheet as sheet;
use crate::shell::submit::{self, CommandReply};
use crate::ui::button::{ButtonKind, button};
use crate::worker::Ticket;

/// The missing heads of the held answer, and where the offer to create their ledgers stands.
#[derive(Default)]
pub(super) struct MissingTax {
    heads: Vec<MissingTaxLedger>,
    /// Whether "Create these ledgers?" is on screen.
    asking: bool,
    /// Whether the user said Yes and nothing has been sent yet.
    confirmed: bool,
    /// The ledgers on their way to the engine, by name.
    sent: Vec<(String, Ticket<CommandReply>)>,
    /// The ledgers made since the Yes, and why others were not.
    made: Vec<String>,
    failed: Vec<String>,
}

impl MissingTax {
    /// The heads no ledger can take, as the engine's last answer has them.
    pub(super) fn heads(&self) -> &[MissingTaxLedger] {
        &self.heads
    }

    /// Takes the heads of a new answer.
    pub(super) fn set(&mut self, heads: Vec<MissingTaxLedger>) {
        self.heads = heads;
    }

    /// Whether the question is on screen.
    pub(super) fn asking(&self) -> bool {
        self.asking
    }

    /// Whether ledgers are being created.
    fn busy(&self) -> bool {
        self.confirmed || !self.sent.is_empty()
    }

    /// The names a Yes creates: the heads whose name no ledger has yet.
    fn creatable(&self) -> Vec<&str> {
        self.heads
            .iter()
            .filter(|m| m.same_name.is_none())
            .map(|m| m.head.as_str())
            .collect()
    }

    /// What the screen says about the missing ledgers, naming each.
    pub(super) fn text(&self, tr: &Tr, masters: &Masters) -> String {
        let heads: Vec<&str> = self.heads.iter().map(|m| m.head.as_str()).collect();
        let mut parts = vec![tr.tf("invoice.taxmissing.text", &[("heads", &heads.join(", "))])];
        for m in &self.heads {
            if let Some(ledger) = m.same_name.and_then(|id| masters.ledgers.get(&id)) {
                parts.push(tr.tf(
                    "invoice.taxmissing.same_name",
                    &[("ledger", &ledger.name), ("head", &m.head)],
                ));
            }
        }
        parts.join(" ")
    }
}

impl ItemInvoiceScreen {
    /// The tax heads of the invoice as it stands that no ledger of the books can take; empty
    /// until the engine has answered for exactly this invoice.
    #[must_use]
    pub fn missing_tax_ledgers(&self, masters: &Masters) -> &[MissingTaxLedger] {
        match self.gst_status(masters) {
            GstStatus::Unsupported(_) => self.missing_tax.heads(),
            GstStatus::Incomplete(_)
            | GstStatus::NotComputedYet
            | GstStatus::Failed(_)
            | GstStatus::Computed(_) => &[],
        }
    }

    /// Asks whether to create the missing tax ledgers, when there are any this can create.
    pub fn offer_tax_ledgers(&mut self, masters: &Masters) {
        if !self.missing_tax_ledgers(masters).is_empty()
            && !self.missing_tax.creatable().is_empty()
            && !self.missing_tax.busy()
        {
            self.missing_tax.asking = true;
        }
    }

    /// Whether the screen is asking "Create the missing tax ledgers?".
    #[must_use]
    pub fn is_offering_tax_ledgers(&self) -> bool {
        self.missing_tax.asking
    }

    /// Answers the question: `true` creates the ledgers, `false` leaves the books as they are.
    pub fn answer_tax_ledgers(&mut self, create: bool) {
        if !self.missing_tax.asking {
            return;
        }
        self.missing_tax.asking = false;
        self.missing_tax.confirmed = create;
        self.focus_pending = true;
    }

    /// Says why the invoice was not saved; when that is its missing tax ledgers, also asks
    /// whether to create them, so the offer needs no pointer.
    pub(super) fn fail_or_offer(&mut self, masters: &Masters, message: String) {
        let missing = !self.missing_tax_ledgers(masters).is_empty()
            && message == self.missing_tax.text(&crate::i18n::current(), masters);
        self.fail(message);
        if missing {
            self.offer_tax_ledgers(masters);
        }
    }

    /// The missing heads and the button that offers to create their ledgers.
    pub(super) fn draw_missing_tax(&mut self, ui: &mut Ui, masters: &Masters) {
        if self.missing_tax_ledgers(masters).is_empty() {
            return;
        }
        let tr = crate::i18n::current();
        let text = self.missing_tax.text(&tr, masters);
        let names = self.missing_tax.creatable().join(", ");
        let offer = !names.is_empty() && !self.missing_tax.busy();
        let mut pressed = false;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(sheet::PAD);
            if offer {
                let label = tr.tf("invoice.taxmissing.create", &[("heads", &names)]);
                pressed = button(ui, &label, None, ButtonKind::Secondary).clicked();
                ui.add_space(8.0);
            }
            sheet::hint(ui, &text);
        });
        if pressed {
            self.offer_tax_ledgers(masters);
        }
    }

    /// Draws the question while it is asked, and reads its Y, N and Esc.
    pub(super) fn draw_missing_tax_question(&mut self, ui: &Ui, masters: &Masters) {
        if !self.missing_tax.asking {
            return;
        }
        // The invoice changed under the question (a new answer came): there is nothing to ask.
        if self.missing_tax_ledgers(masters).is_empty() {
            self.missing_tax.asking = false;
            return;
        }
        let tr = crate::i18n::current();
        let names = self.missing_tax.creatable().join(", ");
        let answer = crate::ui::ask::ask_as(
            ui,
            &tr.t("invoice.taxmissing.ask"),
            &tr.tf("invoice.taxmissing.ask_body", &[("heads", &names)]),
            Some((&tr.t("invoice.taxmissing.yes"), "Y")),
            Some((&tr.t("invoice.taxmissing.no"), "N")),
            ButtonKind::Primary,
        );
        let (yes, no) = ui.ctx().input_mut(|i| {
            let yes = i.consume_key(Modifiers::NONE, Key::Y);
            let no = i.consume_key(Modifiers::NONE, Key::N)
                || i.consume_key(Modifiers::NONE, Key::Escape);
            (yes, no)
        });
        if answer.no || no {
            self.answer_tax_ledgers(false);
        } else if answer.yes || yes {
            self.answer_tax_ledgers(true);
        }
    }

    /// Sends the ledgers the user said Yes to, one command each, and when all are answered asks
    /// for the tax again.
    pub(super) fn drive_missing_tax(&mut self, ui: &Ui, ctx: &AppCtx) {
        let (Some(worker), Some(books)) = (ctx.api.as_ref(), ctx.books.as_ref()) else {
            return;
        };
        if std::mem::take(&mut self.missing_tax.confirmed) {
            match wanted_ledgers(&books.masters, self.missing_tax.heads()) {
                Some(ledgers) => {
                    for ledger in ledgers {
                        let name = ledger.name.clone();
                        let ticket = submit::send(worker, Command::CreateLedger(ledger));
                        self.missing_tax.sent.push((name, ticket));
                    }
                }
                None => self.fail(crate::i18n::t("invoice.taxmissing.no_group")),
            }
        }
        if self.missing_tax.sent.is_empty() {
            return;
        }
        let mut waiting = Vec::new();
        for (name, mut ticket) in std::mem::take(&mut self.missing_tax.sent) {
            match submit::settle(&mut ticket).map(created_ledger) {
                None => waiting.push((name, ticket)),
                Some(Ok(_)) => self.missing_tax.made.push(name),
                Some(Err(why)) => self.missing_tax.failed.push(format!("{name}: {why}")),
            }
        }
        self.missing_tax.sent = waiting;
        if self.missing_tax.sent.is_empty() {
            self.tax_ledgers_made();
        }
        crate::ui::skeleton::poll_repaint(ui.ctx());
    }

    /// Every ledger asked for is answered: says what was made, and drops the held answer so the
    /// engine is asked again with the new ledgers.
    fn tax_ledgers_made(&mut self) {
        let made = std::mem::take(&mut self.missing_tax.made);
        let failed = std::mem::take(&mut self.missing_tax.failed);
        let tr = crate::i18n::current();
        self.notice = Some(if failed.is_empty() {
            Notice::Info(tr.tf("invoice.taxmissing.made", &[("names", &made.join(", "))]))
        } else {
            Notice::Error(tr.tf(
                "invoice.taxmissing.failed",
                &[("reasons", &failed.join("; "))],
            ))
        });
        self.answer = None;
        self.requested = None;
        self.missing_tax.set(Vec::new());
    }
}

/// The ledgers for the `heads` whose name is free: named by the head, under Duties & Taxes, with
/// the head as type of tax and no fixed rate, as the ledger form makes them. `None` when the books
/// have no Duties & Taxes group.
fn wanted_ledgers(masters: &Masters, heads: &[MissingTaxLedger]) -> Option<Vec<Ledger>> {
    let group = masters
        .groups
        .values()
        .find(|g| g.reserved == Some(ReservedGroup::DutiesAndTaxes))?
        .id;
    let ledgers = heads
        .iter()
        .filter(|m| m.same_name.is_none())
        .map(|m| Ledger {
            tax: Some(TaxDetails {
                kind: m.kind,
                rate_percent: None,
            }),
            ..new_ledger(&CreateLedgerRequest {
                name: m.head.clone(),
                group,
            })
        })
        .collect();
    Some(ledgers)
}
