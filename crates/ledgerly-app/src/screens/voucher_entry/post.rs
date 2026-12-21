//! Background work: posting a voucher and creating ledgers through the worker.

use egui::Ui;
use ledgerly_api::{Command, CreatedId};
use ledgerly_core::{LedgerId, Paise, SignedAmount};
use ledgerly_model::Ledger;

use super::state::{CreateLedgerRequest, Notice, VoucherEntryScreen};
use crate::AppCtx;
use crate::shell::submit::{self, CommandReply};

impl VoucherEntryScreen {
    /// Sends the voucher the user asked to save to the worker. Without a worker nothing can be
    /// posted, and the screen says so.
    pub(super) fn send_saves(&mut self, ctx: &AppCtx) {
        // Without a worker the host takes the request itself, so it stays in the outbox.
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if self.send_accepted_insertion(ctx) {
            return;
        }
        if let Some(voucher) = self.take_save_request() {
            if self.insertion.is_some() {
                self.start_insertion(worker, voucher);
                return;
            }
            if self.alteration.is_some() {
                self.posting = Some(submit::send_alteration_from(
                    worker,
                    Vec::new(),
                    voucher,
                    self.extras.gate.stand(),
                ));
                self.notice = Some(Notice::Info(self.tr.t("voucher.saving")));
                return;
            }
            let shown = self.extras.number_shown(&voucher);
            self.posting = Some(submit::send_voucher_from(
                worker,
                Vec::new(),
                voucher,
                shown,
                self.extras.gate.stand(),
            ));
            self.notice = Some(Notice::Info(self.tr.t("voucher.saving")));
        }
    }

    /// Polls the post in progress; the notice "Saving..." stays up until the worker answers.
    pub(super) fn wait_for_post(&mut self, ui: &Ui) {
        self.wait_for_insertion_preview(ui);
        let Some(ticket) = self.posting.as_mut() else {
            return;
        };
        if let Some(reply) = submit::settle(ticket) {
            self.posting = None;
            self.finish_post(reply);
        } else {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Shows the engine's answer. A booked voucher starts a fresh one; anything else keeps the
    /// draft and says why nothing was saved.
    pub(super) fn finish_post(&mut self, reply: CommandReply) {
        match reply {
            CommandReply::Booked(_) if self.alteration.is_some() => {
                if let Some(a) = self.alteration.as_mut() {
                    a.saved = true;
                }
            }
            CommandReply::Booked(_) if self.insertion.is_some() => {
                if let Some(insertion) = self.insertion.as_mut() {
                    insertion.done = true;
                }
            }
            CommandReply::Unsupported(u) if self.insertion.is_some() => {
                self.save_failed(&u.reason);
            }
            CommandReply::Booked(result) => {
                self.entry_print.remember(result.posted);
                self.confirm_saved();
                self.forex_class.saved();
            }
            CommandReply::Unsupported(u) => {
                self.save_failed(&format!("not supported yet: {} ({})", u.what, u.reason));
            }
            CommandReply::Failed(reason) => {
                // The number may be taken: the screen asks for the next one again.
                self.extras.forget_number();
                self.save_failed(&reason);
            }
        }
    }

    /// Inline ledger creation (Alt+C): queues each request the user confirmed and sends the oldest
    /// to the worker when none is running. The ledger goes out with id 0; the API assigns the real
    /// id and reports it in `CommandResult::created`.
    pub(super) fn send_ledger_creates(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        let requests = self.take_master_requests();
        self.create_queue.extend(requests);
        if self.creating.is_some() {
            return;
        }
        if let Some(request) = self.create_queue.pop_front() {
            let ticket = submit::send(worker, Command::CreateLedger(new_ledger(&request)));
            self.creating = Some((request.name, ticket));
        }
    }

    /// Takes the answer of the ledger create in progress, if it has come. A created ledger fills
    /// the lines waiting for it; a refusal clears them and says why.
    pub(super) fn poll_ledger_create(&mut self, ui: &Ui) {
        let Some((name, ticket)) = self.creating.as_mut() else {
            return;
        };
        let Some(reply) = submit::settle(ticket) else {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            return;
        };
        let name = std::mem::take(name);
        self.creating = None;
        match created_ledger(reply) {
            Ok(id) => self.resolve_created_ledger(&name, id),
            Err(why) => self.reject_created_ledger(&name, &why),
        }
        ui.ctx().request_repaint();
    }
}

/// The ledger an Alt+C request sends to the worker: the name and group the user gave, nothing
/// else set. It goes out with id 0; the API assigns the real id and reports it in
/// `CommandResult::created`.
pub(crate) fn new_ledger(request: &CreateLedgerRequest) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: request.name.clone(),
        aliases: Vec::new(),
        group: Some(request.group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

/// The id of the ledger the worker created, or why there is none.
pub(crate) fn created_ledger(reply: CommandReply) -> Result<LedgerId, String> {
    match reply {
        CommandReply::Booked(result) => match result.created {
            Some(CreatedId::Ledger(id)) => Ok(id),
            Some(
                other @ (CreatedId::Group(_)
                | CreatedId::Unit(_)
                | CreatedId::StockGroup(_)
                | CreatedId::StockItem(_)
                | CreatedId::Godown(_)
                | CreatedId::Batch(_)
                | CreatedId::CostCategory(_)
                | CreatedId::CostCentre(_)
                | CreatedId::Currency(_)),
            ) => Err(format!(
                "the engine reported a different master ({other:?})"
            )),
            None => Err("the engine did not report the new ledger".to_owned()),
        },
        CommandReply::Unsupported(u) => {
            Err(format!("not supported yet: {} ({})", u.what, u.reason))
        }
        CommandReply::Failed(reason) => Err(reason),
    }
}
