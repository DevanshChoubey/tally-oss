//! The host of the step-by-step path (round s46): it runs the wizard's detect request on the API
//! worker (`Api::find_tally_companies_http`, at the one-step form's host and port) and answers the
//! wizard with the companies found. The chosen company is read and mapped without writing
//! (`Api::prepare_tally_import_http`, the pull step), shown (the map step), and written on Enter
//! (`Api::commit_prepared_import`); the reconcile step is the check against the other app
//! ([`super::check`]); see [`super::ImportWizard::hand_over_pull`].
//!
//! The live read runs with a [`PullWatch`] (per-part counts while it runs) and a cancel token
//! (Esc while reading, round s47). An exported XML file (round s47) is found by its name
//! (`Api::find_in_export_file`) and read and mapped in one go (`Api::prepare_tally_export_file`),
//! with no counts, no cancel and no check afterwards.
//!
//! The wizard's own pull, map, commit and reconcile requests are not run here: the import's API
//! reads and maps in one call, with no per-item report (`design/PARITY-GAPS.md`).
//! Such a request is answered with a failure that says so, never left waiting.

use std::path::PathBuf;
use std::sync::Arc;

use ledgerly_api::{ImportSummary, PreparedImport, PullCounts, PullWatch, TallyCompanies};
use ledgerly_core::{CancelToken, Date, FinancialYear, Outcome, Period, Unsupported};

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
    /// The company is being read and mapped on the worker; [`super::ImportScreen::read_counts`]
    /// says what it has read so far.
    Reading,
    /// Esc was pressed while reading: the request already sent finishes first, then the read
    /// stops. Nothing is written.
    Cancelling,
    /// The read was cancelled; nothing was written. The other app's replies read so far stay in
    /// this folder.
    Cancelled(PathBuf),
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

/// How a read ended, with the folder that keeps the other app's replies.
#[derive(Debug)]
struct ReadDone {
    result: Result<Outcome<PreparedImport>, ReadFail>,
    capture: PathBuf,
}

/// Why a read gave no map.
#[derive(Debug)]
enum ReadFail {
    /// Its cancel token stopped it.
    Cancelled,
    /// It failed, with the reason to show.
    Failed(String),
}

/// The running detect and what it found.
#[derive(Debug, Default)]
pub(super) struct Stepwise {
    latest: Latest<Result<Outcome<TallyCompanies>, String>>,
    read: Latest<ReadDone>,
    /// The running read's cancel token, new for every read.
    cancel: CancelToken,
    /// The counts of the last read, shared with the worker while it reads.
    watch: Option<Arc<PullWatch>>,
    /// The last read was of an exported file (round s47): no counts, no cancel, no check.
    pub(super) from_file: bool,
    write: Latest<Result<Outcome<ImportSummary>, String>>,
    /// The handed-over pull.
    pub(super) pull: StepPull,
    /// The period an import into the open books asks for, from the last detect that answered.
    pub(super) period: Option<Period>,
    /// The end (31 March) of the last financial year chosen on the choose step (round s67);
    /// `None` is the detect's own, the end of the current year. Sent with every read.
    pub(super) last_year: Option<Date>,
    /// The whole period the last detect answered with (the books' beginning to the end of the
    /// current year), which the last-year choice narrows.
    pub(super) detected: Option<Period>,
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
                // Round s47: the offline path (spec 6.7 step 5).
                ImportRequest::Detect {
                    source: ImportSource::Export(path),
                } => {
                    if let Some(worker) = worker {
                        self.start_file(worker, path);
                        Ok(())
                    } else {
                        wizard.detect_result(Err(DetectError::Other(
                            "no company file is open to import into".to_owned(),
                        )))
                    }
                }
                ImportRequest::Pull { .. } => wizard.pull_failed(NOT_RUN.to_owned()),
                ImportRequest::Map { .. } => wizard.map_failed(NOT_RUN.to_owned()),
                ImportRequest::Commit { .. } => wizard.commit_failed(NOT_RUN.to_owned()),
                ImportRequest::Reconcile { .. } => wizard.recon_failed(NOT_RUN.to_owned()),
            };
        }
    }

    fn start(&mut self, worker: &ApiWorker, host: String, port: u16) {
        self.period = None;
        self.last_year = None;
        self.detected = None;
        self.asked = format!("{host}:{port}");
        self.latest.start(worker, move |api| {
            // Round s67: a detect starts from the whole period again.
            api.clear_import_last_year();
            api.find_tally_companies_http(&host, port).map_err(|e| {
                format!("could not list the companies of the other app at {host}:{port}: {e}")
            })
        });
    }

    /// The detect of an exported file: the file, by its name, with the period.
    fn start_file(&mut self, worker: &ApiWorker, path: PathBuf) {
        self.period = None;
        self.last_year = None;
        self.detected = None;
        self.asked = crate::ui::shown_path::shown_path(&path);
        self.latest.start(worker, move |api| {
            api.clear_import_last_year();
            api.find_in_export_file(&path)
                .map_err(|e| format!("could not open the exported file {}: {e}", path.display()))
        });
    }

    /// Reads and maps the exported file at `path`, writing nothing. A file is read in one go,
    /// so there is nothing to count or cancel half way.
    pub(super) fn read_file(&mut self, worker: Option<&ApiWorker>, path: PathBuf) {
        let Some(worker) = worker else {
            self.pull = StepPull::Failed("no company file is open to import into".to_owned());
            return;
        };
        self.pull = StepPull::Reading;
        self.from_file = true;
        self.watch = None;
        let last = self.last_year;
        self.read.start(worker, move |api| {
            let result = chosen_last_year(api, last).and_then(|()| {
                api.prepare_tally_export_file(&path).map_err(|e| {
                    ReadFail::Failed(format!(
                        "could not read the exported file {}: {e}",
                        path.display()
                    ))
                })
            });
            ReadDone {
                result,
                capture: api.tally_capture_folder(),
            }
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
        self.from_file = false;
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        let watch = Arc::new(PullWatch::new());
        self.watch = Some(Arc::clone(&watch));
        let last = self.last_year;
        self.read.start(worker, move |api| {
            let result = chosen_last_year(api, last).and_then(|()| {
                api.prepare_tally_import_http_watched(&host, port, &company, &cancel, &watch)
                    .map_err(|e| {
                        if e.is_cancelled_import() {
                            ReadFail::Cancelled
                        } else {
                            ReadFail::Failed(format!(
                                "could not read \"{company}\" from the other app at {host}:{port}: {e}"
                            ))
                        }
                    })
            });
            ReadDone {
                result,
                capture: api.tally_capture_folder(),
            }
        });
    }

    /// The ends (31 March) of the financial years the choose step offers as the last year, oldest
    /// first: from the year holding the books' beginning to the detect's own end (round s67).
    /// Empty before a detect answered.
    pub(super) fn last_years(&self) -> Vec<Date> {
        let Some(period) = self.detected else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let Ok(mut year) = FinancialYear::containing(period.from()) else {
            return out;
        };
        while let Ok(end) = year.end() {
            if end > period.to() {
                break;
            }
            out.push(end);
            match FinancialYear::april(year.start.year().saturating_add(1)) {
                Ok(next) => year = next,
                Err(_) => break,
            }
        }
        out
    }

    /// Left or Right on the choose step: the last year one earlier (`step` -1) or later (+1),
    /// kept within [`Stepwise::last_years`]. The period shown follows; the read sends it.
    pub(super) fn step_last_year(&mut self, step: i32) {
        let years = self.last_years();
        let Some(detected) = self.detected else {
            return;
        };
        let current = self.last_year.unwrap_or(detected.to());
        let Some(at) = years.iter().position(|d| *d == current) else {
            return;
        };
        let next = if step < 0 {
            at.saturating_sub(1)
        } else {
            (at + 1).min(years.len().saturating_sub(1))
        };
        let Some(&end) = years.get(next) else {
            return;
        };
        self.last_year = (end != detected.to()).then_some(end);
        if let Ok(p) = Period::new(detected.from(), end) {
            self.period = Some(p);
        }
    }

    /// What the last read has read so far, while it runs and after it ended.
    pub(super) fn counts(&self) -> Option<PullCounts> {
        self.watch.as_ref().map(|w| w.counts())
    }

    /// Esc while reading: the read stops before its next request. Nothing else is stopped: the
    /// write is one change and runs to its end.
    pub(super) fn cancel_read(&mut self) {
        if matches!(self.pull, StepPull::Reading) && !self.from_file {
            self.cancel.cancel();
            self.pull = StepPull::Cancelling;
        }
    }

    /// The screen is closing: a read still running stops before its next request.
    pub(super) fn close(&mut self) {
        self.cancel.cancel();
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
        let kept = worker.kept().pull.clone();
        self.write.start(worker, move |api| {
            let done = api
                .commit_prepared_import(prepared)
                .map_err(|e| format!("could not write the import: {e}"));
            if let Ok(Outcome::Value(summary)) = &done {
                kept.finish(summary.clone());
            }
            done
        });
    }

    /// Takes a finished read or write, if there is one. A read that mapped moves the wizard to
    /// the map step.
    fn tick_pull(&mut self, wizard: &mut ImportWizard) {
        let cancelling = matches!(self.pull, StepPull::Cancelling);
        match self.read.poll() {
            None => {}
            // A read that ends after Esc is dropped, whatever it found: the user asked to
            // cancel, and nothing has been written.
            Some(Done::Ready(ReadDone { capture, .. })) if cancelling => {
                self.pull = StepPull::Cancelled(capture);
            }
            Some(Done::Ready(ReadDone {
                result: Ok(Outcome::Value(prepared)),
                ..
            })) => {
                if wizard.hand_over_map().is_ok() {
                    self.pull = StepPull::Mapped(Box::new(prepared));
                }
            }
            Some(Done::Ready(ReadDone {
                result: Ok(Outcome::Unsupported(u)),
                ..
            })) => {
                // The mapping refused it: the map step (step 4) shows the refusal, as the mock's
                // `import.wizard-map-refused`. A wizard that moved on keeps its step.
                let _moved = wizard.hand_over_map();
                self.pull = StepPull::Refused(u);
            }
            Some(Done::Ready(ReadDone {
                result: Err(ReadFail::Cancelled),
                capture,
            })) => self.pull = StepPull::Cancelled(capture),
            Some(Done::Ready(ReadDone {
                result: Err(ReadFail::Failed(message)),
                ..
            })) => self.pull = StepPull::Failed(message),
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
                self.detected = Some(period);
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

/// Sets the API's last year for the read that follows (round s67). A refusal (books that cannot
/// be loaded) fails the read too, so no read runs over another period than the one shown.
fn chosen_last_year(api: &mut ledgerly_api::Api, last: Option<Date>) -> Result<(), ReadFail> {
    let Some(last) = last else {
        api.clear_import_last_year();
        return Ok(());
    };
    match api.set_import_last_year(Some(last)) {
        Ok(Outcome::Value(_)) => Ok(()),
        Ok(Outcome::Unsupported(u)) => Err(ReadFail::Failed(unsupported_text(&u))),
        Err(e) => Err(ReadFail::Failed(format!(
            "could not set the period of the import: {e}"
        ))),
    }
}
