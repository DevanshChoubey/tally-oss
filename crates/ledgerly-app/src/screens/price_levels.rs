//! The price levels the price lists name (round s25), asked of the engine
//! ([`ledgerly_api::Api::price_levels`]) on the API worker, for the screens that offer a level: the
//! party ledger form's "Pricing level applicable", the sales invoice's Price Level and the price
//! list screen.
//!
//! Sources, read 2026-11-29: the set up price list page
//! (<https://help.tallysolutions.com/set-up-price-list/>) and the sales with price list page
//! (<https://help.tallysolutions.com/sales-with-price-list/>). A level exists once a list names it
//! (the engine has no level master); levels compare exactly, so a screen offers the engine's
//! names and never takes a typed one where a typo would silently give no price.

use ledgerly_core::Outcome;

use crate::screens::wire::{Done, Latest};
use crate::shell::BooksPrint;
use crate::worker::ApiWorker;

/// The engine's answer.
type Reply = Result<Outcome<Vec<String>>, String>;

/// What a screen knows of the price levels.
#[derive(Debug, Default)]
pub struct PriceLevels {
    /// The levels, once the engine answered (empty when it gave none or could not answer).
    levels: Option<Vec<String>>,
    /// The copy of the books the levels were asked for.
    asked_for: Option<BooksPrint>,
    latest: Latest<Reply>,
}

impl PriceLevels {
    /// No levels yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the levels as the engine's answer does (for tests without a worker).
    pub fn set(&mut self, levels: Vec<String>) {
        self.levels = Some(levels);
    }

    /// The levels, sorted as the engine gives them; empty until it answers.
    #[must_use]
    pub fn levels(&self) -> &[String] {
        self.levels.as_deref().unwrap_or_default()
    }

    /// Whether the engine has answered (or a test set the levels).
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.levels.is_some()
    }

    /// Asks again when `books` is a copy the levels were not asked for (on the first frame and
    /// after anything is saved), and takes the answer when it is in. Returns true while a call
    /// is out, so the caller can ask for a repaint.
    pub(crate) fn tick(&mut self, books: &ledgerly_api::Books, api: Option<&ApiWorker>) -> bool {
        if let Some(done) = self.latest.poll() {
            // No answer offers no level; a level is never made up.
            self.levels = Some(match done {
                Done::Ready(Ok(Outcome::Value(levels))) => levels,
                Done::Ready(Ok(Outcome::Unsupported(_)) | Err(_)) | Done::Lost => Vec::new(),
            });
        }
        let Some(worker) = api else {
            return false;
        };
        let print = crate::shell::books_print(books);
        if self.asked_for != Some(print) {
            self.asked_for = Some(print);
            self.latest.start(worker, |api: &mut ledgerly_api::Api| {
                api.price_levels().map_err(|e| e.to_string())
            });
        }
        self.latest.is_pending()
    }
}
