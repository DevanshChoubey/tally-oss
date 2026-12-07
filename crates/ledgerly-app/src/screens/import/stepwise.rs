//! The host of the step-by-step path (round s46): it runs the wizard's detect request on the API
//! worker (`Api::find_tally_companies_http`, at the one-step form's host and port) and answers the
//! wizard with the companies found. The chosen company is read and mapped without writing
//! (`Api::prepare_tally_import_http`, the pull step), shown (the map step), and written on Enter
//! (`Api::commit_prepared_import`); the reconcile step is the check against the other app
//! ([`super::check`]); see [`super::ImportWizard::hand_over_pull`].
//!
//! The wizard's own pull, map, commit and reconcile requests are not run here: the import's API
//! reads and maps in one call, with no progress or per-item report (`design/PARITY-GAPS.md`).
//! Such a request is answered with a failure that says so, never left waiting.

use ledgerly_api::{ImportSummary, PreparedImport, TallyCompanies};
use ledgerly_core::{Outcome, Period, Unsupported};

use super::types::{DetectError, ImportRequest, ImportSource, Step};
use super::wizard::ImportWizard;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::worker::ApiWorker;

/// Why a request of the wizard's own pull, map, commit or reconcile is not run.
const NOT_RUN: &str = "the step-by-step pull, map and reconciliation run through the one-step \
                       import and the check against the other app; this request is not run";

/// Where the handed-over pull stands: read and mapped, then written.
#[derive(Debug, Clone, Default)]
pub enum StepPull {
    /// Nothing handed over.
    #[default]
    Idle,
    /// The company is being read and mapped on the worker.
    Reading,
    /// Read and mapped, nothing written: the map step.
    Mapped(Box<PreparedImport>),
    /// The read or the mapping refused the company; nothing was written.
    Refused(Unsupported),
    /// The read failed; nothing was written.
    Failed(String),
    /// The mapped import is being written.
    Writing,
    /// Written: the import's own summary.
    Imported(ImportSummary),
    /// The write was refused (the books changed since the read); nothing was written.
    WriteRefused(Unsupported),
    /// The write failed; nothing was written.
    WriteFailed(String),
}

/// The running detect and what it found.
#[derive(Debug, Default)]
pub(super) struct Stepwise {
    latest: Latest<Result<Outcome<TallyCompanies>, String>>,
    read: Latest<Result<Outcome<PreparedImport>, String>>,
    write: Latest<Result<Outcome<ImportSummary>, String>>,
    /// The handed-over pull.
    pub(super) pull: StepPull,
    /// The period an import into the open books asks for, from the last detect that answered.
    pub(super) period: Option<Period>,
    /// `host:port` the last detect asked, for the choose step's heading.
    pub(super) asked: String,
}

impl Stepwise {
    /// Runs every request the wizard has pushed. A detect of a running app goes to the worker
    /// (`worker` is `None` when no company is open; the wizard is told so); every other request
    /// is answered with a failure (see [`NOT_RUN`]).
    pub(super) fn run(
        &mut self,
        wizard: &mut ImportWizard,
        worker: Option<&ApiWorker>,
        host: &str,
    ) {
        for request in wizard.take_requests() {
            // A reply the wizard refuses (it moved on) changes nothing, so it is dropped.
            let _refused = match request {
                ImportRequest::Detect {
                    source: ImportSource::Live { port },
                } => {
                    if let Some(worker) = worker {
                        self.start(worker, host.to_owned(), port);
                        Ok(())
                    } else {
                        wizard.detect_result(Err(DetectError::Other(
                            "no company file is open to import into".to_owned(),
                        )))
                    }
                }
                ImportRequest::Detect {
                    source: ImportSource::Export(_),
                } => wizard.detect_result(Err(DetectError::Other(
                    "reading an exported file step by step is not available yet; use the XML \
                     file import above"
                        .to_owned(),
                ))),
                ImportRequest::Pull { .. } => wizard.pull_failed(NOT_RUN.to_owned()),
                ImportRequest::Map { .. } => wizard.map_failed(NOT_RUN.to_owned()),
                ImportRequest::Commit { .. } => wizard.commit_failed(NOT_RUN.to_owned()),
                ImportRequest::Reconcile { .. } => wizard.recon_failed(NOT_RUN.to_owned()),
            };
        }
    }

    fn start(&mut self, worker: &ApiWorker, host: String, port: u16) {
        self.period = None;
        self.asked = format!("{host}:{port}");
        self.latest.start(worker, move |api| {
            api.find_tally_companies_http(&host, port).map_err(|e| {
                format!("could not list the companies of the other app at {host}:{port}: {e}")
            })
        });
    }

    /// `true` while the detect, the read or the write runs.
    pub(super) fn running(&self) -> bool {
        self.latest.is_pending() || self.read.is_pending() || self.write.is_pending()
    }

    /// Reads and maps `company` from the app at `host:port`, writing nothing.
    pub(super) fn read(
        &mut self,
        worker: Option<&ApiWorker>,
        host: String,
        port: u16,
        company: String,
    ) {
        let Some(worker) = worker else {
            self.pull = StepPull::Failed("no company file is open to import into".to_owned());
            return;
        };
        self.pull = StepPull::Reading;
        self.read.start(worker, move |api| {
            api.prepare_tally_import_http(&host, port, &company)
                .map_err(|e| {
                    format!("could not read \"{company}\" from the other app at {host}:{port}: {e}")
                })
        });
    }

    /// Writes the mapped import; nothing happens unless it is at the map step.
    pub(super) fn write(&mut self, worker: Option<&ApiWorker>) {
        let StepPull::Mapped(prepared) = &self.pull else {
            return;
        };
        let Some(worker) = worker else {
            self.pull = StepPull::WriteFailed("no company file is open to import into".to_owned());
            return;
        };
        let prepared = (**prepared).clone();
        self.pull = StepPull::Writing;
        self.write.start(worker, move |api| {
            api.commit_prepared_import(prepared)
                .map_err(|e| format!("could not write the import: {e}"))
        });
    }

    /// Takes a finished read or write, if there is one. A read that mapped moves the wizard to
    /// the map step.
    fn tick_pull(&mut self, wizard: &mut ImportWizard) {
        match self.read.poll() {
            None => {}
            Some(Done::Ready(Ok(Outcome::Value(prepared)))) => {
                if wizard.hand_over_map().is_ok() {
                    self.pull = StepPull::Mapped(Box::new(prepared));
                }
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => self.pull = StepPull::Refused(u),
            Some(Done::Ready(Err(message))) => self.pull = StepPull::Failed(message),
            Some(Done::Lost) => {
                self.pull = StepPull::Failed(
                    "the background worker stopped before the other app was read".to_owned(),
                );
            }
        }
        match self.write.poll() {
            None => {}
            Some(Done::Ready(Ok(Outcome::Value(summary)))) => {
                // The import wrote to the books, so the shell reads them again.
                crate::shell::submit::note_changed();
                self.pull = StepPull::Imported(summary);
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.pull = StepPull::WriteRefused(u);
            }
            Some(Done::Ready(Err(message))) => self.pull = StepPull::WriteFailed(message),
            Some(Done::Lost) => {
                self.pull = StepPull::WriteFailed(
                    "the background worker stopped before the import was written".to_owned(),
                );
            }
        }
    }

    /// Takes a finished detect, if there is one, and answers the wizard. The first company found
    /// is chosen, as the mock's `import.wizard-detected` shows.
    pub(super) fn tick(&mut self, wizard: &mut ImportWizard) {
        self.tick_pull(wizard);
        let answer = match self.latest.poll() {
            None => return,
            Some(Done::Ready(Ok(Outcome::Value(TallyCompanies::Listed { names, period })))) => {
                self.period = Some(period);
                Ok(names)
            }
            Some(Done::Ready(Ok(Outcome::Value(TallyCompanies::NotRunning { port })))) => {
                Err(DetectError::NotRunning { port })
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                Err(DetectError::Other(unsupported_text(&u)))
            }
            Some(Done::Ready(Err(message))) => Err(DetectError::Other(message)),
            Some(Done::Lost) => Err(DetectError::Other(
                "the background worker stopped before the other app answered".to_owned(),
            )),
        };
        if wizard.detect_result(answer).is_ok() && wizard.step() == Step::ChooseCompany {
            // The wizard is at the choose step with a list, so company 0 exists.
            let _chosen = wizard.select_company(0);
        }
    }
}
