//! Cancelling (Alt+X) and deleting (Alt+D) a saved voucher, from the voucher or from a report's
//! row (UX review F-08).
//!
//! The product's keys are Alt+X "To cancel a voucher" and Alt+D "To delete a voucher/master"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05), in the
//! day book and in other reports: a cancelled voucher keeps its number and loses its amounts
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05). It asks before it deletes
//! ("Press Alt+D and press Enter to confirm" on the ledger page); its pages give no words for the
//! question, so these are ours. The shell asks, so every screen with a voucher under the cursor
//! asks the same way, and the engine decides: what it refuses is said with its reason, with no
//! way to confirm.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Command, SavedVoucher, VoucherAction};
use ledgerly_core::{Outcome, VoucherId};

use super::Shell;
use super::stack::ScreenStack;
use super::submit::{self, VoucherNote};
use super::voucher_note::voucher_words;
use crate::i18n::Tr;
use crate::keymap::Action;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::ui::ask::{Answer, ask};

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Alt+X.
    Cancel,
    /// Alt+D.
    Delete,
}

/// How far the question has come.
#[derive(Debug)]
enum Step {
    /// The engine is reading the voucher.
    Reading(Latest<Result<SavedVoucher, String>>),
    /// The engine would take it: confirm or keep.
    Asking(Box<SavedVoucher>),
    /// Confirmed; the engine is doing it.
    Doing(Box<SavedVoucher>, Latest<Result<(), String>>),
    /// It was not done, and why.
    Refused(String),
}

/// The open question about one voucher.
#[derive(Debug)]
pub(super) struct VoucherQuestion {
    id: VoucherId,
    change: Change,
    step: Step,
}

/// The engine's reason as a sentence: a capital first and a full stop last.
fn sentence(why: &str) -> String {
    let mut chars = why.chars();
    let mut out: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    out.push_str(chars.as_str());
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}

impl VoucherQuestion {
    /// The question's heading.
    fn heading(&self, tr: &Tr) -> String {
        tr.t(match self.change {
            Change::Cancel => "voucher.ask.cancel_title",
            Change::Delete => "voucher.ask.delete_title",
        })
    }

    /// The words under the heading: the voucher and what will happen to it, or why not.
    fn body(&self, tr: &Tr) -> String {
        match &self.step {
            Step::Reading(_) => tr.t("voucher.ask.reading"),
            Step::Asking(v) | Step::Doing(v, _) => tr.tf(
                match self.change {
                    Change::Cancel => "voucher.ask.cancel_body",
                    Change::Delete => "voucher.ask.delete_body",
                },
                &[("voucher", &voucher_words(v))],
            ),
            Step::Refused(why) => why.clone(),
        }
    }

    /// The label of the button that does it.
    fn yes_label(&self, tr: &Tr) -> String {
        tr.t(match self.change {
            Change::Cancel => "voucher.ask.cancel_yes",
            Change::Delete => "voucher.ask.delete_yes",
        })
    }

    /// The dialog over the window, and the buttons pressed in it: confirm and keep, or only Close
    /// when there is nothing to confirm.
    fn draw(&self, ui: &Ui, tr: &Tr) -> Answer {
        let (yes, no) = match self.step {
            Step::Asking(_) => (Some(self.yes_label(tr)), Some(tr.t("voucher.ask.keep"))),
            Step::Reading(_) | Step::Refused(_) => (None, Some(tr.lit("Close"))),
            Step::Doing(..) => (None, None),
        };
        ask(
            ui,
            &self.heading(tr),
            &self.body(tr),
            yes.as_deref().map(|l| (l, "Enter")),
            no.as_deref().map(|l| (l, "Esc")),
        )
    }

    /// Takes the engine's answers. Returns the finished change's notice.
    fn tick(&mut self) -> Option<VoucherNote> {
        let lost = || crate::i18n::lit("Not saved: the engine did not answer.");
        match &mut self.step {
            Step::Reading(call) => {
                self.step = match call.poll()? {
                    Done::Ready(Ok(v)) => {
                        let action = match self.change {
                            Change::Cancel => &v.cancel,
                            Change::Delete => &v.delete,
                        };
                        match action {
                            VoucherAction::Allowed => Step::Asking(Box::new(v)),
                            VoucherAction::Refused(why) => Step::Refused(sentence(why)),
                        }
                    }
                    Done::Ready(Err(why)) => Step::Refused(why),
                    Done::Lost => Step::Refused(lost()),
                };
                None
            }
            Step::Doing(v, call) => match call.poll()? {
                Done::Ready(Ok(())) => Some(match self.change {
                    Change::Cancel => VoucherNote::Cancelled(v.clone()),
                    Change::Delete => VoucherNote::Deleted(v.clone()),
                }),
                Done::Ready(Err(why)) => {
                    self.step = Step::Refused(why);
                    None
                }
                Done::Lost => {
                    self.step = Step::Refused(lost());
                    None
                }
            },
            Step::Asking(_) | Step::Refused(_) => None,
        }
    }
}

impl Shell {
    /// The question about a saved voucher: opened by Alt+X or Alt+D on a voucher, then drawn and
    /// answered here. Runs before the screen, which sees no key while it is open.
    pub(super) fn voucher_question_frame(&mut self, ui: &mut Ui) {
        if self.voucher_question.is_none() {
            self.ask_about_voucher(ui);
        }
        let Some(mut question) = self.voucher_question.take() else {
            return;
        };
        if let Some(note) = question.tick() {
            // The thread's own domain: the same notice a save gives.
            submit::note_changed();
            if question.change == Change::Delete
                && let Some(stack) = self.tabs.active_stack_mut()
                && stack.top_mut().is_some_and(|s| s.shows_only(question.id))
            {
                stack.pop();
            }
            submit::note_voucher(note);
            return;
        }
        let mut answer = question.draw(ui, &self.tr);
        ui.input_mut(|i| {
            answer.yes |= i.consume_key(Modifiers::NONE, Key::Enter)
                || i.consume_key(Modifiers::NONE, Key::Y);
            answer.no |= i.consume_key(Modifiers::NONE, Key::Escape)
                || i.consume_key(Modifiers::NONE, Key::N);
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Paste(_)
                )
            });
        });
        self.voucher_question = self.answered(question, answer);
        if self.voucher_question.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Alt+X or Alt+D with a voucher under the cursor opens the question.
    fn ask_about_voucher(&mut self, ui: &mut Ui) {
        let (Some(id), Some(worker)) = (
            self.tabs
                .active_stack_mut()
                .and_then(ScreenStack::top_mut)
                .and_then(|screen| screen.voucher_under_cursor()),
            self.app_ctx.api.as_ref(),
        ) else {
            return;
        };
        let keymap = &self.keymap;
        let change = ui.input_mut(|i| {
            if keymap.consume_action(i, Action::CancelVoucher) {
                Some(Change::Cancel)
            } else if keymap.consume_action(i, Action::DeleteVoucher) {
                Some(Change::Delete)
            } else {
                None
            }
        });
        let Some(change) = change else {
            return;
        };
        let mut call = Latest::default();
        call.start(worker, move |api| match api.saved_voucher(id) {
            Ok(Outcome::Value(v)) => Ok(v),
            Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
            Err(e) => Err(e.to_string()),
        });
        self.notice = None;
        self.notice_action = None;
        self.voucher_question = Some(VoucherQuestion {
            id,
            change,
            step: Step::Reading(call),
        });
    }

    /// The question after `answer`: closed, sent to the engine, or as it was.
    fn answered(&self, mut question: VoucherQuestion, answer: Answer) -> Option<VoucherQuestion> {
        question.step = match question.step {
            // What was sent is finished before anything else.
            Step::Doing(v, call) => Step::Doing(v, call),
            Step::Refused(_) if answer.yes || answer.no => return None,
            _ if answer.no => return None,
            Step::Asking(v) if answer.yes => {
                let worker = self.app_ctx.api.as_ref()?;
                let (id, change) = (question.id, question.change);
                let mut call = Latest::default();
                call.start(worker, move |api| {
                    let command = match change {
                        Change::Cancel => Command::CancelVoucher(id),
                        Change::Delete => Command::DeleteVoucher(id),
                    };
                    match api.execute(command) {
                        Ok(Outcome::Value(_)) => Ok(()),
                        Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
                        Err(e) => Err(e.to_string()),
                    }
                });
                Step::Doing(v, call)
            }
            Step::Asking(v) => Step::Asking(v),
            Step::Reading(call) => Step::Reading(call),
            Step::Refused(why) => Step::Refused(why),
        };
        Some(question)
    }

    /// The open question's words (heading, then body), for tests and the capture tool.
    #[must_use]
    pub fn voucher_question_text(&self) -> Option<(String, String)> {
        let question = self.voucher_question.as_ref()?;
        Some((question.heading(&self.tr), question.body(&self.tr)))
    }
}
