//! Shared wiring for the screens that run `ledgerly-api` calls (card W7).
//!
//! Two things every such screen needs, kept in one place so they behave the same:
//!
//! * [`unsupported_message`]: the one way an `Unsupported` outcome is shown to the user. Every
//!   screen uses it, so the same reason reads the same on every screen and never comes with a
//!   figure (rule A1).
//! * [`Latest`]: a single in-flight call per screen. Starting a new call drops the older ticket,
//!   and a result is only handed back for the call that is still wanted. So a slow earlier answer
//!   can never replace a newer one.

use ledgerly_core::Unsupported;

use crate::worker::{ApiWorker, Poll, Ticket};

/// The words shown for an `Unsupported` outcome: what is not supported and why. Every screen
/// shows its `Unsupported` outcomes through this function.
#[must_use]
pub fn unsupported_message(what: &str, reason: &str) -> String {
    format!("Not supported yet: {what} ({reason})")
}

/// [`unsupported_message`] for an engine `Unsupported` value.
#[must_use]
pub fn unsupported_text(u: &Unsupported) -> String {
    unsupported_message(&u.what, &u.reason)
}

/// Whether `text` is an entry screen's word that its voucher was saved. The screen does not paint
/// it: the shell's notice says the save with the voucher's number and amount, the same for every
/// voucher type (UX review F-08). The words are looked up in the language chosen, so Hindi leaves
/// them out too.
#[must_use]
pub(crate) fn said_by_the_notice(text: &str) -> bool {
    const WORDS: [&str; 4] = [
        "invoice.saved",
        "voucher.saved",
        "s110.say.saved_journal",
        "voucher.note.saved_unread",
    ];
    text.starts_with("Saved.") || WORDS.iter().any(|key| crate::i18n::t(key) == text)
}

/// A finished call the screen should look at.
#[derive(Debug, PartialEq, Eq)]
pub enum Done<R> {
    /// The call finished.
    Ready(R),
    /// The worker stopped before the call ran. No result will come.
    Lost,
}

/// The newest call a screen has started, and the ticket it waits on.
#[derive(Debug)]
pub struct Latest<R> {
    /// The ticket of the current call, when one is running.
    ticket: Option<Ticket<R>>,
    /// The change count when the newest call started.
    started_at: Option<u64>,
}

impl<R> Default for Latest<R> {
    fn default() -> Self {
        Self {
            ticket: None,
            started_at: None,
        }
    }
}

impl<R: Send + 'static> Latest<R> {
    /// Starts `job` on the worker. Any earlier call's ticket is dropped, so its result is never
    /// returned by [`Latest::poll`].
    pub fn start<F>(&mut self, worker: &ApiWorker, job: F)
    where
        F: FnOnce(&mut ledgerly_api::Api) -> R + Send + 'static,
    {
        self.started_at = Some(crate::shell::submit::change_count());
        self.ticket = Some(worker.run(job));
    }

    /// [`Latest::start`] for the save of a form ([`ApiWorker::save`]): what is typed meanwhile
    /// waits for the answer.
    pub fn save<F>(&mut self, worker: &ApiWorker, job: F)
    where
        F: FnOnce(&mut ledgerly_api::Api) -> R + Send + 'static,
    {
        self.started_at = Some(crate::shell::submit::change_count());
        self.ticket = Some(worker.save(job));
    }

    /// [`Latest::start`] for a job that may save a voucher: when a party's credit is asked about,
    /// the answer waits for the user ([`crate::shell::credit_question::run_asking`]).
    pub fn start_asking<F>(&mut self, worker: &ApiWorker, job: F)
    where
        F: FnMut(&mut ledgerly_api::Api) -> R + Send + 'static,
    {
        self.started_at = Some(crate::shell::submit::change_count());
        self.ticket = Some(crate::shell::credit_question::run_asking(worker, job));
    }

    /// Whether the books changed after the newest call started, so its answer may be older than
    /// the last save: the screen asks again. `false` while a call runs, and before the first one.
    #[must_use]
    pub fn is_stale(&self) -> bool {
        !self.is_pending()
            && self
                .started_at
                .is_some_and(|count| count != crate::shell::submit::change_count())
    }

    /// Whether a call is running whose result is still wanted.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.ticket.is_some()
    }

    /// Checks the running call without blocking. Returns its result once.
    pub fn poll(&mut self) -> Option<Done<R>> {
        let ticket = self.ticket.as_mut()?;
        match ticket.poll() {
            Poll::Pending | Poll::Taken => None,
            Poll::Ready(result) => {
                self.ticket = None;
                Some(Done::Ready(result))
            }
            Poll::Lost => {
                self.ticket = None;
                Some(Done::Lost)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_message_names_what_and_why() {
        // provenance: derived - the wording is the rule of this module: what, then why, in one
        // sentence; the expected string is written out here by hand.
        assert_eq!(
            unsupported_message("ageing of advances", "no rule yet"),
            "Not supported yet: ageing of advances (no rule yet)"
        );
    }
}
