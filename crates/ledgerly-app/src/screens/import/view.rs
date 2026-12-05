//! The screen: drawing and key handling for the wizard.

use crate::i18n::Tr;
use std::path::PathBuf;

use egui::{Key, Modifiers, RichText, Sense, Stroke, Ui};
use ledgerly_api::MasterBehaviour;
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, DrCr, FinancialYear, Outcome, PeriodError, SignedAmount};

use super::check::{CheckRun, CheckState};
use super::direct::{DirectImport, DirectState};
use super::file::{FileImport, FileImportState, FileKind, FilePress, draw_file, state_lines};
use super::types::{
    DetectState, ImportError, ImportRequest, ImportSource, MAX_VOUCHERS_PER_REQUEST, MapReport,
    MapState, MapStatus, PullProgress, PullStage, PullState, ReconReport, ReconSectionReport,
    ReconState, RowStatus, Step, TALLY_PORT,
};
use super::wizard::ImportWizard;
use crate::theme::{RADIUS_M, RADIUS_S, TEXT_BODY, TEXT_H2, TEXT_META, border_width};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button, button_icon, style_combo};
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
    Years(FinancialYear, FinancialYear),
    StartPull,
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
    /// state and nothing runs.
    pub fn start_file_import(&mut self, worker: Option<&ApiWorker>) {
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
        self.direct.start(worker);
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
        self.check.start(fields, worker);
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
        self.direct.tick();
        self.file.tick();
        self.check.tick(None);
    }

    /// `true` while an import, a file import or a check runs.
    fn busy(&self) -> bool {
        self.direct.state == DirectState::Running
            || self.file.state == FileImportState::Running
            || self.check.state == CheckState::Running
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

    fn apply(&mut self, click: Click) -> ScreenAction {
        let result = match click {
            Click::Escape => return self.escape(),
            Click::Close => return self.leave(),
            Click::Detect => self
                .wizard
                .start_detect(ImportSource::Live { port: TALLY_PORT }),
            Click::OpenExport => self.open_export(),
            Click::Select(i) => self.wizard.select_company(i),
            Click::Years(first, last) => self.wizard.set_years(first, last),
            Click::StartPull => self.wizard.start_pull(),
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
            ScreenAction::Pop
        } else {
            self.notice =
                Some("wait: this step cannot be interrupted; cancel the pull instead".to_owned());
            ScreenAction::Stay
        }
    }

    fn escape(&mut self) -> ScreenAction {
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
    /// Enter imports (the file while the file form is where the user works, else the one-step
    /// import), Ctrl+O chooses the file, Alt+R checks the books against the other app and Ctrl+P
    /// prints the check shown. None of them acts while the check's print preview is open.
    fn import_keys(&mut self, ui: &Ui, ctx: &AppCtx) {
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
        if enter && self.file.active {
            self.file.start(ctx.api.as_ref());
        } else if enter {
            self.start_direct_import(ctx.api.as_ref());
        }
        if check {
            self.start_check(ctx.api.as_ref());
        }
        if print {
            self.check.print(ctx.api.as_ref());
        }
        if open {
            self.file.active = true;
            self.file.choose_file();
        }
    }

    /// Everything inside the screen's scroll area: the head, the step bar and the current step.
    fn body(&mut self, ui: &mut Ui, ctx: &AppCtx, clicks: &mut Vec<Click>) {
        let width = ui.available_width().min(COLUMN_MAX_WIDTH);
        ui.vertical(|ui| {
            ui.set_max_width(width);
            page_head(
                ui,
                &crate::i18n::lit("Import from another app"),
                Some(&crate::i18n::lit("Bring your masters and vouchers in from another accounting app. Everything is read on this computer, and a report shows what moved.")),
                |_| {},
            );
            ui.set_width(ui.available_width());
            draw_steps(ui, &self.wizard);
            ui.add_space(14.0);
            match self.wizard.step() {
                Step::Detect => self.detect_step(ui, ctx, clicks),
                Step::ChooseCompany => draw_choose(ui, &self.wizard, clicks),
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
            if button(ui, "Back to setup", Some("Esc"), ButtonKind::Secondary).clicked() {
                clicks.push(Click::Close);
            }
            ui.add_space(14.0);
        }
        let direct = draw_direct(ui, &mut self.direct, &self.check, !no_company);
        if direct.used {
            // The user is in the one-step form now: Enter is its import again.
            self.file.active = false;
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
        let press = panel(ui, |ui| {
            draw_file(ui, &mut self.file, !no_company, choice_row)
        });
        match press {
            FilePress::None => {}
            FilePress::Import => self.file.start(ctx.api.as_ref()),
            FilePress::Choose => {
                self.file.active = true;
                self.file.choose_file();
            }
        }
        ui.add_space(12.0);
        draw_detect(ui, &self.wizard, &mut self.export_path, clicks);
    }
}

/// Whether the host answers the step-by-step wizard's requests (detect, pull, map, commit,
/// reconcile). The shell does not run them yet, so the step-by-step controls are drawn disabled
/// with the reason; the one-step import is the path that works (`design/PARITY-GAPS.md`).
const STEP_BY_STEP_CONNECTED: bool = false;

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
        if self.check.state == CheckState::Running {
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
                KeyHint::new("Ctrl+P", tr.lit("Save as PDF")),
                KeyHint::new("Esc", tr.lit("Close")),
            ];
        }
        if self.busy() {
            return vec![KeyHint::new("Esc", tr.t("chrome.back"))];
        }
        // Enter imports the file while the file form is where the user works (`import_keys`).
        let enter = if self.file.active {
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
        hints.push(KeyHint::new("Ctrl+O", tr.t("import.file.choose")));
        hints.push(KeyHint::new("Esc", tr.t("chrome.back")));
        hints
    }

    fn cursor_label(&self, ctx: &AppCtx) -> Option<String> {
        if let Some(text) = self.check.state.text() {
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
        self.import_keys(ui, ctx);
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
            action = self.apply(click);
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

/// A hairline across the card.
fn rule(ui: &mut Ui) {
    let t = tokens(ui);
    let bw = border_width(kind(ui));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), bw), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t.border);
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
        let ink = if current { t.text } else { t.text_2 };
        let number = ui.painter().text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            step_number(*step).to_string(),
            bold_font(ui, TEXT_BODY),
            ink,
        );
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
            egui::TextEdit::singleline(text)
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
    clicks: &mut Vec<Click>,
) {
    panel(ui, |ui| {
        heading(ui, &crate::i18n::lit("Step by step, with a report"));
        meta(
            ui,
            &crate::i18n::tf("import.looks_for_app", &[("port", &TALLY_PORT.to_string())]),
        );
        let usable = STEP_BY_STEP_CONNECTED && *wizard.detect_state() != DetectState::Checking;
        if kit_button(
            ui,
            &crate::i18n::lit("Look for a running app"),
            None,
            ButtonKind::Secondary,
            usable,
        ) {
            clicks.push(Click::Detect);
        }
        labelled_field(
            ui,
            &crate::i18n::lit("Exported XML file"),
            export_path,
            &crate::i18n::lit("path of the exported file"),
            STEP_BY_STEP_CONNECTED,
        );
        ui.add_space(8.0);
        if kit_button(
            ui,
            &crate::i18n::lit("Read exported file"),
            None,
            ButtonKind::Secondary,
            usable,
        ) {
            clicks.push(Click::OpenExport);
        }
        ui.add_space(10.0);
        if !STEP_BY_STEP_CONNECTED {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit(
                    "Not available yet: the step-by-step import and its reconciliation report are not connected to the app. Use the one-step import above.",
                ),
            );
        }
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
                note(ui, NoteKind::Bad, &format!("Error: {reason}"));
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
            let kind_of = match &direct.state {
                DirectState::Failed(_) | DirectState::Refused(_) => NoteKind::Bad,
                DirectState::Imported(_) => NoteKind::Ok,
                DirectState::Idle | DirectState::Running => NoteKind::Info,
            };
            note(ui, kind_of, &text);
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
    let kind_of = match &check.state {
        CheckState::Checked(c) if c.is_green() => NoteKind::Ok,
        CheckState::Checked(_) => NoteKind::Warn,
        CheckState::Failed(_) | CheckState::Refused(_) => NoteKind::Bad,
        CheckState::Idle | CheckState::Running => NoteKind::Info,
    };
    note(ui, kind_of, &text);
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
    print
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

fn draw_choose(ui: &mut Ui, wizard: &ImportWizard, clicks: &mut Vec<Click>) {
    heading(ui, &crate::i18n::lit("Choose a company"));
    meta(
        ui,
        &crate::i18n::lit("The companies the other app lists. Pick the one to bring in."),
    );
    for (i, name) in wizard.companies().iter().enumerate() {
        if choice_row(ui, name.as_str(), wizard.selected() == Some(i)).clicked() {
            clicks.push(Click::Select(i));
        }
        ui.add_space(4.0);
    }
    ui.add_space(8.0);
    rule(ui);
    ui.add_space(10.0);
    heading(ui, &crate::i18n::lit("Years to pull"));
    meta(ui, "Indian financial years, April to March.");
    let (mut first, mut last) = wizard.years();
    ui.horizontal(|ui| {
        style_combo(ui);
        year_combo(
            ui,
            "u10-first-year",
            &crate::i18n::lit("From"),
            wizard.fy_options(),
            &mut first,
        );
        ui.add_space(12.0);
        year_combo(ui, "u10-last-year", "To", wizard.fy_options(), &mut last);
    });
    if (first, last) != wizard.years() {
        clicks.push(Click::Years(first, last));
    }
    if let Err(e) = wizard.period() {
        ui.add_space(8.0);
        note(ui, NoteKind::Bad, &format!("Error: {e}"));
    }
    ui.add_space(8.0);
    let t = tokens(ui);
    para(
        ui,
        &format!(
            "Vouchers are fetched in batches of at most {MAX_VOUCHERS_PER_REQUEST} per request."
        ),
        TEXT_META,
        t.text_3,
    );
    nav(
        ui,
        Some(Click::Back),
        Some(("Start pull", Click::StartPull, wizard.selected().is_some())),
        clicks,
    );
}

fn year_combo(
    ui: &mut Ui,
    id: &'static str,
    label: &str,
    options: &[FinancialYear],
    value: &mut FinancialYear,
) {
    let t = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
    egui::ComboBox::from_id_salt(id)
        .selected_text(&*crate::i18n::lit(&value.label()))
        .show_ui(ui, |ui| {
            for option in options {
                ui.selectable_value(value, *option, &*crate::i18n::lit(&option.label()));
            }
        });
}

fn draw_pull(ui: &mut Ui, wizard: &ImportWizard, clicks: &mut Vec<Click>) {
    heading(ui, &crate::i18n::lit("Pull"));
    match wizard.pull_state() {
        PullState::Idle => {
            meta(ui, "Not started.");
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
                &format!(
                    "Pulled {} vouchers in {} batches. Raw XML saved in {}. Nothing is imported yet.",
                    summary.vouchers,
                    summary.batches,
                    crate::ui::shown_path::shown_path(&summary.capture_dir)
                ),
            );
            nav(
                ui,
                Some(Click::Back),
                Some(("Continue to mapping", Click::ToMap, true)),
                clicks,
            );
        }
        PullState::Cancelled { batches_kept } => {
            note(
                ui,
                NoteKind::Warn,
                &format!(
                    "Pull cancelled. Nothing was imported. {batches_kept} batches of raw XML stay on disk."
                ),
            );
            nav(ui, Some(Click::Back), None, clicks);
        }
        PullState::Failed(reason) => {
            note(ui, NoteKind::Bad, &format!("Error: {reason}"));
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
            meta(ui, "Not started.");
        }
        MapState::Working => {
            note(
                ui,
                NoteKind::Info,
                &crate::i18n::lit("Staging and mapping..."),
            );
        }
        MapState::Failed(reason) => {
            note(ui, NoteKind::Bad, &format!("Error: {reason}"));
            nav(ui, Some(Click::Back), None, clicks);
        }
        MapState::Ready(report) => draw_map_report(ui, report, clicks),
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
    let (kind_of, text) = if unmapped == 0 {
        (
            NoteKind::Ok,
            format!("{unmapped} unmapped, {warnings} with warnings."),
        )
    } else {
        (
            NoteKind::Bad,
            format!(
                "{unmapped} unmapped, {warnings} with warnings. Nothing is imported until none is unmapped."
            ),
        )
    };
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
                                badge(ui, BadgeKind::Warn, &format!("Warning: {w}"));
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
                note(ui, NoteKind::Warn, &format!("Warning: {warning}"));
            }
        });
    nav(
        ui,
        Some(Click::Back),
        Some(("Import into books", Click::ConfirmMap, unmapped == 0)),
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
            meta(ui, "Not started.");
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
                &format!("Error: {reason}. Nothing was written."),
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
                &format!(
                    "Error: {reason}. The data is in the books; the comparison did not finish."
                ),
            );
            ui.add_space(8.0);
            if button(ui, "Run the comparison again", None, ButtonKind::Secondary).clicked() {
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
            &format!(
                "All {} figures match the source app's own reports.",
                summary.rows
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
