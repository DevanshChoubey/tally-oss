//! The screen: drawing and key handling for the wizard.

use crate::i18n::Tr;
use std::path::PathBuf;

use egui::{Key, Modifiers, RichText, Sense, Stroke, Ui};
use ledgerly_api::MasterBehaviour;
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, DrCr, Outcome, Period, PeriodError, SignedAmount};

use super::check::{CheckRun, CheckState};
use super::direct::{DirectImport, DirectState};
use super::file::{FileImport, FileImportState, FileKind, FilePress, draw_file, state_lines};
use super::file_check::{FileCheckPress, FileCheckRun, FileCheckState, draw_file_check};
use super::left_out::{draw_left_out, draw_summary};
use super::stepwise::{StepPull, Stepwise};
use super::types::{
    DetectState, ImportError, ImportRequest, ImportSource, MapReport, MapState, MapStatus,
    PullProgress, PullStage, PullState, ReconReport, ReconSectionReport, ReconState, RowStatus,
    Step, TALLY_PORT,
};
use super::wizard::ImportWizard;
use crate::screens::kept_import::{BRING_IN_KEY, bring_in_pressed};
use crate::screens::report_view::date_text;
use crate::screens::wire::unsupported_text;
use crate::theme::{RADIUS_M, RADIUS_S, TEXT_BODY, TEXT_H2, TEXT_META, border_width};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, bold_font, kind, para, tokens};
use crate::worker::ApiWorker;
use crate::{AppCtx, KeyHint, Screen, ScreenAction};

// ---------------------------------------------------------------------------------------------
// Display helpers
// ---------------------------------------------------------------------------------------------

/// An amount with Indian grouping and its side, for example `12,34,567.00 Dr`.
#[must_use]
pub fn format_signed_amount(amount: SignedAmount) -> String {
    let side = match amount.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    format!("{} {side}", format_inr(amount.amount))
}

fn format_figure(figure: Option<SignedAmount>, absent: &str) -> String {
    figure.map_or_else(|| absent.to_owned(), format_signed_amount)
}

// ---------------------------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------------------------

/// What the user did in one frame.
#[derive(Clone, Copy)]
enum Click {
    Escape,
    Detect,
    OpenExport,
    Select(usize),
    /// Left (-1) or Right (+1) on the choose step: an earlier or later last year (round s67).
    LastYear(i32),
    StartPull,
    /// After a handed-over pull: run the check against the other app as step 5.
    ToCheck,
    /// Back from the read or the map to the choice.
    HandBack,
    /// Enter on the map: write the import.
    Write,
    /// Print the check shown at step 5.
    PrintCheck,
    /// Cancel the handed-over read (round s47).
    CancelRead,
    Cancel,
    Back,
    ToMap,
    ConfirmMap,
    RetryReconcile,
    Close,
}

/// The import wizard as a screen (spec 6.7).
#[derive(Debug)]
pub struct ImportScreen {
    wizard: ImportWizard,
    export_path: String,
    differences_only: bool,
    notice: Option<String>,
    /// The one-call import path (see the `direct` module).
    direct: DirectImport,
    /// Import from an XML file into the open company (see the `file` module).
    file: FileImport,
    /// The check of the books against the other app (see the `check` module).
    check: CheckRun,
    /// The check of the books against a masters file (see the `file_check` module).
    file_check: FileCheckRun,
    /// The host of the step-by-step path (see the `stepwise` module).
    stepwise: Stepwise,
}

impl ImportScreen {
    /// A wizard screen. `today` picks the financial years on offer.
    ///
    /// # Errors
    /// [`PeriodError::OutOfRange`] when `today` is at the edge of the supported calendar.
    pub fn new(today: Date) -> Result<Self, PeriodError> {
        Ok(ImportScreen {
            wizard: ImportWizard::new(today)?,
            export_path: String::new(),
            differences_only: false,
            notice: None,
            direct: DirectImport::default(),
            file: FileImport::default(),
            check: CheckRun::default(),
            file_check: FileCheckRun::default(),
            stepwise: Stepwise::default(),
        })
    }

    /// The screen as Alt+O opens it: the same screen, scrolled to the import from a file, with the
    /// keyboard in the file path.
    ///
    /// # Errors
    /// As [`ImportScreen::new`].
    pub fn for_file(today: Date) -> Result<Self, PeriodError> {
        let mut screen = Self::new(today)?;
        screen.go_to_file_form();
        Ok(screen)
    }

    /// Scrolls to the import from a file and puts the keyboard in its path, as Alt+O does.
    fn go_to_file_form(&mut self) {
        self.file.reveal = 3;
        self.file.focus_path = true;
        self.file.active = true;
        self.file_check.active = false;
    }

    /// Sets the form of the import from a file: what the file holds, its path, and what to do
    /// with a master that is already in the company.
    pub fn set_file_form(
        &mut self,
        kind: Option<FileKind>,
        path: &str,
        behaviour: Option<MasterBehaviour>,
    ) {
        self.file.kind = kind;
        path.clone_into(&mut self.file.path);
        self.file.behaviour = behaviour;
    }

    /// Answers "Take a backup of the company data before importing" for the import from a file
    /// (`None`: not answered, and the import waits for an answer).
    pub fn set_file_backup(&mut self, backup: Option<bool>) {
        self.file.backup = backup;
    }

    /// Sets "Overwrite voucher when a voucher with same GUID exists" for a transactions file
    /// (No unless set).
    pub fn set_file_overwrite(&mut self, overwrite_same_guid: bool) {
        self.file.vouchers.overwrite_same_guid = overwrite_same_guid;
    }

    /// Starts the import from a file on `worker`. A missing choice, or no worker, is a `Failed`
    /// state and nothing runs. A check against a masters file is forgotten, as the books are about
    /// to change.
    pub fn start_file_import(&mut self, worker: Option<&ApiWorker>) {
        self.file_check.forget();
        self.file.start(worker);
    }

    /// What the import from a file shows now.
    #[must_use]
    pub fn file_state(&self) -> &FileImportState {
        &self.file.state
    }

    /// The import from a file's result as lines of text: the summary line, then every object not
    /// imported, then the objects left as they were and the fields not imported.
    #[must_use]
    pub fn file_lines(&self) -> Vec<String> {
        state_lines(&self.file.state)
    }

    /// The notes of a finished import from a file as the screen draws them: each section's
    /// title key (`import.file.exceptions`, `import.file.ignored`, `import.file.warnings`) with
    /// its rows, a row being the object (left column) and what happened to it (right column).
    /// Empty before an import has finished.
    #[must_use]
    pub fn file_note_rows(&self) -> Vec<(&'static str, Vec<(String, String)>)> {
        match &self.file.state {
            FileImportState::Imported(summary) => super::file::note_sections(summary).to_vec(),
            FileImportState::Idle
            | FileImportState::Running
            | FileImportState::Refused(_)
            | FileImportState::Failed(_) => Vec::new(),
        }
    }

    /// The state machine, for the host to read.
    #[must_use]
    pub fn wizard(&self) -> &ImportWizard {
        &self.wizard
    }

    /// The state machine, for the host to answer requests.
    pub fn wizard_mut(&mut self) -> &mut ImportWizard {
        &mut self.wizard
    }

    /// Takes the work the screen wants done; see [`ImportWizard::take_requests`].
    pub fn take_requests(&mut self) -> Vec<ImportRequest> {
        self.wizard.take_requests()
    }

    /// What the one-call import shows now.
    #[must_use]
    pub fn direct_state(&self) -> &DirectState {
        &self.direct.state
    }

    /// "Look for a running app": lists the companies of the app at the one-step form's host and
    /// port on the worker (`Api::find_tally_companies_http`). A bad host or port is said under
    /// the step and nothing runs.
    pub fn look_for_app(&mut self, worker: Option<&ApiWorker>) {
        let host = self.direct.host.trim().to_owned();
        if host.is_empty() {
            self.notice = Some("enter the host the other app runs on".to_owned());
            return;
        }
        let Ok(port) = self.direct.port.trim().parse::<u16>() else {
            self.notice = Some(format!(
                "\"{}\" is not a port number (1 to 65535)",
                self.direct.port.trim()
            ));
            return;
        };
        let result = self.wizard.start_detect(ImportSource::Live { port });
        self.note_result(result);
        self.stepwise.run(&mut self.wizard, worker, &host);
    }

    /// The period an import into the open books asks for, as the last detect found it: shown on
    /// the choose step in place of a choice of years.
    #[must_use]
    pub fn found_period(&self) -> Option<Period> {
        self.stepwise.period
    }

    /// Sets the step-by-step path's exported file field.
    pub fn set_export_path(&mut self, path: &str) {
        path.clone_into(&mut self.export_path);
    }

    /// Read exported file: the file named in the field is listed to choose (round s47, the
    /// offline path of spec 6.7 step 5), as [`ImportScreen::look_for_app`] lists a running app's
    /// companies.
    pub fn read_export_file(&mut self, worker: Option<&ApiWorker>) {
        let result = self.open_export();
        self.note_result(result);
        let host = self.direct.host.trim().to_owned();
        self.stepwise.run(&mut self.wizard, worker, &host);
    }

    /// Enter on the choose step: the chosen company is read and mapped, writing nothing.
    fn pull_chosen(&mut self, worker: Option<&ApiWorker>) -> Result<(), ImportError> {
        if let ImportSource::Export(path) = self.wizard.source() {
            let path = path.clone();
            let file = self.wizard.hand_over_pull()?;
            self.direct.company.clone_from(&file);
            self.stepwise.read_file(worker, path);
            return Ok(());
        }
        let host = self.direct.host.trim().to_owned();
        let Ok(port) = self.direct.port.trim().parse::<u16>() else {
            self.notice = Some(format!(
                "\"{}\" is not a port number (1 to 65535)",
                self.direct.port.trim()
            ));
            return Ok(());
        };
        let company = self.wizard.hand_over_pull()?;
        // The check at step 5 reads the one-step form's company.
        self.direct.company.clone_from(&company);
        self.stepwise.read(worker, host, port, company);
        Ok(())
    }

    /// Enter after the import was written: step 5, the check against the other app.
    fn check_pulled(&mut self, worker: Option<&ApiWorker>) -> Result<(), ImportError> {
        // A file has no running app to check against (the mock's `import.wizard-file-imported`).
        if !matches!(self.stepwise.pull, StepPull::Imported(_)) || self.stepwise.from_file {
            return Ok(());
        }
        self.wizard.hand_over_reconcile()?;
        // Round s67: step 5 checks the period the read used, to the chosen last year.
        let fields = self.direct.fields();
        self.check.start(fields, worker, self.stepwise.last_year);
        Ok(())
    }

    /// Back from the read or the map to the choice; nothing was written.
    fn hand_back(&mut self) -> Result<(), ImportError> {
        self.wizard.hand_back()?;
        self.stepwise.pull = StepPull::Idle;
        Ok(())
    }

    /// Where the handed-over read and write stand.
    #[must_use]
    pub fn step_pull(&self) -> &StepPull {
        &self.stepwise.pull
    }

    /// What the step-by-step read has read so far: while it runs, and after it ended or was
    /// cancelled (round s47). `None` before the first read.
    #[must_use]
    pub fn read_counts(&self) -> Option<ledgerly_api::PullCounts> {
        self.stepwise.counts()
    }

    /// Sets the form of the one-call import: host, port text and Tally company name.
    pub fn set_direct_form(&mut self, host: &str, port: &str, company: &str) {
        host.clone_into(&mut self.direct.host);
        port.clone_into(&mut self.direct.port);
        company.clone_into(&mut self.direct.company);
    }

    /// Starts the one-call import on `worker`: `Api::import_or_pull_again_tally_http` with the
    /// form's host, port and company. With no worker, or a bad field, the state becomes `Failed`.
    /// A check shown before is forgotten, as the books are about to change.
    pub fn start_direct_import(&mut self, worker: Option<&ApiWorker>) {
        self.check.forget();
        self.file_check.forget();
        self.direct.start(worker);
    }

    /// Sets the form of the check against a masters file: the file's path and the day its
    /// balances are for, as typed.
    pub fn set_file_check_form(&mut self, path: &str, as_of: &str) {
        path.clone_into(&mut self.file_check.path);
        as_of.clone_into(&mut self.file_check.as_of);
    }

    /// Starts the check against the masters file of the form on `worker`. With no worker, or a
    /// bad field, the state becomes `Failed` and nothing runs.
    pub fn start_file_check(&mut self, worker: Option<&ApiWorker>) {
        self.file_check.start(worker);
    }

    /// What the check against a masters file shows now.
    #[must_use]
    pub fn file_check_state(&self) -> &FileCheckState {
        &self.file_check.state
    }

    /// What the check against the other app shows now.
    #[must_use]
    pub fn check_state(&self) -> &CheckState {
        &self.check.state
    }

    /// Starts the check against the other app on `worker` (Alt+R): `Api::check_tally_http` with
    /// the one-step form's host, port and company. With no worker, or a bad field, the state
    /// becomes `Failed`.
    pub fn start_check(&mut self, worker: Option<&ApiWorker>) {
        let fields = self.direct.fields();
        self.check.start(fields, worker, None);
    }

    /// Prints the check shown (Ctrl+P): the preview opens when the pages are laid out. `false`
    /// when no check is shown.
    pub fn print_check(&mut self, worker: Option<&ApiWorker>) -> bool {
        self.check.print(worker)
    }

    /// The pages of the check's print preview, when it is open.
    #[must_use]
    pub fn check_preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.check.preview()
    }

    /// `true` while the check's pages are being laid out (a first print, or an update the
    /// preview asked for).
    #[must_use]
    pub fn check_printing(&self) -> bool {
        self.check.printing()
    }

    /// Replaces the save dialog of the check's print preview (tests).
    pub fn set_check_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.check.set_picker(picker);
    }

    /// Takes the finished answers (import, file import, check, print), if there are any.
    pub fn tick(&mut self) {
        self.stepwise.tick(&mut self.wizard);
        self.direct.tick();
        self.file.tick();
        self.check.tick(None);
        self.file_check.tick();
    }

    /// `true` while an import, a file import or a check runs.
    fn busy(&self) -> bool {
        self.direct.state == DirectState::Running
            || self.stepwise.running()
            || self.file.state == FileImportState::Running
            || self.check.state == CheckState::Running
            || self.file_check.running()
    }

    /// The last refusal shown under the step, if any.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    fn note_result(&mut self, result: Result<(), ImportError>) {
        self.notice = result.err().map(|e| e.to_string());
    }

    fn open_export(&mut self) -> Result<(), ImportError> {
        let text = self.export_path.trim();
        if text.is_empty() {
            return Err(ImportError::NoExportPath);
        }
        let path = PathBuf::from(text);
        self.wizard.start_detect(ImportSource::Export(path))
    }

    fn apply(&mut self, click: Click, worker: Option<&ApiWorker>) -> ScreenAction {
        let result = match click {
            Click::Escape => return self.escape(),
            Click::Close => return self.leave(),
            Click::Detect => {
                self.look_for_app(worker);
                return ScreenAction::Stay;
            }
            Click::OpenExport => {
                self.read_export_file(worker);
                return ScreenAction::Stay;
            }
            Click::Select(i) => self.wizard.select_company(i),
            Click::LastYear(step) => {
                self.stepwise.step_last_year(step);
                Ok(())
            }
            Click::StartPull => self.pull_chosen(worker),
            Click::ToCheck => self.check_pulled(worker),
            Click::HandBack => self.hand_back(),
            Click::Write => {
                self.file_check.forget();
                self.stepwise.write(worker);
                Ok(())
            }
            Click::PrintCheck => {
                self.check.print(worker);
                Ok(())
            }
            Click::CancelRead => {
                self.stepwise.cancel_read();
                Ok(())
            }
            Click::Cancel => self.wizard.cancel(),
            Click::Back => self.wizard.back(),
            Click::ToMap => self.wizard.continue_to_map(),
            Click::ConfirmMap => self.wizard.confirm_map(),
            Click::RetryReconcile => self.wizard.retry_reconcile(),
        };
        self.note_result(result);
        ScreenAction::Stay
    }

    fn leave(&mut self) -> ScreenAction {
        if self.wizard.can_leave() {
            self.wizard.close();
            self.stepwise.close();
            self.file_check.forget();
            ScreenAction::Pop
        } else {
            self.notice =
                Some("wait: this step cannot be interrupted; cancel the pull instead".to_owned());
            ScreenAction::Stay
        }
    }

    fn escape(&mut self) -> ScreenAction {
        if self.file_check.running() {
            // The first Esc cancels the check; the next one, once it has stopped, leaves.
            self.file_check.cancel();
            return ScreenAction::Stay;
        }
        let handed = self.wizard.handed_over();
        match self.wizard.step() {
            // The mock's `import.wizard-detected`: Esc goes back to Detect.
            Step::ChooseCompany => {
                let result = self.wizard.back();
                self.note_result(result);
                return ScreenAction::Stay;
            }
            Step::Pull | Step::Map if handed => match self.stepwise.pull {
                // Round s47: Esc while reading cancels it (the mock's
                // `import.wizard-pulling`). The write is one change and runs to its end, and a
                // cancel waits for the request already sent.
                StepPull::Reading => {
                    self.stepwise.cancel_read();
                    return ScreenAction::Stay;
                }
                StepPull::Cancelling | StepPull::Writing => return ScreenAction::Stay,
                StepPull::Imported(_) => return self.leave(),
                StepPull::Idle
                | StepPull::Mapped(_)
                | StepPull::Refused(_)
                | StepPull::Failed(_)
                | StepPull::Cancelled(_)
                | StepPull::WriteRefused(_)
                | StepPull::WriteFailed(_) => {
                    let result = self.hand_back();
                    self.note_result(result);
                    return ScreenAction::Stay;
                }
            },
            Step::Detect | Step::Pull | Step::Map | Step::Reconcile => {}
        }
        if matches!(self.wizard.pull_state(), PullState::Running(_)) {
            let result = self.wizard.cancel();
            self.note_result(result);
            ScreenAction::Stay
        } else {
            self.leave()
        }
    }
}

impl ImportScreen {
    /// The step-by-step source is an exported file.
    fn is_file(&self) -> bool {
        matches!(self.wizard.source(), ImportSource::Export(_))
    }

    /// Brings in the vouchers the last file import left out as look-alikes (Alt+B, or the button).
    pub fn bring_in_file_repeats(&mut self, worker: Option<&ApiWorker>) {
        self.file_check.forget();
        self.file.bring_in_repeats(worker);
    }

    /// Enter imports (the file while the file form is where the user works, else the one-step
    /// import), or checks the masters file while that form is; Ctrl+O chooses that form's file, Alt+R checks the books against the other app and Ctrl+P
    /// prints the check shown. None of them acts while the check's print preview is open.
    fn import_keys(&mut self, ui: &Ui, ctx: &AppCtx, clicks: &mut Vec<Click>) {
        if self.check.preview_open() {
            return;
        }
        if self.wizard_keys(ui, clicks) {
            return;
        }
        let can_import =
            self.wizard.step() == Step::Detect && !self.busy() && !self.check.preview_open();
        if !can_import {
            return;
        }
        let checked = matches!(self.check.state, CheckState::Checked(_));
        let (enter, open, check, print) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                ctx.api.is_some() && i.consume_key(Modifiers::COMMAND, Key::O),
                ctx.api.is_some() && i.consume_key(Modifiers::ALT, Key::R),
                checked && i.consume_key(Modifiers::COMMAND, Key::P),
            )
        });
        if enter && self.file_check.active {
            self.start_file_check(ctx.api.as_ref());
        } else if enter && self.file.active {
            self.start_file_import(ctx.api.as_ref());
        } else if enter {
            self.start_direct_import(ctx.api.as_ref());
        }
        if self.file.has_repeats() && bring_in_pressed(ui) {
            self.bring_in_file_repeats(ctx.api.as_ref());
        }
        if check {
            self.start_check(ctx.api.as_ref());
        }
        if print {
            self.check.print(ctx.api.as_ref());
        }
        if open && self.file_check.active {
            self.file_check.choose_file();
        } else if open {
            self.file.active = true;
            self.file.choose_file();
        }
    }

    /// The keys of the step-by-step path after Detect: Enter, Up and Down on the choose step;
    /// Enter after a pull that imported; Ctrl+P on the check at step 5. Returns `true` when the
    /// wizard is past Detect, so the one-step keys do not act.
    fn wizard_keys(&self, ui: &Ui, clicks: &mut Vec<Click>) -> bool {
        let handed = self.wizard.handed_over();
        match self.wizard.step() {
            Step::Detect => return false,
            Step::ChooseCompany => {
                let count = self.wizard.companies().len();
                let at = self.wizard.selected();
                let (enter, down, up, left, right) = ui.ctx().input_mut(|i| {
                    (
                        i.consume_key(Modifiers::NONE, Key::Enter),
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                        i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                        i.consume_key(Modifiers::NONE, Key::ArrowRight),
                    )
                });
                // Round s67 (mock `import.wizard-last-year`): Left and Right choose the last year.
                if left {
                    clicks.push(Click::LastYear(-1));
                }
                if right {
                    clicks.push(Click::LastYear(1));
                }
                if down {
                    let next = at.map_or(0, |i| (i + 1).min(count.saturating_sub(1)));
                    clicks.push(Click::Select(next));
                }
                if up {
                    clicks.push(Click::Select(at.map_or(0, |i| i.saturating_sub(1))));
                }
                if enter {
                    clicks.push(Click::StartPull);
                }
            }
            Step::Map if handed => {
                let enter = match self.stepwise.pull {
                    StepPull::Mapped(_) => Some(Click::Write),
                    StepPull::Imported(_) if !self.stepwise.from_file => Some(Click::ToCheck),
                    StepPull::Imported(_)
                    | StepPull::Idle
                    | StepPull::Reading
                    | StepPull::Cancelling
                    | StepPull::Cancelled(_)
                    | StepPull::Refused(_)
                    | StepPull::Failed(_)
                    | StepPull::Writing
                    | StepPull::WriteRefused(_)
                    | StepPull::WriteFailed(_) => None,
                };
                if let Some(click) = enter
                    && ui
                        .ctx()
                        .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
                {
                    clicks.push(click);
                }
            }
            Step::Reconcile if handed => {
                let checked = matches!(self.check.state, CheckState::Checked(_));
                if checked
                    && ui
                        .ctx()
                        .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::P))
                {
                    clicks.push(Click::PrintCheck);
                }
            }
            Step::Pull | Step::Map | Step::Reconcile => {}
        }
        true
    }

    /// The key bar's name past Detect, as the mock's wizard states name it.
    fn wizard_bar_name(&self, tr: &Tr) -> Option<String> {
        let handed = self.wizard.handed_over();
        match self.wizard.step() {
            Step::ChooseCompany => Some(tr.lit("Choose a company")),
            Step::Pull | Step::Map if handed => Some(match self.stepwise.pull {
                StepPull::Imported(_) => tr.lit("Imported"),
                StepPull::Mapped(_)
                | StepPull::Refused(_)
                | StepPull::WriteRefused(_)
                | StepPull::WriteFailed(_) => tr.lit("Map"),
                StepPull::Writing => tr.t("import.key_bar_running"),
                StepPull::Cancelling => tr.lit("Cancelling"),
                StepPull::Cancelled(_) => tr.lit("Read cancelled"),
                StepPull::Idle | StepPull::Reading | StepPull::Failed(_) => tr.lit("Reading"),
            }),
            Step::Reconcile if handed => Some(if self.check.state == CheckState::Running {
                tr.t("import.check.key_bar_running")
            } else {
                tr.t("import.check.key")
            }),
            Step::Detect | Step::Pull | Step::Map | Step::Reconcile => None,
        }
    }

    /// The key bar past Detect, as the mock's `import.wizard-*` states show it.
    fn wizard_hints(&self, tr: &Tr) -> Option<Vec<KeyHint>> {
        let handed = self.wizard.handed_over();
        let esc_done = KeyHint::new("Esc", tr.lit("Done"));
        match self.wizard.step() {
            Step::ChooseCompany => {
                let mut hints = vec![
                    KeyHint::new(
                        "Enter",
                        tr.lit(if self.is_file() {
                            "Read this file"
                        } else {
                            "Pull this company"
                        }),
                    ),
                    KeyHint::new("Up/Down", tr.lit("Choose")),
                ];
                // Round s67: only when the books begin before the current year.
                if self.stepwise.last_years().len() > 1 {
                    hints.push(KeyHint::new("Left/Right", tr.lit("Last year")));
                }
                hints.push(KeyHint::new("Esc", tr.t("chrome.back")));
                Some(hints)
            }
            Step::Pull | Step::Map if handed => Some(match self.stepwise.pull {
                StepPull::Reading if self.stepwise.from_file => Vec::new(),
                StepPull::Reading => vec![KeyHint::new("Esc", tr.lit("Cancel"))],
                StepPull::Idle | StepPull::Cancelling | StepPull::Writing => Vec::new(),
                StepPull::Mapped(_) => vec![
                    KeyHint::new("Enter", tr.lit("Import")),
                    KeyHint::new("Esc", tr.t("chrome.back")),
                ],
                StepPull::Imported(_) if self.stepwise.from_file => vec![esc_done],
                StepPull::Imported(_) => {
                    vec![KeyHint::new("Enter", tr.t("import.check.key")), esc_done]
                }
                StepPull::Cancelled(_)
                | StepPull::Refused(_)
                | StepPull::Failed(_)
                | StepPull::WriteRefused(_)
                | StepPull::WriteFailed(_) => vec![KeyHint::new("Esc", tr.t("chrome.back"))],
            }),
            Step::Reconcile if handed => Some(match self.check.state {
                CheckState::Running => Vec::new(),
                CheckState::Checked(_) => {
                    vec![KeyHint::new("Ctrl+P", tr.t("import.check.print")), esc_done]
                }
                CheckState::Idle | CheckState::Refused(_) | CheckState::Failed(_) => {
                    vec![esc_done]
                }
            }),
            Step::Detect | Step::Pull | Step::Map | Step::Reconcile => None,
        }
    }

    /// Everything inside the screen's scroll area: the head, the step bar and the current step.
    fn body(&mut self, ui: &mut Ui, ctx: &AppCtx, clicks: &mut Vec<Click>) {
        let width = ui.available_width().min(COLUMN_MAX_WIDTH);
        ui.vertical(|ui| {
            ui.set_max_width(width);
            let sub = if self.wizard.step() == Step::Detect {
                crate::i18n::lit("Bring your masters and vouchers in from another accounting app. Everything is read on this computer, and a report shows what moved.")
            } else {
                // The mock's `import.wizard-*` heads: "Step N of 5 · <step> · ...".
                crate::i18n::tf(
                    "import.wizard.sub",
                    &[
                        ("n", &step_number(self.wizard.step()).to_string()),
                        ("step", &crate::i18n::lit(self.wizard.step().label())),
                    ],
                )
            };
            page_head(ui, &crate::i18n::lit("Import from another app"), Some(&sub), |_| {});
            ui.set_width(ui.available_width());
            draw_steps(ui, &self.wizard);
            ui.add_space(14.0);
            match self.wizard.step() {
                Step::Detect => self.detect_step(ui, ctx, clicks),
                Step::ChooseCompany => {
                    panel(ui, |ui| draw_choose(ui, &self.wizard, &self.stepwise, clicks));
                }
                Step::Pull | Step::Map if self.wizard.handed_over() => {
                    let company = self.direct.company.as_str();
                    let counts = self.stepwise.counts().unwrap_or_default();
                    let from_file = self.stepwise.from_file;
                    panel(ui, |ui| {
                        draw_handed_pull(
                            ui,
                            company,
                            &self.stepwise.pull,
                            &counts,
                            from_file,
                            clicks,
                        );
                    });
                }
                Step::Reconcile if self.wizard.handed_over() => {
                    panel(ui, |ui| draw_handed_check(ui, &self.check, clicks));
                }
                Step::Pull => draw_pull(ui, &self.wizard, clicks),
                Step::Map => draw_map(ui, &self.wizard, clicks),
                Step::Reconcile => {
                    draw_reconcile(ui, &self.wizard, &mut self.differences_only, clicks);
                }
            }
            if let Some(text) = &self.notice {
                ui.add_space(12.0);
                note(ui, NoteKind::Bad, text);
            }
        });
    }

    /// The first step: the one-step import, the file import, then the step-by-step panel.
    fn detect_step(&mut self, ui: &mut Ui, ctx: &AppCtx, clicks: &mut Vec<Click>) {
        let no_company = ctx.api.is_none();
        if no_company {
            note(
                ui,
                NoteKind::Warn,
                &crate::i18n::lit(
                    "No company is open yet. An import fills an empty company file, so create a company first (Company setup), then come back here.",
                ),
            );
            ui.add_space(8.0);
            if button(
                ui,
                &crate::i18n::lit("Back to setup"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicks.push(Click::Close);
            }
            ui.add_space(14.0);
        }
        let direct = draw_direct(ui, &mut self.direct, &self.check, !no_company);
        if direct.used {
            // The user is in the one-step form now: Enter is its import again.
            self.file.active = false;
            self.file_check.active = false;
        }
        match direct.press {
            DirectPress::None => {}
            DirectPress::Import => self.start_direct_import(ctx.api.as_ref()),
            DirectPress::Check => self.start_check(ctx.api.as_ref()),
            DirectPress::Print => {
                self.check.print(ctx.api.as_ref());
            }
        }
        ui.add_space(12.0);
        // The panel sets `active` when it is used, so the form used last keeps Enter.
        let was_active = std::mem::take(&mut self.file.active);
        let press = panel(ui, |ui| {
            draw_file(ui, &mut self.file, !no_company, choice_row)
        });
        match press {
            FilePress::None => {}
            FilePress::Import => self.start_file_import(ctx.api.as_ref()),
            FilePress::BringIn => self.bring_in_file_repeats(ctx.api.as_ref()),
            FilePress::Choose => {
                self.file.active = true;
                self.file.choose_file();
            }
        }
        if self.file.active {
            self.file_check.active = false;
        } else {
            self.file.active = was_active;
        }
        ui.add_space(12.0);
        self.file_check_panel(ui, ctx, no_company);
        ui.add_space(12.0);
        let can_look = !no_company && !self.busy();
        draw_detect(ui, &self.wizard, &mut self.export_path, can_look, clicks);
    }

    /// The check against a masters file, under the import from a file.
    fn file_check_panel(&mut self, ui: &mut Ui, ctx: &AppCtx, no_company: bool) {
        let usable = !no_company && (!self.busy() || self.file_check.running());
        let was_active = std::mem::take(&mut self.file_check.active);
        let press = panel(ui, |ui| {
            draw_file_check(ui, &mut self.file_check, usable, labelled_field)
        });
        if self.file_check.active || press != FileCheckPress::None {
            self.file_check.active = true;
            self.file.active = false;
        } else {
            self.file_check.active = was_active;
        }
        match press {
            FileCheckPress::None => {}
            FileCheckPress::Choose => self.file_check.choose_file(),
            FileCheckPress::Check => self.start_file_check(ctx.api.as_ref()),
            FileCheckPress::Cancel => self.file_check.cancel(),
        }
    }
}

/// The widest the screen gets, as the setup wizard's card.
const COLUMN_MAX_WIDTH: f32 = 980.0;

impl Screen for ImportScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("import.title")
    }

    fn reopen(&mut self, action: crate::keymap::Action) -> bool {
        if action == crate::keymap::Action::ImportFile {
            self.go_to_file_form();
            true
        } else {
            false
        }
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        if let Some(name) = self.wizard_bar_name(tr) {
            return name;
        }
        if self.check.state == CheckState::Running || self.file_check.running() {
            tr.t("import.check.key_bar_running")
        } else if self.busy() {
            tr.t("import.key_bar_running")
        } else if self.check.preview_open() {
            tr.lit("Print preview")
        } else {
            self.title(tr)
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.check.preview_open() {
            // index.html:2547, the preview's key bar.
            return vec![
                KeyHint::new("P", tr.lit("Print")),
                KeyHint::new("Ctrl+P", tr.lit("Save as PDF")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        if let Some(hints) = self.wizard_hints(tr) {
            return hints;
        }
        match self.file_check.state {
            FileCheckState::Running => {
                return vec![KeyHint::new("Esc", tr.t("import.file_check.cancel"))];
            }
            FileCheckState::Cancelling => return Vec::new(),
            FileCheckState::Idle
            | FileCheckState::Cancelled
            | FileCheckState::Checked(_)
            | FileCheckState::Refused(_)
            | FileCheckState::Failed(_) => {}
        }
        if self.busy() {
            return vec![KeyHint::new("Esc", tr.t("chrome.back"))];
        }
        // Enter imports the file while the file form is where the user works (`import_keys`).
        let enter = if self.file_check.active {
            tr.t("import.file_check.run")
        } else if self.file.active {
            tr.t("import.file.run")
        } else {
            tr.t("import.key_import")
        };
        let mut hints = vec![
            KeyHint::new("Enter", enter),
            KeyHint::new("Alt+R", tr.t("import.check.key")),
        ];
        if matches!(self.check.state, CheckState::Checked(_)) {
            hints.push(KeyHint::new("Ctrl+P", tr.t("import.check.print")));
        }
        if self.file.has_repeats() {
            hints.push(KeyHint::new(BRING_IN_KEY, tr.t("import.bring_in_key")));
        }
        hints.push(KeyHint::new("Ctrl+O", tr.t("import.file.choose")));
        hints.push(KeyHint::new("Esc", tr.t("chrome.back")));
        hints
    }

    fn cursor_label(&self, ctx: &AppCtx) -> Option<String> {
        if matches!(self.wizard.step(), Step::Pull | Step::Map) && self.wizard.handed_over() {
            return Some(match &self.stepwise.pull {
                StepPull::Imported(summary) => summary
                    .to_string()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                StepPull::Idle | StepPull::Reading => crate::i18n::lit("Reading and mapping..."),
                StepPull::Cancelling => crate::i18n::lit("Cancelling"),
                StepPull::Cancelled(_) => crate::i18n::lit("Read cancelled"),
                StepPull::Writing => crate::i18n::lit("Importing..."),
                StepPull::Mapped(_)
                | StepPull::Refused(_)
                | StepPull::Failed(_)
                | StepPull::WriteRefused(_)
                | StepPull::WriteFailed(_) => crate::i18n::lit("What the import writes"),
            });
        }
        if self.wizard.step() == Step::ChooseCompany {
            return self
                .wizard
                .selected()
                .and_then(|i| self.wizard.companies().get(i))
                .cloned();
        }
        if let Some(text) = self.check.state.text() {
            return text.lines().next().map(str::to_owned);
        }
        if let Some(text) = self.file_check.state.text() {
            return text.lines().next().map(str::to_owned);
        }
        if let Some(text) = self.direct.state.text() {
            return text.lines().next().map(str::to_owned);
        }
        if let Some(line) = state_lines(&self.file.state).into_iter().next() {
            return Some(line);
        }
        Some(if ctx.api.is_none() {
            "No company is open yet.".to_owned()
        } else {
            "Import in one step".to_owned()
        })
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.file.take_over(ctx.api.as_ref());
        self.direct.take_over(ctx.api.as_ref());
        self.tick();
        self.check.tick(ctx.api.as_ref());
        if self.busy() || self.check.preview_open() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        // The print preview takes the screen and its keys (Ctrl+P saves, Enter updates, Esc
        // closes), so neither Enter nor Esc reaches the import below it.
        if self.check.show_preview(ui) {
            return ScreenAction::Stay;
        }
        let mut clicks = Vec::new();
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            clicks.push(Click::Escape);
        }
        self.import_keys(ui, ctx, &mut clicks);
        // The screen scrolls: the file import's result sits under two forms, below the fold of a
        // short window (S22).
        egui::ScrollArea::vertical()
            .id_salt("import-screen")
            .auto_shrink([false, false])
            .show(ui, |ui| self.body(ui, ctx, &mut clicks));
        let mut action = ScreenAction::Stay;
        for click in clicks {
            if matches!(action, ScreenAction::Pop) {
                break;
            }
            action = self.apply(click, ctx.api.as_ref());
        }
        action
    }
}

fn step_number(step: Step) -> usize {
    Step::ALL
        .iter()
        .position(|s| *s == step)
        .map_or(0, |p| p.saturating_add(1))
}

/// The step line: each step's number in bold and its name, in a row with 18 px between them, as
/// the mock's `SCREENS.import` draws them (an ordered list, the current step marked). The
/// current step is in the ink colour, the others in `text-2`.
#[expect(clippy::float_arithmetic, reason = "laying five steps along a row")]
fn draw_steps(ui: &mut Ui, wizard: &ImportWizard) {
    let t = tokens(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), Sense::hover());
    let mut x = rect.left();
    for (i, step) in Step::ALL.iter().enumerate() {
        let current = *step == wizard.step();
        let done = step_number(*step) < step_number(wizard.step());
        let ink = if current { t.text } else { t.text_2 };
        // A finished step shows a check mark in place of its number (mock `import.wizard-*`).
        let number = if done {
            let r = egui::Rect::from_min_size(
                egui::pos2(x, rect.center().y - 7.0),
                egui::vec2(14.0, 14.0),
            );
            crate::ui::icon::paint(ui.painter(), r, Icon::Check, ink);
            r
        } else {
            ui.painter().text(
                egui::pos2(x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                step_number(*step).to_string(),
                bold_font(ui, TEXT_BODY),
                ink,
            )
        };
        let label = ui.painter().text(
            egui::pos2(number.right() + 4.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            crate::i18n::lit(step.label()),
            egui::FontId::proportional(TEXT_BODY),
            ink,
        );
        let name = format!(
            "Step {} of {}: {}",
            i + 1,
            Step::ALL.len(),
            crate::i18n::lit(step.label())
        );
        let r = ui.interact(
            egui::Rect::from_min_max(
                egui::pos2(x, rect.top()),
                egui::pos2(label.right(), rect.bottom()),
            ),
            ui.scope_id().with(("import-step", i)),
            Sense::hover(),
        );
        a11y::name_selected(ui, &r, egui::Role::ListItem, current, &name);
        x = label.right() + 18.0;
    }
}

/// A section heading inside the card (`h2`).
fn heading(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(
        RichText::new(text)
            .font(bold_font(ui, TEXT_H2))
            .color(t.text),
    );
    ui.add_space(2.0);
}

/// A muted line under a heading.
fn meta(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    para(ui, text, TEXT_META, t.text_2);
    ui.add_space(8.0);
}

/// A bordered panel inside the card, filled with the second surface.
fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = tokens(ui);
    let bw = border_width(kind(ui));
    egui::Frame::new()
        .fill(t.surface_2)
        .stroke(Stroke::new(bw, t.border))
        .corner_radius(RADIUS_M)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A field: the label above, then the text box the full width of the column. Returns whether
/// the field has the keyboard.
fn labelled_field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, enabled: bool) -> bool {
    let t = tokens(ui);
    ui.add_space(4.0);
    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
    ui.add_enabled_ui(enabled, |ui| {
        a11y::text_edit(
            ui,
            label,
            crate::ui::form::line(text)
                .hint_text(hint)
                .desired_width(ui.available_width()),
        )
        .has_focus()
    })
    .inner
}

/// What the user did in the one-step form this frame.
struct DirectUse {
    /// The button pressed, if any.
    press: DirectPress,
    /// Worked in the form: one of its fields has the keyboard, or Import was pressed.
    used: bool,
}

/// A button of the one-step card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirectPress {
    /// None was pressed.
    None,
    /// Import the company.
    Import,
    /// Check against the other app.
    Check,
    /// Print the check.
    Print,
}

/// A secondary or primary kit button that may be disabled. Returns `true` when clicked.
fn kit_button(
    ui: &mut Ui,
    label: &str,
    key: Option<&str>,
    kind_of: ButtonKind,
    enabled: bool,
) -> bool {
    ui.add_enabled_ui(enabled, |ui| button(ui, label, key, kind_of))
        .inner
        .clicked()
}

fn draw_detect(
    ui: &mut Ui,
    wizard: &ImportWizard,
    export_path: &mut String,
    can_look: bool,
    clicks: &mut Vec<Click>,
) {
    panel(ui, |ui| {
        heading(ui, &crate::i18n::lit("Step by step, with a report"));
        meta(
            ui,
            &crate::i18n::tf("import.looks_for_app", &[("port", &TALLY_PORT.to_string())]),
        );
        let usable = can_look && *wizard.detect_state() != DetectState::Checking;
        if kit_button(
            ui,
            &crate::i18n::lit("Look for a running app"),
            None,
            ButtonKind::Secondary,
            usable,
        ) {
            clicks.push(Click::Detect);
        }
        meta(
            ui,
            &crate::i18n::lit("Uses the host and port of the one-step form above."),
        );
        // Round s47: the offline path (spec 6.7 step 5), the mock's `import.wizard-file-chosen`.
        labelled_field(
            ui,
            &crate::i18n::lit("Exported XML file"),
            export_path,
            &crate::i18n::lit("path of the exported file"),
            can_look,
        );
        ui.add_space(8.0);
        if kit_button(
            ui,
            &crate::i18n::lit("Read exported file"),
            None,
            ButtonKind::Secondary,
            usable && !export_path.trim().is_empty(),
        ) {
            clicks.push(Click::OpenExport);
        }
        meta(
            ui,
            &crate::i18n::lit(
                "A file the other app exported with its masters and vouchers (a transactions export with its dependent masters), read with the same rules as a running app.",
            ),
        );
        match wizard.detect_state() {
            DetectState::NotChecked | DetectState::Found => {}
            DetectState::Checking => {
                note(
                    ui,
                    NoteKind::Info,
                    &crate::i18n::lit("Looking for companies..."),
                );
            }
            DetectState::NotRunning { port } => {
                note(
                    ui,
                    NoteKind::Bad,
                    &format!(
                        "The other app is not running or not accepting connections on port {port}. Start it, enable its XML interface, and try again."
                    ),
                );
            }
            DetectState::Failed(reason) => {
                note(
                    ui,
                    NoteKind::Bad,
                    &crate::i18n::tf("s111.import.error", &[("reason", reason.as_ref())]),
                );
            }
        }
    });
}

/// The one-call import form.
fn draw_direct(
    ui: &mut Ui,
    direct: &mut DirectImport,
    check: &CheckRun,
    can_run: bool,
) -> DirectUse {
    let mut pressed = false;
    let mut focused = false;
    let mut checked = false;
    let mut print = false;
    panel(ui, |ui| {
        heading(ui, &crate::i18n::lit("Import in one step"));
        meta(
            ui,
            &crate::i18n::lit(
                "Reads the whole company from a running app into the open, empty company file. If the open company came from an earlier import from that app, it is read again instead: what changed there replaces the books' copy, after a backup.",
            ),
        );
        meta(ui, &crate::i18n::t("import.check.meta"));
        // Plain rows, not an `egui::Grid`: a grid's first layout asks egui to run the frame again,
        // and the second pass would no longer see a key (Esc) the first pass consumed.
        ui.columns(3, |cols| {
            if let [host, port, company] = cols {
                focused |= labelled_field(
                    host,
                    &crate::i18n::lit("Host"),
                    &mut direct.host,
                    "",
                    can_run,
                );
                focused |= labelled_field(
                    port,
                    &crate::i18n::lit("Port"),
                    &mut direct.port,
                    "",
                    can_run,
                );
                focused |= labelled_field(
                    company,
                    &crate::i18n::lit("Company in the other app"),
                    &mut direct.company,
                    &crate::i18n::lit("its exact name"),
                    can_run,
                );
            }
        });
        ui.add_space(10.0);
        let running = direct.state == DirectState::Running || check.state == CheckState::Running;
        (pressed, checked) = direct_buttons(ui, can_run && !running);
        // A check shown (or running) takes the import's place under the buttons, as in the mock.
        let import_text = direct
            .state
            .text()
            .filter(|_| check.state == CheckState::Idle);
        if let Some(text) = import_text {
            ui.add_space(10.0);
            match &direct.state {
                DirectState::Failed(_) | DirectState::Refused(_) => {
                    note(ui, NoteKind::Bad, &text);
                }
                DirectState::Imported(summary) => draw_summary(ui, summary),
                DirectState::Idle | DirectState::Running => {
                    note(ui, NoteKind::Info, &text);
                }
            }
        }
        print = draw_check(ui, check);
    });
    let press = if pressed {
        DirectPress::Import
    } else if checked {
        DirectPress::Check
    } else if print {
        DirectPress::Print
    } else {
        DirectPress::None
    };
    DirectUse {
        press,
        used: pressed || focused,
    }
}

/// Import the company and Check against the other app, both disabled unless `usable`: which was
/// pressed.
fn direct_buttons(ui: &mut Ui, usable: bool) -> (bool, bool) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(usable, |ui| {
            let import = button_icon(
                ui,
                Some(Icon::Upload),
                &crate::i18n::lit("Import the company"),
                None,
                ButtonKind::Primary,
            )
            .clicked();
            let check = button(
                ui,
                &crate::i18n::t("import.check.key"),
                Some("Alt+R"),
                ButtonKind::Secondary,
            )
            .clicked();
            (import, check)
        })
        .inner
    })
    .inner
}

/// The check's result under the one-step form: the engine's text, then Print the check and what
/// the print said. Returns `true` when Print the check was pressed. A check that found no
/// difference in any year, with every section compared, is the only one shown as good.
fn draw_check(ui: &mut Ui, check: &CheckRun) -> bool {
    let Some(text) = check.state.text() else {
        return false;
    };
    ui.add_space(10.0);
    note(ui, check_kind(&check.state), &text);
    let mut print = false;
    if matches!(check.state, CheckState::Checked(_)) {
        ui.add_space(8.0);
        print = button(
            ui,
            &crate::i18n::t("import.check.print"),
            Some("Ctrl+P"),
            ButtonKind::Secondary,
        )
        .clicked();
    }
    draw_print_notice(ui, check);
    print
}

/// How the check's text is shown: good only when it found no difference anywhere.
fn check_kind(state: &CheckState) -> NoteKind {
    match state {
        CheckState::Checked(c) if c.is_green() => NoteKind::Ok,
        CheckState::Checked(_) => NoteKind::Warn,
        CheckState::Failed(_) | CheckState::Refused(_) => NoteKind::Bad,
        CheckState::Idle | CheckState::Running => NoteKind::Info,
    }
}

/// What the print of the check said last, under it.
fn draw_print_notice(ui: &mut Ui, check: &CheckRun) {
    match &check.notice {
        Some(crate::screens::report_view::Notice::Info(said)) => {
            ui.add_space(8.0);
            note(ui, NoteKind::Ok, said);
        }
        Some(crate::screens::report_view::Notice::Error(said)) => {
            ui.add_space(8.0);
            note(ui, NoteKind::Bad, said);
        }
        None => {}
    }
}

/// One company of the list: a row that shows the accent when chosen.
fn choice_row(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let t = tokens(ui);
    let bw = border_width(kind(ui));
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), Sense::click());
    let (fill, stroke) = if selected {
        (t.accent_soft, Stroke::new(bw + 1.0, t.accent))
    } else {
        (t.surface, Stroke::new(bw, t.border))
    };
    ui.painter().rect_filled(rect, RADIUS_S, fill);
    ui.painter()
        .rect_stroke(rect, RADIUS_S, stroke, egui::StrokeKind::Inside);
    let font = if selected {
        bold_font(ui, TEXT_BODY)
    } else {
        egui::FontId::proportional(TEXT_BODY)
    };
    let ink = if selected { t.accent_ink } else { t.text };
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        ink,
    );
    a11y::name_selected(ui, &response, egui::Role::RadioButton, selected, text);
    a11y::focus_ring(ui, &response, rect);
    response
}

/// Back at the left and the primary action at the right.
fn nav(
    ui: &mut Ui,
    back: Option<Click>,
    forward: Option<(&str, Click, bool)>,
    clicks: &mut Vec<Click>,
) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if let Some(click) = back
            && button(ui, "Back", None, ButtonKind::Secondary).clicked()
        {
            clicks.push(click);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some((label, click, enabled)) = forward
                && kit_button(ui, label, None, ButtonKind::Primary, enabled)
            {
                clicks.push(click);
            }
        });
    });
}

/// Step 2 as the mock's `import.wizard-detected`: the companies found, the period the import
/// uses (from the books' beginning, to the end of the last year chosen with Left and Right, the
/// mock's `import.wizard-last-year`), Pull this company and Back.
fn draw_choose(ui: &mut Ui, wizard: &ImportWizard, found: &Stepwise, clicks: &mut Vec<Click>) {
    let file = matches!(wizard.source(), ImportSource::Export(_));
    let key = if file {
        "import.wizard.in_file"
    } else {
        "import.wizard.companies_at"
    };
    heading(ui, &crate::i18n::tf(key, &[("at", &found.asked)]));
    ui.add_space(6.0);
    for (i, name) in wizard.companies().iter().enumerate() {
        if choice_row(ui, name.as_str(), wizard.selected() == Some(i)).clicked() {
            clicks.push(Click::Select(i));
        }
        ui.add_space(4.0);
    }
    if let Some(period) = found.period {
        ui.add_space(8.0);
        // Round s67 (mock `import.wizard-last-year`): an earlier last year says so.
        let key = if found.last_year.is_some() {
            "import.wizard.period_last_year"
        } else {
            "import.wizard.period"
        };
        meta(
            ui,
            &crate::i18n::tf(
                key,
                &[
                    ("from", &date_text(period.from())),
                    ("to", &date_text(period.to())),
                ],
            ),
        );
        let years = found.last_years();
        if let (Some(first), Some(last)) = (years.first(), years.last())
            && years.len() > 1
        {
            meta(
                ui,
                &crate::i18n::tf(
                    "import.wizard.last_year_keys",
                    &[("first", &date_text(*first)), ("last", &date_text(*last))],
                ),
            );
        }
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if kit_button(
            ui,
            &crate::i18n::lit(if file {
                "Read this file"
            } else {
                "Pull this company"
            }),
            Some("Enter"),
            ButtonKind::Primary,
            wizard.selected().is_some(),
        ) {
            clicks.push(Click::StartPull);
        }
        if button(
            ui,
            &crate::i18n::t("chrome.back"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            clicks.push(Click::Back);
        }
    });
}

/// The read while it runs (the mock's `import.wizard-pulling` and `-pull-cancelling`), or a file
/// being read and mapped in one go (`import.wizard-file-reading`, round s47).
fn draw_reading(
    ui: &mut Ui,
    company: &str,
    pull: &StepPull,
    counts: &ledgerly_api::PullCounts,
    from_file: bool,
    clicks: &mut Vec<Click>,
) {
    // Round s47: a file is read and mapped in one go (the mock's `import.wizard-file-reading`).
    if from_file {
        heading(
            ui,
            &crate::i18n::tf("import.wizard.reading", &[("company", company)]),
        );
        ui.add_space(6.0);
        note(
            ui,
            NoteKind::Info,
            &crate::i18n::lit("Reading and mapping..."),
        );
        ui.add_space(8.0);
        meta(
            ui,
            &crate::i18n::lit(
                "The file is read and mapped in one go. Nothing is written to the books yet.",
            ),
        );
        return;
    }
    let cancelling = matches!(pull, StepPull::Cancelling);
    heading(
        ui,
        &crate::i18n::tf("import.wizard.reading", &[("company", company)]),
    );
    ui.add_space(6.0);
    read_table(ui, counts);
    ui.add_space(8.0);
    note(
        ui,
        NoteKind::Info,
        &crate::i18n::lit(if cancelling {
            "Cancelling: the request already sent finishes first. Nothing is written to the books."
        } else {
            "Nothing is written to the books yet. Cancel stops the read and writes nothing."
        }),
    );
    ui.add_space(12.0);
    if kit_button(
        ui,
        &crate::i18n::lit("Cancel"),
        Some("Esc"),
        ButtonKind::Secondary,
        !cancelling,
    ) {
        clicks.push(Click::CancelRead);
    }
}

/// Steps 3 and 4 as the mock's `import.wizard-pulling`, `-map`, `-map-refused` and `-pulled`: the
/// read, then what the import writes (counts read by kind and voucher type, the changes, what is
/// left out) with Import and Back, then the import's own summary with the check and Done. Every
/// count is the API's (`PreparedImport::preview`).
fn draw_handed_pull(
    ui: &mut Ui,
    company: &str,
    pull: &StepPull,
    counts: &ledgerly_api::PullCounts,
    from_file: bool,
    clicks: &mut Vec<Click>,
) {
    let back = |ui: &mut Ui, clicks: &mut Vec<Click>| {
        if button(
            ui,
            &crate::i18n::t("chrome.back"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            clicks.push(Click::HandBack);
        }
    };
    match pull {
        StepPull::Idle | StepPull::Reading | StepPull::Cancelling => {
            draw_reading(ui, company, pull, counts, from_file, clicks);
        }
        StepPull::Cancelled(capture) => {
            heading(
                ui,
                &crate::i18n::tf("import.wizard.reading", &[("company", company)]),
            );
            ui.add_space(6.0);
            note(
                ui,
                NoteKind::Warn,
                &crate::i18n::tf(
                    "import.wizard.read_cancelled",
                    &[("folder", &crate::ui::shown_path::shown_path(capture))],
                ),
            );
            ui.add_space(12.0);
            back(ui, clicks);
        }
        StepPull::Refused(u) | StepPull::WriteRefused(u) => {
            heading(ui, &crate::i18n::lit("What the import writes"));
            ui.add_space(6.0);
            note(
                ui,
                NoteKind::Bad,
                &format!(
                    "{} {}",
                    crate::i18n::lit("Blocks the import."),
                    unsupported_text(u)
                ),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                kit_button(
                    ui,
                    &crate::i18n::lit("Import"),
                    Some("Enter"),
                    ButtonKind::Primary,
                    false,
                );
                back(ui, clicks);
            });
        }
        StepPull::Failed(message) | StepPull::WriteFailed(message) => {
            heading(ui, &crate::i18n::lit("What the import writes"));
            ui.add_space(6.0);
            note(ui, NoteKind::Bad, &format!("Error: {message}"));
            ui.add_space(12.0);
            back(ui, clicks);
        }
        StepPull::Mapped(prepared) => draw_prepared(ui, prepared, clicks),
        StepPull::Writing => {
            heading(ui, &crate::i18n::lit("What the import writes"));
            ui.add_space(6.0);
            note(ui, NoteKind::Info, &crate::i18n::lit("Importing..."));
        }
        StepPull::Imported(summary) => draw_imported(ui, company, summary, from_file, clicks),
    }
}

/// The read's parts as the mock's `import.wizard-pulling` lists them: each master part with the
/// count read, the vouchers read so far, and the check for vouchers outside the period. Each
/// figure is a count of what was read; the read knows no total before it ends.
fn read_table(ui: &mut Ui, counts: &ledgerly_api::PullCounts) {
    let t = tokens(ui);
    let masters_done = counts.masters.len() >= ledgerly_api::MASTER_PARTS.len();
    let mut rows: Vec<(String, String, u8)> = Vec::new();
    for (i, part) in ledgerly_api::MASTER_PARTS.iter().enumerate() {
        let row = match counts.masters.get(i) {
            Some(read) if read.warnings > 0 => (
                crate::i18n::lit(part),
                crate::i18n::tf(
                    "import.wizard.read_with_warnings",
                    &[
                        ("read", &read.read.to_string()),
                        ("warnings", &read.warnings.to_string()),
                    ],
                ),
                2,
            ),
            Some(read) => (crate::i18n::lit(part), read.read.to_string(), 2),
            None if i == counts.masters.len() => (crate::i18n::lit(part), String::new(), 1),
            None => (crate::i18n::lit(part), String::new(), 0),
        };
        rows.push(row);
    }
    let vouchers = match counts.through {
        Some(through) => crate::i18n::tf(
            "import.wizard.vouchers_read",
            &[
                ("vouchers", &counts.vouchers.to_string()),
                ("windows", &counts.windows.to_string()),
                ("date", &crate::ui::format::date(through)),
            ],
        ),
        None => String::new(),
    };
    let vouchers_state = if counts.vouchers_done {
        2
    } else {
        u8::from(masters_done)
    };
    rows.push((crate::i18n::lit("Vouchers"), vouchers, vouchers_state));
    let outside_state = if counts.outside_checked {
        2
    } else {
        u8::from(counts.vouchers_done)
    };
    rows.push((
        crate::i18n::lit("Vouchers outside the period"),
        String::new(),
        outside_state,
    ));
    egui::Grid::new("import-read-parts")
        .num_columns(3)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for head in ["Part", "Read", "State"] {
                ui.label(
                    RichText::new(crate::i18n::lit(head))
                        .size(TEXT_META)
                        .color(t.text_2),
                );
            }
            ui.end_row();
            for (name, read, state) in &rows {
                ui.label(RichText::new(name.as_str()).size(TEXT_BODY).color(t.text));
                ui.label(RichText::new(read.as_str()).size(TEXT_BODY).color(t.text));
                let word = match state {
                    2 => crate::i18n::lit("Read"),
                    1 => crate::i18n::lit("Reading..."),
                    _ => crate::i18n::lit("Waiting"),
                };
                let colour = if *state == 0 { t.text_2 } else { t.text };
                ui.label(RichText::new(word).size(TEXT_BODY).color(colour));
                ui.end_row();
            }
        });
}

/// After the write: the import's own summary, the check and Done.
fn draw_imported(
    ui: &mut Ui,
    company: &str,
    summary: &ledgerly_api::ImportSummary,
    from_file: bool,
    clicks: &mut Vec<Click>,
) {
    heading(
        ui,
        &crate::i18n::tf("import.wizard.imported", &[("company", company)]),
    );
    ui.add_space(6.0);
    draw_summary(ui, summary);
    if from_file {
        ui.add_space(8.0);
        meta(
            ui,
            &crate::i18n::lit(
                "There is no other app to check against here. When it runs, Check against the other app on the import screen compares the books with its own figures.",
            ),
        );
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if !from_file
            && button(
                ui,
                &crate::i18n::t("import.check.key"),
                Some("Enter"),
                ButtonKind::Primary,
            )
            .clicked()
        {
            clicks.push(Click::ToCheck);
        }
        if button(
            ui,
            &crate::i18n::lit("Done"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            clicks.push(Click::Close);
        }
    });
}

/// The map step's body: the counts read, the changes, what is left out, Import and Back.
fn draw_prepared(ui: &mut Ui, prepared: &ledgerly_api::PreparedImport, clicks: &mut Vec<Click>) {
    heading(ui, &crate::i18n::lit("What the import writes"));
    ui.add_space(6.0);
    let preview = prepared.preview();
    let rows: Vec<(String, usize)> = preview
        .masters
        .iter()
        .map(|(kind, n)| ((*kind).to_owned(), *n))
        .chain(
            preview
                .vouchers
                .iter()
                .map(|(kind, n)| (format!("{kind} voucher"), *n)),
        )
        .collect();
    count_table(ui, &rows);
    ui.add_space(8.0);
    let changes = crate::i18n::tf(
        "import.wizard.changes",
        &[("n", &preview.events.to_string())],
    );
    draw_left_out(ui, &preview.left_out);
    if preview.warnings.is_empty() && !preview.left_out.is_empty() {
        note(ui, NoteKind::Info, &changes);
    } else if preview.warnings.is_empty() {
        note(
            ui,
            NoteKind::Ok,
            &format!("{changes} {}", crate::i18n::lit("Nothing is left out.")),
        );
    } else {
        let mut text = format!(
            "{changes} {}",
            crate::i18n::tf(
                "import.wizard.left_out",
                &[("n", &preview.warnings.len().to_string())]
            )
        );
        for warning in &preview.warnings {
            text.push_str("\n  ");
            text.push_str(warning);
        }
        note(ui, NoteKind::Warn, &text);
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if button(
            ui,
            &crate::i18n::lit("Import"),
            Some("Enter"),
            ButtonKind::Primary,
        )
        .clicked()
        {
            clicks.push(Click::Write);
        }
        if button(
            ui,
            &crate::i18n::t("chrome.back"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            clicks.push(Click::HandBack);
        }
    });
}

/// The counts read from the other app, one row per kind: its name and the count at the right.
fn count_table(ui: &mut Ui, rows: &[(String, usize)]) {
    let t = tokens(ui);
    for (kind_name, n) in rows {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(kind_name.as_str())
                    .size(TEXT_BODY)
                    .color(t.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(n.to_string()).size(TEXT_BODY).color(t.text));
            });
        });
        ui.add_space(2.0);
    }
}

/// Step 5 as the mock's `import.wizard-reconcile`: the check against the other app, its print
/// and Done.
fn draw_handed_check(ui: &mut Ui, check: &CheckRun, clicks: &mut Vec<Click>) {
    heading(
        ui,
        &crate::i18n::lit("These books against the other app's own figures"),
    );
    if let Some(text) = check.state.text() {
        ui.add_space(6.0);
        note(ui, check_kind(&check.state), &text);
    }
    ui.add_space(12.0);
    if check.state != CheckState::Running {
        ui.horizontal(|ui| {
            if matches!(check.state, CheckState::Checked(_))
                && button(
                    ui,
                    &crate::i18n::t("import.check.print"),
                    Some("Ctrl+P"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                clicks.push(Click::PrintCheck);
            }
            if button(
                ui,
                &crate::i18n::lit("Done"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicks.push(Click::Close);
            }
        });
    }
    draw_print_notice(ui, check);
}

fn draw_pull(ui: &mut Ui, wizard: &ImportWizard, clicks: &mut Vec<Click>) {
    heading(ui, &crate::i18n::lit("Pull"));
    match wizard.pull_state() {
        PullState::Idle => {
            meta(ui, &crate::i18n::lit("Not started."));
        }
        PullState::Running(progress) => {
            draw_progress(ui, progress);
            ui.add_space(10.0);
            if button(ui, "Cancel", Some("Esc"), ButtonKind::Secondary).clicked() {
                clicks.push(Click::Cancel);
            }
        }
        PullState::Cancelling(progress) => {
            draw_progress(ui, progress);
            ui.add_space(8.0);
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit(
                    "Cancelling: waiting for the current request to stop. Nothing is imported.",
                ),
            );
        }
        PullState::Done(summary) => {
            note(
                ui,
                NoteKind::Ok,
                &crate::i18n::tf(
                    "s111.import.pulled",
                    &[
                        ("vouchers", &summary.vouchers.to_string()),
                        ("batches", &summary.batches.to_string()),
                        (
                            "folder",
                            &crate::ui::shown_path::shown_path(&summary.capture_dir),
                        ),
                    ],
                ),
            );
            nav(
                ui,
                Some(Click::Back),
                Some((&crate::i18n::lit("Continue to mapping"), Click::ToMap, true)),
                clicks,
            );
        }
        PullState::Cancelled { batches_kept } => {
            note(
                ui,
                NoteKind::Warn,
                &crate::i18n::tf(
                    "s111.import.pull_cancelled",
                    &[("batches", &batches_kept.to_string())],
                ),
            );
            nav(ui, Some(Click::Back), None, clicks);
        }
        PullState::Failed(reason) => {
            note(
                ui,
                NoteKind::Bad,
                &crate::i18n::tf("s111.import.error", &[("reason", reason.as_ref())]),
            );
            nav(ui, Some(Click::Back), None, clicks);
        }
    }
}

fn draw_progress(ui: &mut Ui, progress: &PullProgress) {
    let t = tokens(ui);
    for stage in PullStage::ALL {
        let (kind_of, word) = match stage.cmp(&progress.stage) {
            std::cmp::Ordering::Less => (BadgeKind::Ok, "Done"),
            std::cmp::Ordering::Equal => (BadgeKind::Accent, "Now"),
            std::cmp::Ordering::Greater => (BadgeKind::Neutral, "Waiting"),
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(crate::i18n::lit(stage.label()))
                    .size(TEXT_BODY)
                    .color(t.text),
            );
            badge(ui, kind_of, word);
        });
        ui.add_space(2.0);
    }
    if progress.stage == PullStage::Vouchers {
        ui.add_space(8.0);
        let total = progress
            .batches_total
            .map_or_else(|| "?".to_owned(), |t| t.to_string());
        let text = format!(
            "{} of {total} batches, {} vouchers",
            progress.batches_done, progress.vouchers_pulled
        );
        match progress.batch_percent() {
            Some(percent) => {
                ui.add(
                    egui::ProgressBar::new(f32::from(percent) / 100.0)
                        .fill(t.accent)
                        .text(text),
                );
            }
            None => {
                para(ui, &text, TEXT_BODY, t.text_2);
            }
        }
    }
}

fn draw_map(ui: &mut Ui, wizard: &ImportWizard, clicks: &mut Vec<Click>) {
    heading(ui, &crate::i18n::lit("Map"));
    match wizard.map_state() {
        MapState::NotStarted => {
            meta(ui, &crate::i18n::lit("Not started."));
        }
        MapState::Working => {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit("Staging and mapping..."),
            );
        }
        MapState::Failed(reason) => {
            note(
                ui,
                NoteKind::Bad,
                &crate::i18n::tf("s111.import.error", &[("reason", reason.as_ref())]),
            );
            nav(ui, Some(Click::Back), None, clicks);
        }
        MapState::Ready(report) => draw_map_report(ui, report, clicks),
    }
}

/// The line over the map: how many rows are not mapped, how many carry a warning, and that nothing
/// is imported while one is unmapped.
fn mapped_words(unmapped: usize, warnings: usize) -> (NoteKind, String) {
    let (unmapped, warnings) = (unmapped.to_string(), warnings.to_string());
    let words = [("unmapped", unmapped.as_str()), ("warnings", &warnings)];
    if unmapped == "0" {
        let text = crate::i18n::tf("s111.import.mapped", &words);
        (NoteKind::Ok, text)
    } else {
        let text = crate::i18n::tf("s111.import.unmapped", &words);
        (NoteKind::Bad, text)
    }
}

fn draw_map_report(ui: &mut Ui, report: &MapReport, clicks: &mut Vec<Click>) {
    let t = tokens(ui);
    let counts: Vec<String> = report
        .kind_counts()
        .iter()
        .map(|(kind, n)| format!("{} {n}", crate::i18n::lit(kind.label())))
        .collect();
    meta(ui, &counts.join(", "));
    let unmapped = report.unmapped_count();
    let warnings = report.warning_count();
    let (kind_of, text) = mapped_words(unmapped, warnings);
    note(ui, kind_of, &text);
    ui.add_space(10.0);
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("u10-map-grid")
                .striped(true)
                .spacing(egui::vec2(18.0, 8.0))
                .show(ui, |ui| {
                    for row in &report.rows {
                        ui.label(
                            RichText::new(crate::i18n::lit(row.kind.label()))
                                .size(TEXT_META)
                                .color(t.text_2),
                        );
                        ui.label(
                            RichText::new(row.tally_name.as_str())
                                .size(TEXT_BODY)
                                .color(t.text),
                        );
                        match &row.status {
                            MapStatus::Mapped => {
                                badge(ui, BadgeKind::Ok, &crate::i18n::lit("Mapped"));
                            }
                            MapStatus::Warning(w) => {
                                badge(
                                    ui,
                                    BadgeKind::Warn,
                                    &crate::i18n::tf(
                                        "s111.import.warning",
                                        &[("warning", w.as_ref())],
                                    ),
                                );
                            }
                            MapStatus::Unmapped(w) => {
                                badge(ui, BadgeKind::Bad, &format!("UNMAPPED: {w}"));
                            }
                        }
                        ui.end_row();
                    }
                });
            for warning in &report.warnings {
                ui.add_space(6.0);
                note(
                    ui,
                    NoteKind::Warn,
                    &crate::i18n::tf("s111.import.warning", &[("warning", warning.as_ref())]),
                );
            }
        });
    nav(
        ui,
        Some(Click::Back),
        Some((
            &crate::i18n::lit("Import into books"),
            Click::ConfirmMap,
            unmapped == 0,
        )),
        clicks,
    );
}

fn draw_reconcile(
    ui: &mut Ui,
    wizard: &ImportWizard,
    differences_only: &mut bool,
    clicks: &mut Vec<Click>,
) {
    heading(ui, &crate::i18n::lit("Reconciliation"));
    match wizard.recon_state() {
        ReconState::NotStarted => {
            meta(ui, &crate::i18n::lit("Not started."));
        }
        ReconState::Committing => {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit("Writing to the books. This cannot be interrupted."),
            );
        }
        ReconState::CommitFailed(reason) => {
            note(
                ui,
                NoteKind::Bad,
                &crate::i18n::tf("s111.import.not_written", &[("reason", reason)]),
            );
            nav(ui, Some(Click::Back), None, clicks);
        }
        ReconState::Reconciling => {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit("Imported. Comparing with the source app's own reports..."),
            );
        }
        ReconState::Failed(reason) => {
            note(
                ui,
                NoteKind::Bad,
                &crate::i18n::tf("s111.import.not_compared", &[("reason", reason)]),
            );
            ui.add_space(8.0);
            if button(
                ui,
                &crate::i18n::lit("Run the comparison again"),
                None,
                ButtonKind::Secondary,
            )
            .clicked()
            {
                clicks.push(Click::RetryReconcile);
            }
        }
        ReconState::Ready(report) => draw_report(ui, report, differences_only),
    }
    nav(ui, None, Some(("Close", Click::Close, true)), clicks);
}

fn draw_report(ui: &mut Ui, report: &ReconReport, differences_only: &mut bool) {
    let summary = report.summary();
    if summary.all_match() {
        note(
            ui,
            NoteKind::Ok,
            &crate::i18n::tf(
                "s111.import.all_match",
                &[("rows", &summary.rows.to_string())],
            ),
        );
    } else {
        note(
            ui,
            NoteKind::Bad,
            &format!(
                "{} of {} figures differ from the source app's own reports. {} sections were not compared.",
                summary.differing_rows,
                summary.rows,
                summary.not_compared.len()
            ),
        );
    }
    let t = tokens(ui);
    for section in &summary.not_compared {
        ui.add_space(4.0);
        para(
            ui,
            &format!("Not compared: {}", crate::i18n::lit(section.label())),
            TEXT_META,
            t.text_2,
        );
    }
    ui.add_space(8.0);
    ui.checkbox(differences_only, "Show only differences");
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .max_height(420.0)
        .show(ui, |ui| {
            for (n, section) in report.sections.iter().enumerate() {
                draw_section(ui, n, section, *differences_only);
            }
        });
}

fn draw_section(ui: &mut Ui, n: usize, section: &ReconSectionReport, differences_only: bool) {
    let t = tokens(ui);
    ui.add_space(8.0);
    ui.label(
        RichText::new(crate::i18n::lit(section.section.label()))
            .font(bold_font(ui, TEXT_H2))
            .color(t.text),
    );
    ui.add_space(4.0);
    match &section.outcome {
        Outcome::Unsupported(u) => {
            para(
                ui,
                &format!("Not compared: {} ({})", u.what, u.reason),
                TEXT_BODY,
                t.text_2,
            );
        }
        Outcome::Value(rows) => {
            egui::Grid::new(("u10-recon-grid", n))
                .striped(true)
                .spacing(egui::vec2(18.0, 8.0))
                .show(ui, |ui| {
                    for head in ["Item", "Ledgerly", "Source app", "Result"] {
                        ui.label(
                            RichText::new(head)
                                .font(bold_font(ui, TEXT_META))
                                .color(t.text_2),
                        );
                    }
                    ui.end_row();
                    for row in rows {
                        let status = row.status();
                        if differences_only && status == RowStatus::Match {
                            continue;
                        }
                        ui.label(
                            RichText::new(row.label.as_str())
                                .size(TEXT_BODY)
                                .color(t.text),
                        );
                        ui.label(
                            RichText::new(format_figure(row.ours, crate::ui::format::EMPTY))
                                .size(TEXT_BODY)
                                .color(t.text),
                        );
                        ui.label(
                            RichText::new(format_figure(row.theirs, crate::ui::format::EMPTY))
                                .size(TEXT_BODY)
                                .color(t.text),
                        );
                        let badge_kind = match status {
                            RowStatus::Match => BadgeKind::Ok,
                            RowStatus::Differs | RowStatus::OnlyInTally | RowStatus::OnlyInOurs => {
                                BadgeKind::Bad
                            }
                            RowStatus::NotReported => BadgeKind::Warn,
                        };
                        badge(ui, badge_kind, &crate::i18n::lit(status.label()));
                        ui.end_row();
                    }
                });
        }
    }
}
