//! The one-call import path: `Api::import_or_pull_again_tally_http(host, port, company)` run on the
//! API worker, with the `ImportSummary` shown through its `Display` and any failure shown as the
//! error. Books that came from an earlier pull are pulled again; others are imported into.
//!
//! This sits beside the wizard, whose steps (detect, choose, pull, map, reconcile) are unchanged.
//! The API call pulls, maps and commits in one go, so none of the wizard's per-step figures are
//! needed here. The screen shows only what the API returned (rule C4).

use ledgerly_api::ImportSummary;
use ledgerly_core::{Outcome, Unsupported};

use super::types::TALLY_PORT;
use crate::screens::kept_import::Kept;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::worker::ApiWorker;

/// What the one-call import shows now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DirectState {
    /// Nothing has been run.
    #[default]
    Idle,
    /// The call is running on the worker.
    Running,
    /// Tally was read and the events were committed.
    Imported(ImportSummary),
    /// The API refused (for example the company already holds data), with its reason.
    Refused(Unsupported),
    /// The call failed (Tally unreachable, bad XML, a commit error, no company open).
    Failed(String),
}

impl DirectState {
    /// The text the screen shows for this state, or `None` when there is nothing to show. A
    /// summary is shown through its `Display`; a refusal through `unsupported_text`.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        match self {
            DirectState::Idle => None,
            DirectState::Running => Some("Importing...".to_owned()),
            DirectState::Imported(summary) => Some(summary.to_string()),
            DirectState::Refused(u) => Some(unsupported_text(u)),
            DirectState::Failed(message) => Some(format!("Error: {message}")),
        }
    }
}

/// The form fields and the running call of the one-call import.
#[derive(Debug)]
pub(super) struct DirectImport {
    pub(super) host: String,
    pub(super) port: String,
    pub(super) company: String,
    pub(super) state: DirectState,
    latest: Latest<Result<Outcome<ImportSummary>, String>>,
}

impl Default for DirectImport {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: TALLY_PORT.to_string(),
            company: String::new(),
            state: DirectState::Idle,
            latest: Latest::default(),
        }
    }
}

impl DirectImport {
    /// The host, port and company as typed, checked: the reason in words when one is not usable.
    /// The check against the other app (the `check` module) reads the same fields.
    pub(super) fn fields(&self) -> Result<(String, u16, String), String> {
        let host = self.host.trim().to_owned();
        let company = self.company.trim().to_owned();
        if host.is_empty() {
            return Err("enter the host the other app runs on".to_owned());
        }
        if company.is_empty() {
            return Err("enter the name of the company in the other app".to_owned());
        }
        let Ok(port) = self.port.trim().parse::<u16>() else {
            return Err(format!(
                "\"{}\" is not a port number (1 to 65535)",
                self.port.trim()
            ));
        };
        Ok((host, port, company))
    }

    /// Checks the fields and starts the call. A bad field is a `Failed` state and nothing runs.
    /// Books that came from an earlier pull are pulled again (only what changed is written,
    /// after a backup); any other books are imported into, which the API refuses unless the
    /// company is new (`Api::import_or_pull_again_tally_http`).
    pub(super) fn start(&mut self, worker: Option<&ApiWorker>) {
        let (host, port, company) = match self.fields() {
            Ok(fields) => fields,
            Err(why) => {
                self.state = DirectState::Failed(why);
                return;
            }
        };
        let Some(handle) = worker else {
            self.state = DirectState::Failed("no company file is open to import into".to_owned());
            return;
        };
        self.state = DirectState::Running;
        let kept = handle.kept().pull.clone();
        self.latest.start(handle, move |api| {
            // Round s67: the one-step import takes no period; a last year chosen step by step
            // earlier in the session does not carry over.
            api.clear_import_last_year();
            let done = api
                .import_or_pull_again_tally_http(&host, port, &company)
                .map_err(|e| {
                    format!(
                        "could not import \"{company}\" from the other app at {host}:{port}: {e}"
                    )
                });
            if let Ok(Outcome::Value(summary)) = &done {
                kept.finish(summary.clone());
            }
            done
        });
    }

    /// Shows the last import of the open company again when it left vouchers out and this screen has
    /// run none (round s111): the books are not complete, and the list must not go with the screen.
    pub(super) fn take_over(&mut self, worker: Option<&ApiWorker>) {
        if self.state != DirectState::Idle {
            return;
        }
        if let Some(Kept::Done(summary)) = worker.and_then(|w| w.kept().pull.last())
            && !summary.left_out.is_empty()
        {
            self.state = DirectState::Imported(summary);
        }
    }

    /// Takes a finished answer, if there is one.
    pub(super) fn tick(&mut self) {
        match self.latest.poll() {
            Some(Done::Ready(Ok(Outcome::Value(summary)))) => {
                // The import wrote to the books, so the shell reads them again.
                crate::shell::submit::note_changed();
                self.state = DirectState::Imported(summary);
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.state = DirectState::Refused(u);
            }
            Some(Done::Ready(Err(message))) => self.state = DirectState::Failed(message),
            Some(Done::Lost) => {
                self.state = DirectState::Failed(
                    "the background worker stopped before the import finished".to_owned(),
                );
            }
            None => {}
        }
    }
}
