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
//!
//! A deletion of a voucher whose type renumbers says how many other vouchers change number, with
//! the first and last change, before anything is written (round s104). When a later voucher's
//! number is held (locked, filed, in an e-invoice or e-way bill record, named by another voucher)
//! the question offers the Retain behaviour for this one deletion: delete it and leave the later
//! numbers as they are, or go back.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Command, DeletionPreview, SavedVoucher, StockBelowZero, VoucherAction};
use ledgerly_core::{Outcome, VoucherId};

use super::Shell;
use super::credit_question::short_words;
use super::stack::ScreenStack;
use super::submit::{self, VoucherNote};
use super::voucher_note::voucher_words;
use crate::KeyHint;
use crate::i18n::Tr;
use crate::keymap::Action;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::ui::ask::{Answer, ask};
use crate::worker::ApiWorker;

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Alt+X.
    Cancel,
    /// Alt+D.
    Delete,
}

/// What the engine read for the question: the voucher, and for a deletion what it does to the
/// numbers of the others.
#[derive(Debug)]
struct Read {
    saved: SavedVoucher,
    deletion: Option<DeletionPreview>,
    /// What the change would take below zero in stock (round s110).
    short: Vec<StockBelowZero>,
}

/// How far the question has come.
#[derive(Debug)]
enum Step {
    /// The engine is reading the voucher.
    Reading(Latest<Result<Read, String>>),
    /// The engine would take it: confirm or keep. For a deletion, what it does to other numbers.
    Asking(Box<SavedVoucher>, Option<DeletionPreview>),
    /// A deletion that cannot close the gap: delete and keep the later numbers, or go back.
    Choosing(Box<SavedVoucher>, DeletionPreview),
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
    /// What the change would take below zero in stock, said under the question.
    short: Vec<StockBelowZero>,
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
        if let Step::Choosing(..) = self.step {
            return tr.t("voucher.insert.held_title");
        }
        tr.t(match self.change {
            Change::Cancel => "voucher.ask.cancel_title",
            Change::Delete => "voucher.ask.delete_title",
        })
    }

    /// The words under the heading: the voucher and what will happen to it, or why not.
    fn body(&self, tr: &Tr) -> String {
        let words = self.step_words(tr);
        match &self.step {
            Step::Asking(..) | Step::Choosing(..) if !self.short.is_empty() => {
                format!("{words}\n\n{}", short_words(&self.short, tr))
            }
            Step::Asking(..)
            | Step::Choosing(..)
            | Step::Reading(_)
            | Step::Doing(..)
            | Step::Refused(_) => words,
        }
    }

    fn step_words(&self, tr: &Tr) -> String {
        match &self.step {
            Step::Reading(_) => tr.t("voucher.ask.reading"),
            Step::Asking(v, Some(shown)) if shown.moved > 0 => deletion_body(tr, v, shown),
            Step::Choosing(v, shown) => held_body(tr, v, shown),
            Step::Asking(v, _) | Step::Doing(v, _) => tr.tf(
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
        if let Step::Choosing(..) = self.step {
            return tr.t("voucher.delete.held_yes");
        }
        tr.t(match self.change {
            Change::Cancel => "voucher.ask.cancel_yes",
            Change::Delete => "voucher.ask.delete_yes",
        })
    }

    /// The dialog over the window, and the buttons pressed in it: confirm and keep, or only Close
    /// when there is nothing to confirm.
    fn draw(&self, ui: &Ui, tr: &Tr) -> Answer {
        let (yes, no) = match self.step {
            Step::Asking(..) => (Some(self.yes_label(tr)), Some(tr.t("voucher.ask.keep"))),
            Step::Choosing(..) => (
                Some(self.yes_label(tr)),
                Some(tr.t("voucher.insert.held_no")),
            ),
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

    /// The keys of the question, in the words of its buttons; `None` while the engine is doing it.
    pub(super) fn keys(&self, tr: &Tr) -> Option<Vec<KeyHint>> {
        match &self.step {
            Step::Asking(..) => Some(vec![
                KeyHint::new("Enter", self.yes_label(tr)),
                KeyHint::new("Esc", tr.t("voucher.ask.keep")),
            ]),
            Step::Choosing(..) => Some(vec![
                KeyHint::new("Enter", self.yes_label(tr)),
                KeyHint::new("Esc", tr.t("voucher.insert.held_no")),
            ]),
            Step::Reading(_) | Step::Refused(_) => Some(vec![KeyHint::new("Esc", tr.lit("Close"))]),
            Step::Doing(..) => None,
        }
    }

    /// What the engine read, as the next step of the question.
    fn after_read(change: Change, read: Read) -> Step {
        let Read {
            saved, deletion, ..
        } = read;
        if change == Change::Delete
            && let Some(shown) = deletion.as_ref()
            && shown.held.is_some()
        {
            return Step::Choosing(Box::new(saved), shown.clone());
        }
        let action = match change {
            Change::Cancel => &saved.cancel,
            Change::Delete => &saved.delete,
        };
        match action {
            VoucherAction::Allowed => Step::Asking(Box::new(saved), deletion),
            VoucherAction::Refused(why) => Step::Refused(sentence(why)),
        }
    }

    /// Takes the engine's answers. Returns the finished change's notice.
    fn tick(&mut self) -> Option<VoucherNote> {
        let lost = || crate::i18n::lit("Not saved: the engine did not answer.");
        match &mut self.step {
            Step::Reading(call) => {
                self.step = match call.poll()? {
                    Done::Ready(Ok(mut read)) => {
                        self.short = std::mem::take(&mut read.short);
                        Self::after_read(self.change, read)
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
            Step::Asking(..) | Step::Choosing(..) | Step::Refused(_) => None,
        }
    }
}

/// The numbers a pair `(old, new)` goes between, or two dashes for no change.
fn changed(pair: Option<&(String, String)>) -> (String, String) {
    pair.map_or_else(|| ("-".to_owned(), "-".to_owned()), Clone::clone)
}

/// The question for a deletion that renumbers: the voucher, and how many others change number.
fn deletion_body(tr: &Tr, voucher: &SavedVoucher, shown: &DeletionPreview) -> String {
    let moved = shown.moved.to_string();
    let (first_old, first_new) = changed(shown.first.as_ref());
    let (last_old, last_new) = changed(shown.last.as_ref());
    tr.tf(
        "voucher.delete.moves_body",
        &[
            ("voucher", &voucher_words(voucher)),
            ("count", &moved),
            ("first_old", &first_old),
            ("first_new", &first_new),
            ("last_old", &last_old),
            ("last_new", &last_new),
        ],
    )
}

/// The choice for a deletion that cannot close the gap: why, and what keeping the numbers does.
fn held_body(tr: &Tr, voucher: &SavedVoucher, shown: &DeletionPreview) -> String {
    let why = shown.held.as_deref().map_or_default(sentence);
    let why = why.trim_end_matches('.');
    tr.tf(
        "voucher.delete.held_body",
        &[("why", why), ("voucher", &voucher_words(voucher))],
    )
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
            Ok(Outcome::Value(saved)) => {
                let deletion = if change == Change::Delete {
                    match api.deletion_preview(id) {
                        Ok(Outcome::Value(shown)) => Some(shown),
                        Ok(Outcome::Unsupported(_)) | Err(_) => None,
                    }
                } else {
                    None
                };
                let cmd = match change {
                    Change::Cancel => Command::CancelVoucher(id),
                    Change::Delete => Command::DeleteVoucher(id),
                };
                let short = api.stock_left_short(cmd).map_err(|e| e.to_string())?;
                Ok(Read {
                    saved,
                    deletion,
                    short,
                })
            }
            Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
            Err(e) => Err(e.to_string()),
        });
        self.notice = None;
        self.notice_action = None;
        self.voucher_question = Some(VoucherQuestion {
            id,
            change,
            step: Step::Reading(call),
            short: Vec::new(),
        });
    }

    /// The question after `answer`: closed, sent to the engine, or as it was.
    fn answered(&self, mut question: VoucherQuestion, answer: Answer) -> Option<VoucherQuestion> {
        question.step = match question.step {
            // What was sent is finished before anything else.
            Step::Doing(v, call) => Step::Doing(v, call),
            Step::Refused(_) if answer.yes || answer.no => return None,
            _ if answer.no => return None,
            Step::Asking(v, shown) if answer.yes => {
                let worker = self.app_ctx.api.as_ref()?;
                Step::Doing(
                    v,
                    start_change(worker, question.id, question.change, shown, false),
                )
            }
            Step::Choosing(v, shown) if answer.yes => {
                let worker = self.app_ctx.api.as_ref()?;
                Step::Doing(
                    v,
                    start_change(worker, question.id, question.change, Some(shown), true),
                )
            }
            Step::Asking(v, shown) => Step::Asking(v, shown),
            Step::Choosing(v, shown) => Step::Choosing(v, shown),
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

/// Sends the change to the engine. A deletion goes through [`ledgerly_api::Api::delete_voucher`]
/// with what the user was shown, so other numbers than the ones asked about are never given;
/// `keep` leaves the later numbers as they are.
fn start_change(
    worker: &ApiWorker,
    id: VoucherId,
    change: Change,
    shown: Option<DeletionPreview>,
    keep: bool,
) -> Latest<Result<(), String>> {
    let mut call = Latest::default();
    call.start(worker, move |api| {
        let done = match change {
            Change::Cancel => api.execute(Command::CancelVoucher(id)),
            Change::Delete => api.delete_voucher(id, keep, shown.as_ref()),
        };
        match done {
            Ok(Outcome::Value(_)) => Ok(()),
            Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
            Err(e) => Err(e.to_string()),
        }
    });
    call
}
