//! Insert, add and duplicate a voucher from a list (round s102).
//!
//! Alt+I on a voucher in a list opens this screen for a voucher that takes the selected one's
//! place; saving it asks the engine what the insertion would do ([`ledgerly_api::Api::insertion_preview`]):
//! if other vouchers would change number, the screen says how many, the first and the last change,
//! and asks. Enter inserts ([`ledgerly_api::Api::insert_voucher`], which checks the numbers are still
//! the ones asked about), Esc keeps editing, and nothing is written before Enter. A refusal names the
//! voucher that stops the insertion and writes nothing.
//!
//! Alt+2 opens a copy of the voucher ([`ledgerly_api::duplicate_of`]) and Alt+A a new voucher on the
//! selected voucher's day; both are saved like any new voucher.
//! The product's pages are <https://help.tallysolutions.com/day-book-tally/> and
//! <https://help.tallysolutions.com/use-voucher-numbering-methods/> (read 2026-12-20).

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Api, InsertionPreview};
use ledgerly_core::{FinancialYear, Outcome, VoucherId};
use ledgerly_model::{Books, Voucher};

use super::alter::DraftSource;
use super::state::{Notice, OpenError, VoucherEntryScreen};
use crate::AppCtx;
use crate::i18n::Tr;
use crate::shell::submit::{self, CommandReply};
use crate::worker::{ApiWorker, Poll, Ticket};

/// What the engine said about an insertion that is not written yet.
pub(super) enum PreviewReply {
    /// The voucher as the engine would post it (its tax at source worked out), and what the
    /// insertion would change.
    Ready(Box<Voucher>, InsertionPreview),
    /// The engine refuses, for this reason; nothing was written.
    Refused(String),
    /// The books could not be read, for this reason.
    Failed(String),
}

/// An insertion in progress: where it goes and how far the save has come.
pub(super) struct Insertion {
    /// The saved voucher the new one stands before.
    before: VoucherId,
    /// The engine is working out what the insertion would change.
    previewing: Option<Ticket<PreviewReply>>,
    /// The question: the voucher, and the changes the user is asked to accept.
    asking: Option<(Voucher, InsertionPreview)>,
    /// Accepted: to be sent to the engine.
    go: Option<(Voucher, InsertionPreview)>,
    /// The engine took the insertion; the screen closes.
    pub(super) done: bool,
}

/// Works out the insertion of `voucher` before `before` on the worker, writing nothing.
fn preview_job(api: &mut Api, voucher: Voucher, before: VoucherId) -> PreviewReply {
    let worked = match api.apply_tax_at_source(voucher) {
        Ok(Outcome::Value(v)) => v,
        Ok(Outcome::Unsupported(u)) => return PreviewReply::Refused(u.reason),
        Err(e) => return PreviewReply::Failed(e.to_string()),
    };
    match api.insertion_preview(worked.clone(), before) {
        Ok(Outcome::Value(preview)) => PreviewReply::Ready(Box::new(worked), preview),
        Ok(Outcome::Unsupported(u)) => PreviewReply::Refused(u.reason),
        Err(e) => PreviewReply::Failed(e.to_string()),
    }
}

/// Inserts `voucher` on the worker, once the user accepted `asked`.
fn insert_job(
    api: &mut Api,
    voucher: Voucher,
    before: VoucherId,
    asked: &InsertionPreview,
) -> CommandReply {
    match api.insert_voucher(voucher, before, Some(asked)) {
        Ok(Outcome::Value(result)) => {
            if result.receipt.is_some() {
                submit::note_changed();
            }
            if let Some(posted) = &result.posted {
                submit::note_saved(api, posted.id);
            }
            CommandReply::Booked(Box::new(result))
        }
        Ok(Outcome::Unsupported(u)) => CommandReply::Unsupported(u),
        Err(e) => CommandReply::Failed(e.to_string()),
    }
}

impl VoucherEntryScreen {
    /// Opens the entry screen for a voucher that stands before saved voucher `before` (Alt+I):
    /// its type and date are the saved voucher's.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher or its type is missing, or the type is inactive.
    pub fn insert_before(
        books: &Books,
        before: VoucherId,
        fy: FinancialYear,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&before)
            .ok_or(OpenError::UnknownVoucher(before))?;
        let mut screen = match Self::open(books, stored.type_id, fy, stored.date)? {
            Outcome::Value(screen) => screen,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        screen.insertion = Some(Box::new(Insertion {
            before,
            previewing: None,
            asking: None,
            go: None,
            done: false,
        }));
        Ok(Outcome::Value(screen))
    }

    /// Opens the entry screen on `copy`, the voucher [`ledgerly_api::duplicate_of`] made (Alt+2).
    /// It is saved as a new voucher and takes the next number of its type on its date.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher's type is missing or inactive.
    pub fn duplicate(
        books: &Books,
        copy: &Voucher,
        fy: FinancialYear,
    ) -> Result<Outcome<Self>, OpenError> {
        let mut screen = match Self::open(books, copy.type_id, fy, copy.date)? {
            Outcome::Value(screen) => screen,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        match super::alterable(copy, screen.draft.kind, books, DraftSource::Stored) {
            Outcome::Value(draft) => screen.draft = draft,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        Ok(Outcome::Value(screen))
    }

    /// Whether an insertion is being checked or asked about: the sheet takes no keys then.
    pub(super) fn insertion_busy(&self) -> bool {
        self.insertion
            .as_ref()
            .is_some_and(|i| i.previewing.is_some() || i.asking.is_some() || i.go.is_some())
    }

    /// Whether the insertion question is on screen.
    pub(super) fn insertion_asking(&self) -> bool {
        self.insertion.as_ref().is_some_and(|i| i.asking.is_some())
    }

    /// The question's words, for tests and captures: what the user is asked to accept.
    #[must_use]
    pub fn insertion_question(&self) -> Option<String> {
        let (_, preview) = self.insertion.as_ref()?.asking.as_ref()?;
        Some(question_body(&self.tr, preview))
    }

    /// Sends the voucher the user saved to be checked, for an insertion.
    pub(super) fn start_insertion(&mut self, worker: &ApiWorker, voucher: Voucher) {
        let Some(insertion) = self.insertion.as_mut() else {
            return;
        };
        let before = insertion.before;
        insertion.previewing = Some(worker.run(move |api| preview_job(api, voucher, before)));
        self.notice = Some(Notice::Info(self.tr.t("voucher.insert.checking")));
    }

    /// Sends the insertion the user accepted, if there is one. `true` when it went out.
    pub(super) fn send_accepted_insertion(&mut self, ctx: &AppCtx) -> bool {
        let Some(worker) = ctx.api.as_ref() else {
            return false;
        };
        let Some(insertion) = self.insertion.as_mut() else {
            return false;
        };
        let Some((voucher, asked)) = insertion.go.take() else {
            return false;
        };
        let before = insertion.before;
        self.posting = Some(worker.run(move |api| insert_job(api, voucher, before, &asked)));
        self.notice = Some(Notice::Info(self.tr.t("voucher.saving")));
        true
    }

    /// Takes the engine's answer about the insertion, if it has come, and acts on it: no other
    /// voucher changes number, so it goes ahead; some do, so the question is asked; or it is
    /// refused, and the voucher stays on screen.
    pub(super) fn wait_for_insertion_preview(&mut self, ui: &Ui) {
        let Some(ticket) = self.insertion.as_mut().and_then(|i| i.previewing.as_mut()) else {
            return;
        };
        let reply = match ticket.poll() {
            Poll::Pending | Poll::Taken => {
                crate::ui::skeleton::poll_repaint(ui.ctx());
                return;
            }
            Poll::Ready(reply) => reply,
            Poll::Lost => PreviewReply::Failed(self.tr.t("voucher.insert.lost")),
        };
        let Some(insertion) = self.insertion.as_mut() else {
            return;
        };
        insertion.previewing = None;
        match reply {
            PreviewReply::Ready(voucher, preview) if preview.moved == 0 => {
                insertion.go = Some((*voucher, preview));
            }
            PreviewReply::Ready(voucher, preview) => {
                insertion.asking = Some((*voucher, preview));
                self.notice = None;
            }
            PreviewReply::Refused(why) | PreviewReply::Failed(why) => self.save_failed(&why),
        }
        ui.ctx().request_repaint();
    }

    /// The insertion question, over the sheet: Enter inserts, Esc keeps editing.
    pub(super) fn draw_insertion_question(&mut self, ui: &Ui, tr: &Tr) {
        let Some(insertion) = self.insertion.as_mut() else {
            return;
        };
        let Some((_, preview)) = insertion.asking.as_ref() else {
            return;
        };
        let body = question_body(tr, preview);
        let (enter, escape) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let answer = crate::ui::ask::ask(
            ui,
            &tr.t("voucher.insert.ask_title"),
            &body,
            Some((&tr.t("voucher.insert.ask_yes"), "Enter")),
            Some((&tr.t("voucher.insert.ask_no"), "Esc")),
        );
        if answer.yes || enter {
            insertion.go = insertion.asking.take();
        } else if answer.no || escape {
            insertion.asking = None;
        }
    }
}

/// What the question says: the number the voucher takes and the vouchers whose number changes.
fn question_body(tr: &Tr, preview: &InsertionPreview) -> String {
    let moved = preview.moved.to_string();
    let (first_old, first_new) = changed(preview.first.as_ref());
    let (last_old, last_new) = changed(preview.last.as_ref());
    tr.tf(
        "voucher.insert.ask_body",
        &[
            ("number", &preview.number),
            ("count", &moved),
            ("first_old", &first_old),
            ("first_new", &first_new),
            ("last_old", &last_old),
            ("last_new", &last_new),
        ],
    )
}

/// One change as (old number, new number); empty when there is none.
fn changed(pair: Option<&(String, String)>) -> (String, String) {
    match pair {
        Some((old, new)) => (old.clone(), new.clone()),
        None => (String::new(), String::new()),
    }
}
