//! The check against a masters file (round s110): `Api::check_masters_file_with` run on the API
//! worker, for books whose other app is not running to be asked (the `check` module asks it).
//!
//! The answer is the engine's `FileCheck`: the books' asset and liability ledger balances beside
//! the file's. The screen shows it through its `Display`, which heads the result with the number
//! of differences and says when ledgers were not compared. The file does not state the day its
//! balances are for, so the user gives it and no day is filled in for them. The screen computes
//! nothing (rule C4), and nothing in the books is changed.
//!
//! Esc, or Cancel the check, stops it: the step the worker is in ends first, then the check stops.

use egui::Ui;
use ledgerly_api::FileCheck;
use ledgerly_core::{CancelToken, Outcome, Unsupported};

use crate::i18n::t;
use crate::screens::report_view::parse_period_date;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_H2, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{bold_font, para, tokens};
use crate::worker::ApiWorker;

/// What the check against a masters file shows now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FileCheckState {
    /// Nothing has been checked.
    #[default]
    Idle,
    /// The check is running on the worker.
    Running,
    /// Cancel was asked for: the step the worker is in ends first.
    Cancelling,
    /// The check was cancelled; there is no result.
    Cancelled,
    /// The file was compared with the books.
    Checked(Box<FileCheck>),
    /// The API refused, with its reason.
    Refused(Unsupported),
    /// The form is not filled in, or the file cannot be read.
    Failed(String),
}

impl FileCheckState {
    /// The text the screen shows for this state, or `None` when there is nothing to show.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        match self {
            FileCheckState::Idle => None,
            FileCheckState::Running => Some(t("import.file_check.running")),
            FileCheckState::Cancelling => Some(t("import.file_check.cancelling")),
            FileCheckState::Cancelled => Some(t("import.file_check.cancelled")),
            FileCheckState::Checked(check) => Some(check.to_string()),
            FileCheckState::Refused(u) => Some(unsupported_text(u)),
            FileCheckState::Failed(text) => {
                Some(crate::i18n::tf("import.file.error", &[("text", text)]))
            }
        }
    }

    /// How the text is shown: good only when nothing differs and no ledger was left out.
    #[must_use]
    pub fn note_kind(&self) -> NoteKind {
        match self {
            FileCheckState::Checked(c) if !c.is_green() => NoteKind::Warn,
            FileCheckState::Checked(c) if c.is_complete() => NoteKind::Ok,
            FileCheckState::Checked(_)
            | FileCheckState::Idle
            | FileCheckState::Running
            | FileCheckState::Cancelling
            | FileCheckState::Cancelled => NoteKind::Info,
            FileCheckState::Refused(_) | FileCheckState::Failed(_) => NoteKind::Bad,
        }
    }
}

/// The form's fields and the running check.
#[derive(Debug, Default)]
pub(super) struct FileCheckRun {
    pub(super) path: String,
    pub(super) as_of: String,
    pub(super) state: FileCheckState,
    /// Whether this form is where the user is working, so Enter checks the file.
    pub(super) active: bool,
    /// The running check's cancel token, new for every check.
    cancel: CancelToken,
    latest: Latest<Result<Outcome<FileCheck>, String>>,
}

impl FileCheckRun {
    /// `true` while the check runs or is being cancelled.
    pub(super) fn running(&self) -> bool {
        matches!(
            self.state,
            FileCheckState::Running | FileCheckState::Cancelling
        )
    }

    /// Starts the check with the form's fields. A bad field, or no company open, is a `Failed`
    /// state and nothing runs.
    pub(super) fn start(&mut self, worker: Option<&ApiWorker>) {
        self.forget();
        if let Err(why) = self.begin(worker) {
            self.state = FileCheckState::Failed(why);
        }
    }

    fn begin(&mut self, worker: Option<&ApiWorker>) -> Result<(), String> {
        let path = self.path.trim();
        if path.is_empty() {
            return Err(t("import.file_check.err_path"));
        }
        if self.as_of.trim().is_empty() {
            return Err(t("import.file_check.err_as_of"));
        }
        let as_of = parse_period_date(&self.as_of).map_err(|e| e.to_string())?;
        let worker = worker.ok_or_else(|| t("import.file_check.err_no_company"))?;
        let path = crate::ui::shown_path::typed_path(path);
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        self.state = FileCheckState::Running;
        self.latest.start(worker, move |api| {
            api.check_masters_file_with(&path, as_of, &cancel)
                .map_err(|e| {
                    // The refusal names the file as the app shows paths, never a local folder.
                    if let ledgerly_api::ApiError::FileImport { path, reason } = &e {
                        format!("{}: {reason}", crate::ui::shown_path::shown_path(path))
                    } else {
                        e.to_string()
                    }
                })
        });
        Ok(())
    }

    /// Asks the running check to stop.
    pub(super) fn cancel(&mut self) {
        if self.state == FileCheckState::Running {
            self.cancel.cancel();
            self.state = FileCheckState::Cancelling;
        }
    }

    /// Forgets the result, and stops a check still running: the books are about to change, or
    /// the screen is closing.
    pub(super) fn forget(&mut self) {
        self.cancel.cancel();
        self.latest = Latest::default();
        self.state = FileCheckState::Idle;
    }

    /// Takes a finished answer, if there is one. An answer to a cancelled check is not shown.
    pub(super) fn tick(&mut self) {
        let Some(done) = self.latest.poll() else {
            return;
        };
        self.state = match done {
            Done::Lost => FileCheckState::Failed(t("import.file_check.err_lost")),
            Done::Ready(_) if self.state == FileCheckState::Cancelling => FileCheckState::Cancelled,
            Done::Ready(Ok(Outcome::Value(check))) => FileCheckState::Checked(Box::new(check)),
            Done::Ready(Ok(Outcome::Unsupported(u))) => FileCheckState::Refused(u),
            Done::Ready(Err(message)) => FileCheckState::Failed(message),
        };
    }

    /// Asks for the file with the system dialog and puts its path in the field.
    pub(super) fn choose_file(&mut self) {
        let title = t("import.file_check.dialog_title");
        let filter = t("import.file.filter");
        if let Some(path) = crate::ui::dialogs::open_file(&title, &[(&filter, &["xml"])]) {
            self.path = crate::ui::shown_path::shown_path(&path);
        }
    }
}

/// What the user pressed in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileCheckPress {
    /// Nothing.
    None,
    /// Choose the file with the dialog.
    Choose,
    /// Check the file.
    Check,
    /// Cancel the running check.
    Cancel,
}

/// A labelled text field: the label, the text, its hint, and whether it can be used. Returns
/// whether it has the keyboard.
type Field = fn(&mut Ui, &str, &mut String, &str, bool) -> bool;

/// Draws the panel. `usable` is false with no company open or while an import runs.
pub(super) fn draw_file_check(
    ui: &mut Ui,
    run: &mut FileCheckRun,
    usable: bool,
    field: Field,
) -> FileCheckPress {
    let ink = tokens(ui);
    let mut press = FileCheckPress::None;
    ui.label(
        egui::RichText::new(t("import.file_check.heading"))
            .font(bold_font(ui, TEXT_H2))
            .color(ink.text),
    );
    ui.add_space(2.0);
    para(ui, &t("import.file_check.meta"), TEXT_META, ink.text_2);
    let enabled = usable && !run.running();
    let in_path = field(
        ui,
        &t("import.file_check.path"),
        &mut run.path,
        &t("import.file.path_hint"),
        enabled,
    );
    let in_date = field(
        ui,
        &t("import.file_check.as_of"),
        &mut run.as_of,
        "",
        enabled,
    );
    if in_path || in_date {
        run.active = true;
    }
    ui.add_space(2.0);
    para(ui, &t("import.file_check.as_of_why"), TEXT_META, ink.text_2);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if button(ui, &t("import.file_check.run"), None, ButtonKind::Secondary).clicked() {
                press = FileCheckPress::Check;
            }
            if button(ui, &t("import.file.choose"), None, ButtonKind::Secondary).clicked() {
                press = FileCheckPress::Choose;
            }
        });
        if run.state == FileCheckState::Running
            && button(
                ui,
                &t("import.file_check.cancel"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
        {
            press = FileCheckPress::Cancel;
        }
    });
    if let Some(text) = run.state.text() {
        ui.add_space(10.0);
        note(ui, run.state.note_kind(), &text);
    }
    press
}
