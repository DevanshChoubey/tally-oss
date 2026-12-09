//! The check against the other app (S23): `Api::check_tally_http` with the one-step form's host,
//! port and company, run on the API worker.
//!
//! The answer is the engine's `MigrationCheck`: for every financial year from the start of the
//! books, the other app's own trial balance, ledger closing balances and stock quantities beside
//! the books'. The screen shows it through its `Display` (every difference, year by year, then
//! what is not compared and why) and prints it through the print preview
//! ([`crate::screens::print_job`]), which lists every line with both figures. The screen
//! computes nothing (rule C4), and nothing in the books is changed.

use egui::Ui;
use ledgerly_api::MigrationCheck;
use ledgerly_core::{Outcome, Unsupported};

use crate::screens::print_job::{PrintJob, SavePicker};
use crate::screens::report_view::Notice;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::ui::page_head::page_head;
use crate::worker::ApiWorker;

/// What the check against the other app shows now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CheckState {
    /// Nothing has been checked.
    #[default]
    Idle,
    /// The check is running on the worker.
    Running,
    /// The other app answered and its figures were compared with the books.
    Checked(MigrationCheck),
    /// The API refused (for example no books are loaded), with its reason.
    Refused(Unsupported),
    /// The check failed (the other app unreachable, refusing, or answering what cannot be read).
    Failed(String),
}

impl CheckState {
    /// The text the screen shows for this state, or `None` when there is nothing to show. A
    /// finished check is shown through its `Display`.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        match self {
            CheckState::Idle => None,
            CheckState::Running => Some(crate::i18n::t("import.check.running")),
            CheckState::Checked(check) => Some(check.to_string()),
            CheckState::Refused(u) => Some(unsupported_text(u)),
            CheckState::Failed(message) => Some(format!("Error: {message}")),
        }
    }
}

/// The running check and the print of its result.
#[derive(Debug, Default)]
pub(super) struct CheckRun {
    pub(super) state: CheckState,
    latest: Latest<Result<Outcome<MigrationCheck>, String>>,
    print: PrintJob,
    /// What the print said last (saved, or refused), shown under the result.
    pub(super) notice: Option<Notice>,
}

impl CheckRun {
    /// Starts the check with `fields` (the one-step form's, checked) over the period ending with
    /// `last` (round s67: the step-by-step path's chosen last year at its step 5; `None`, the end
    /// of the current year, for the one-step check). A bad field, or no company open, is a
    /// `Failed` state and nothing runs.
    pub(super) fn start(
        &mut self,
        fields: Result<(String, u16, String), String>,
        worker: Option<&ApiWorker>,
        last: Option<ledgerly_core::Date>,
    ) {
        self.notice = None;
        let (host, port, company) = match fields {
            Ok(fields) => fields,
            Err(why) => {
                self.state = CheckState::Failed(why);
                return;
            }
        };
        let Some(handle) = worker else {
            self.state = CheckState::Failed("no company file is open to check".to_owned());
            return;
        };
        self.state = CheckState::Running;
        self.latest.start(handle, move |api| {
            if last.is_none() {
                api.clear_import_last_year();
            } else {
                match api.set_import_last_year(last) {
                    Ok(Outcome::Value(_)) => {}
                    Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
                    Err(e) => return Err(format!("could not set the period of the check: {e}")),
                }
            }
            api.check_tally_http(&host, port, &company).map_err(|e| {
                format!("could not check \"{company}\" against the other app at {host}:{port}: {e}")
            })
        });
    }

    /// Forgets the result: the books are about to change (an import or a pull again started).
    pub(super) fn forget(&mut self) {
        self.state = CheckState::Idle;
        self.notice = None;
    }

    /// Takes a finished answer, and moves the print on.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>) {
        match self.latest.poll() {
            Some(Done::Ready(Ok(Outcome::Value(check)))) => {
                self.state = CheckState::Checked(check);
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => self.state = CheckState::Refused(u),
            Some(Done::Ready(Err(message))) => self.state = CheckState::Failed(message),
            Some(Done::Lost) => {
                self.state = CheckState::Failed(
                    "the background worker stopped before the check finished".to_owned(),
                );
            }
            None => {}
        }
        if let Some(notice) = self.print.tick() {
            self.notice = Some(notice);
        }
        // Without a worker the update the preview asked for waits for the next frame that has one.
        if worker.is_some() {
            self.print.run_update(worker);
        }
    }

    /// Prints the result shown (Ctrl+P, or Print the check): the preview opens when the engine
    /// has laid the pages out. `false` when there is no result to print.
    pub(super) fn print(&mut self, worker: Option<&ApiWorker>) -> bool {
        let (CheckState::Checked(check), Some(worker)) = (&self.state, worker) else {
            return false;
        };
        let check = check.clone();
        self.notice = None;
        self.print.start(
            worker,
            &crate::i18n::t("import.check.title"),
            move |api, setup| api.print_migration_check(&check, setup),
        );
        true
    }

    /// `true` while the print preview, or the render before it, takes the screen.
    pub(super) fn preview_open(&self) -> bool {
        self.print.preview().is_some() || self.print.is_rendering()
    }

    /// `true` while the engine lays out the check's pages (a first print or an update).
    pub(super) fn printing(&self) -> bool {
        self.print.is_rendering()
    }

    /// The pages the preview shows, when it is open.
    pub(super) fn preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.print.preview()
    }

    /// Replaces the save dialog the preview opens (tests).
    pub(super) fn set_picker(&mut self, picker: SavePicker) {
        self.print.set_picker(picker);
    }

    /// Draws the preview in place of the screen (its keys are the preview's: Ctrl+P saves, Enter
    /// updates, Esc closes). `false` when no preview is open.
    pub(super) fn show_preview(&mut self, ui: &mut Ui) -> bool {
        if self.print.preview().is_none() {
            if self.print.is_rendering() {
                crate::screens::print_preview::draw_busy(ui);
                return true;
            }
            return false;
        }
        page_head(ui, &crate::i18n::t("import.check.title"), None, |_| {});
        self.print.draw_preview(ui);
        ui.ctx().request_repaint();
        true
    }
}
