//! What a voucher screen worked its figures out on, looked at again before the voucher is saved
//! (round s110).
//!
//! The books on screen are a copy. Another program on the same file, another window or another
//! computer may save after they were read, and the voucher being typed holds tax, stock and other
//! figures worked out before that. So:
//!
//! - the shell looks at the head of the file when a screen opens and when the window gets the
//!   keyboard back ([`Look`]), and reads what is new; the screens then work their figures out again;
//! - each screen keeps where the books stood when its voucher was begun ([`Stand`]);
//! - a save reads what is new first, on the worker, and asks the engine whether anything since then
//!   touches the voucher ([`look_again`]). If so nothing is saved, the screen says what changed, and
//!   the next save goes through once the screen holds the newest books. Anything else that was
//!   saved in between neither stops the save nor touches what was typed.

use std::sync::{Arc, Mutex, PoisonError};

use ledgerly_api::{Api, ApiError, BooksChange, BooksHead};
use ledgerly_model::Voucher;

use super::submit::{CommandReply, note_changed};
use crate::AppCtx;
use crate::i18n::Tr;
use crate::worker::{Poll, Ticket};

/// Where the books stood when the voucher on a screen was begun, or when its user was last told of
/// a change. Shared with the save on its way, which moves it on.
#[derive(Debug, Clone, Default)]
pub struct Stand(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    at: Option<BooksHead>,
    /// The books the user was told about, or the voucher before was saved in. The screen stands
    /// there once it holds them: until then its figures are still the old ones.
    told: Option<BooksHead>,
}

impl Stand {
    /// Runs each frame with where the books on screen stand, before the screen works anything out.
    pub fn follow(&self, books_at: Option<BooksHead>) {
        let Some(here) = books_at else {
            return;
        };
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let begun = state.at.is_some();
        let caught_up = state.told.is_some_and(|told| here.seq >= told.seq);
        if !begun || caught_up {
            *state = State {
                at: Some(here),
                told: None,
            };
        }
    }

    fn at(&self) -> Option<BooksHead> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).at
    }

    fn told(&self, head: BooksHead) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).told = Some(head);
    }
}

/// `change` in the words of `tr`.
pub(crate) fn words(tr: &Tr, change: &BooksChange) -> String {
    let what = match change {
        BooksChange::ThisVoucher => return tr.t("voucher.changed.this"),
        BooksChange::Replaced => return tr.t("voucher.changed.replaced"),
        BooksChange::ThisRecord(name) => return tr.tf("record.changed.this", &[("name", name)]),
        BooksChange::Master(name) => tr.tf("voucher.changed.master", &[("name", name)]),
        BooksChange::TaxAtSource => tr.t("voucher.changed.tax_at_source"),
        BooksChange::OtherVoucher => tr.t("voucher.changed.other_voucher"),
        BooksChange::Company => tr.t("voucher.changed.company"),
        BooksChange::Setting => tr.t("voucher.changed.setting"),
        BooksChange::Figures => tr.t("voucher.changed.figures"),
    };
    tr.tf("voucher.changed.hold", &[("what", &what)])
}

/// The save of one voucher: what its screen stood on, and the language to answer in.
#[derive(Debug)]
pub struct Saving {
    stand: Stand,
    tr: Tr,
}

impl Saving {
    /// A save from a screen that stands on `stand`. Call it on the thread that draws, which knows
    /// the language.
    #[must_use]
    pub fn new(stand: &Stand) -> Self {
        Self {
            stand: stand.clone(),
            tr: crate::i18n::current(),
        }
    }

    /// Reads what was saved elsewhere, and holds the save of `voucher` when that touches figures
    /// worked out before it. Runs on the worker.
    ///
    /// # Errors
    /// The reply for the screen; nothing was saved.
    pub fn look_again(&self, api: &mut Api, voucher: &Voucher) -> Result<(), CommandReply> {
        let since = self.stand.at().unwrap_or_else(|| api.head());
        match api.catch_up() {
            Ok(true) => note_changed(),
            Ok(false) => {}
            Err(e) => return Err(self.refused(api, &e)),
        }
        self.look_since(api, since, voucher)
    }

    /// Holds the save of `voucher` when something after `since` touches it.
    ///
    /// # Errors
    /// The reply for the screen; the voucher was not saved.
    pub fn look_since(
        &self,
        api: &mut Api,
        since: BooksHead,
        voucher: &Voucher,
    ) -> Result<(), CommandReply> {
        match api.changed_since(since, voucher) {
            Ok(None) => Ok(()),
            Ok(Some(change)) => Err(self.refused(api, &ApiError::BooksChanged(change))),
            Err(e) => Err(self.refused(api, &e)),
        }
    }

    /// The reply for a save the engine refused with `error`.
    pub fn refused(&self, api: &Api, error: &ApiError) -> CommandReply {
        let ApiError::BooksChanged(change) = error else {
            return CommandReply::Failed(error.to_string());
        };
        // The other program's change was read while saving: the screens read it too.
        note_changed();
        if change.may_save_again() {
            self.stand.told(api.head());
        }
        CommandReply::Failed(words(&self.tr, change))
    }

    /// The voucher was saved: the next one begins on the books that hold it.
    pub fn saved(&self, api: &Api) {
        self.stand.told(api.head());
    }
}

/// Why a draft was not made, in words.
struct Said(String);

impl From<ApiError> for Said {
    fn from(e: ApiError) -> Self {
        Self(e.to_string())
    }
}

/// Drafts a voucher the engine sums from the books (a tax or salary payment, a forex adjustment, a
/// manufacturing journal) on the newest books, just before it is posted. Runs on the worker.
///
/// # Errors
/// Why it is not made: the reason of `work`, or that it is not the one `shown` on the screen any
/// more (with none shown, the one the books gave before what is new was read).
pub(crate) fn draft_on_newest(
    api: &mut Api,
    shown: Option<&Voucher>,
    work: impl Fn(&Api) -> Result<Voucher, String>,
) -> Result<Voucher, String> {
    let before = api.head();
    let drafted = api.draft_on_newest(shown, |api| work(api).map_err(Said));
    if api.head() != before {
        // The screen reads again what it shows.
        note_changed();
    }
    drafted.map_err(|said| said.0)
}

/// Looks at the head of a company kept here when a screen opens and when the window gets the
/// keyboard back. The company another computer keeps is asked about on a clock instead
/// (`shell::keeper`).
#[derive(Debug, Default)]
pub(super) struct Look {
    /// The screen on top at the last frame: its tab, the trail to it and its company.
    top: Option<(usize, Vec<String>, u64)>,
    /// The window did not have the keyboard at the last frame.
    away: bool,
    asked: Option<Ticket<()>>,
}

impl Look {
    /// Runs each frame, before the screen draws.
    pub(super) fn tick(
        &mut self,
        ctx: &egui::Context,
        app: &AppCtx,
        (tab, trail): (usize, &[String]),
    ) {
        let away = !ctx.input(|i| i.focused);
        let back = std::mem::replace(&mut self.away, away) && !away;
        let epoch = app.company_epoch();
        let same = self
            .top
            .as_ref()
            .is_some_and(|(t, seen, e)| *t == tab && seen == trail && *e == epoch);
        if !same {
            self.top = Some((tab, trail.to_vec(), epoch));
        }
        let Some(worker) = app.api.as_ref().filter(|_| app.joined.is_none()) else {
            self.asked = None;
            return;
        };
        if back || !same {
            self.asked = Some(worker.run(|api| match api.catch_up() {
                Ok(true) => note_changed(),
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "the newest books could not be read"),
            }));
        }
        if let Some(ticket) = self.asked.as_mut() {
            match ticket.poll() {
                // Nothing on screen waits for it, so it is not polled every frame.
                Poll::Pending => ctx.request_repaint_after(crate::ui::skeleton::STILL_POLL),
                Poll::Ready(()) => {
                    self.asked = None;
                    // What was read is taken on the next frame.
                    ctx.request_repaint();
                }
                Poll::Taken | Poll::Lost => self.asked = None,
            }
        }
    }
}
