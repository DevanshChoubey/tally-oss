//! The host of the step-by-step path (round s46): it runs the wizard's detect request on the API
//! worker (`Api::find_tally_companies_http`, at the one-step form's host and port) and answers the
//! wizard with the companies found. The pull is handed to the one-step import
//! ([`super::direct`]), and the reconcile step is the check against the other app
//! ([`super::check`]); see [`super::ImportWizard::hand_over_pull`].
//!
//! The wizard's own pull, map, commit and reconcile requests are not run here: the API pulls, maps
//! and commits in one call, so there is no map report before the commit
//! (`design/PARITY-GAPS.md`). Such a request is answered with a failure that says so, never left
//! waiting.

use ledgerly_api::TallyCompanies;
use ledgerly_core::{Outcome, Period};

use super::types::{DetectError, ImportRequest, ImportSource, Step};
use super::wizard::ImportWizard;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::worker::ApiWorker;

/// Why a request of the wizard's own pull, map, commit or reconcile is not run.
const NOT_RUN: &str = "the step-by-step pull, map and reconciliation run through the one-step \
                       import and the check against the other app; this request is not run";

/// The running detect and what it found.
#[derive(Debug, Default)]
pub(super) struct Stepwise {
    latest: Latest<Result<Outcome<TallyCompanies>, String>>,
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

    /// `true` while the detect runs.
    pub(super) fn running(&self) -> bool {
        self.latest.is_pending()
    }

    /// Takes a finished detect, if there is one, and answers the wizard. The first company found
    /// is chosen, as the mock's `import.wizard-detected` shows.
    pub(super) fn tick(&mut self, wizard: &mut ImportWizard) {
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
