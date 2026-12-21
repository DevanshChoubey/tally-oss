//! Import from an XML file into the open company (S22): `Api::import_tally_xml_file` run on the
//! API worker, and the panel that asks for it and shows what it did.
//!
//! The panel follows the import screen of
//! <https://help.tallysolutions.com/import-data-from-xml-or-json/> (read 2026-11-27): Masters or
//! Transactions, the file, and for masters the behaviour for a master that is already in the
//! company. The three behaviours are the ones of <https://help.tallysolutions.com/import-data-faq/>
//! (Combine Opening Balance, Ignore Duplicates, Modify with New Data). The page does not say which
//! one is preselected, so none is: the user picks one, and an import without it is refused in
//! words (rule: never a silent default). The result is the API's summary: the counts, then every
//! object that was not imported with its reason. The screen computes no figure (rule C4).

use egui::{RichText, Ui};
use ledgerly_api::{
    Api, ApiError, FileImportSummary, ImportNote, ImportWatch, MasterBehaviour, VoucherBehaviour,
    XmlImport,
};
use ledgerly_core::{Outcome, Unsupported};

use crate::screens::kept_import::{Kept, draw_bring_in, progress_line};
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::{a11y, bold_font, para, tokens};
use crate::worker::ApiWorker;

/// What the file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Groups and ledgers.
    Masters,
    /// Vouchers.
    Transactions,
}

/// What the file import shows now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FileImportState {
    /// Nothing has been run.
    #[default]
    Idle,
    /// The import is running on the worker.
    Running,
    /// The file was read; the summary says what went in and what did not.
    Imported(FileImportSummary),
    /// The API refused (for example the books could not be read), with its reason.
    Refused(Unsupported),
    /// The form is missing a choice, or the file could not be read, in words.
    Failed(String),
}

/// The panel's fields and the running call.
#[derive(Debug, Default)]
pub(super) struct FileImport {
    pub(super) kind: Option<FileKind>,
    pub(super) path: String,
    pub(super) behaviour: Option<MasterBehaviour>,
    /// "Overwrite voucher when a voucher with same GUID exists": No unless the user picks Yes
    /// (`VoucherBehaviour`'s default).
    pub(super) vouchers: VoucherBehaviour,
    /// "Take a backup of the company data before importing": Yes, No, or not answered yet. The
    /// help states no default, so the import waits for an answer.
    pub(super) backup: Option<bool>,
    pub(super) state: FileImportState,
    /// Whether the file form is where the user is working, so Enter imports the file: the screen
    /// was opened with Alt+O, the path has the keyboard, or a choice or Choose file was the last
    /// thing used. Working in the one-step form clears it (`ImportScreen::import_keys`).
    pub(super) active: bool,
    /// Put the keyboard in the path field on the next frame (the screen was opened with Alt+O).
    pub(super) focus_path: bool,
    /// Frames left in which to scroll the panel into view (the screen was opened with Alt+O).
    /// More than one, since the first frame lays out a scroll area that does not know its
    /// content's height yet.
    pub(super) reveal: u8,
    /// Scroll the result into view on the next frame: an import finished or was refused.
    show_result: bool,
    latest: Latest<FileImportState>,
    /// How far the running import has got.
    watch: Option<ImportWatch>,
}

impl FileImport {
    /// Checks the form and starts the import. A missing choice is a `Failed` state and nothing
    /// runs.
    pub(super) fn start(&mut self, worker: Option<&ApiWorker>) {
        self.show_result = true;
        let Some(kind) = self.kind else {
            self.state = FileImportState::Failed(crate::i18n::t("import.file.err_kind"));
            return;
        };
        let path = self.path.trim().to_owned();
        if path.is_empty() {
            self.state = FileImportState::Failed(crate::i18n::t("import.file.err_path"));
            return;
        }
        let what = match (kind, self.behaviour) {
            (FileKind::Transactions, _) => XmlImport::Transactions(self.vouchers),
            (FileKind::Masters, Some(behaviour)) => XmlImport::Masters(behaviour),
            (FileKind::Masters, None) => {
                self.state = FileImportState::Failed(crate::i18n::t("import.file.err_behaviour"));
                return;
            }
        };
        let Some(back_up) = self.backup else {
            self.state = FileImportState::Failed(crate::i18n::t("import.file.err_backup"));
            return;
        };
        let Some(handle) = worker else {
            self.state = FileImportState::Failed(crate::i18n::t("import.file.err_no_company"));
            return;
        };
        // The field may hold a path as the app shows it (`~/...`).
        let path = crate::ui::shown_path::typed_path(&path);
        self.run(handle, move |api| {
            if back_up {
                api.back_up_and_import_tally_xml_file(what, &path)
            } else {
                api.import_tally_xml_file(what, &path)
            }
        });
    }

    /// Whether the finished import left vouchers out as look-alikes, so there are some to bring in.
    pub(super) fn has_repeats(&self) -> bool {
        matches!(&self.state, FileImportState::Imported(s) if !s.repeats.is_empty())
    }

    /// Brings in the vouchers the finished import left out as look-alikes, and adds what happened
    /// to its result.
    pub(super) fn bring_in_repeats(&mut self, worker: Option<&ApiWorker>) {
        let (Some(handle), FileImportState::Imported(before)) = (worker, &self.state) else {
            return;
        };
        let mut before = before.clone();
        self.show_result = true;
        self.run(handle, move |api| {
            let repeats = std::mem::take(&mut before.repeats);
            let done = api.bring_in_repeats(&before.path, repeats)?;
            Ok(done.map(|now| {
                before.created = before.created.saturating_add(now.created);
                before.errors = before.errors.saturating_add(now.errors);
                before.exceptions.extend(now.exceptions);
                before.warnings.extend(now.warnings);
                before.renumbered.extend(now.renumbered);
                before
            }))
        });
    }

    /// Runs `job` on the worker, keeping its count and its result where the screen finds them
    /// when it is opened again.
    fn run(
        &mut self,
        handle: &ApiWorker,
        job: impl FnOnce(&mut Api) -> Result<Outcome<FileImportSummary>, ApiError> + Send + 'static,
    ) {
        let kept = handle.kept().file.clone();
        let watch = kept.start();
        self.state = FileImportState::Running;
        self.watch = Some(watch.clone());
        self.latest.start(handle, move |api| {
            api.set_import_watch(Some(watch));
            let done = job(api);
            api.set_import_watch(None);
            let state = match done {
                Ok(Outcome::Value(summary)) => {
                    // Objects may have been committed, so the shell reads the books again, also
                    // when the screen was left.
                    crate::shell::submit::note_changed();
                    FileImportState::Imported(summary)
                }
                Ok(Outcome::Unsupported(u)) => FileImportState::Refused(u),
                // The refusal names the file as the app shows paths, never a local folder.
                Err(ApiError::FileImport { path, reason }) => FileImportState::Failed(format!(
                    "cannot import {}: {reason}",
                    crate::ui::shown_path::shown_path(&path)
                )),
                Err(e) => {
                    if matches!(e, ApiError::ImportStopped { .. }) {
                        // What was saved before it stopped is in the books.
                        crate::shell::submit::note_changed();
                    }
                    FileImportState::Failed(e.to_string())
                }
            };
            kept.finish(state.clone());
            state
        });
    }

    /// Takes over the last import of the open company when this screen has run none: its result,
    /// or its count while it runs.
    pub(super) fn take_over(&mut self, worker: Option<&ApiWorker>) {
        if self.latest.is_pending()
            || !matches!(self.state, FileImportState::Idle | FileImportState::Running)
        {
            return;
        }
        match worker.and_then(|w| w.kept().file.last()) {
            Some(Kept::Running(watch)) => {
                self.state = FileImportState::Running;
                self.watch = Some(watch);
            }
            Some(Kept::Done(state)) => self.state = state,
            None => {}
        }
    }

    /// Takes a finished answer, if there is one.
    pub(super) fn tick(&mut self) {
        let Some(done) = self.latest.poll() else {
            return;
        };
        self.show_result = true;
        self.state = match done {
            Done::Ready(state) => {
                if matches!(state, FileImportState::Imported(_)) {
                    crate::shell::submit::note_changed();
                }
                state
            }
            Done::Lost => FileImportState::Failed(crate::i18n::t("import.file.err_lost")),
        };
    }

    /// Asks for the file with the system dialog and puts its path in the field.
    pub(super) fn choose_file(&mut self) {
        let title = crate::i18n::t("import.file.dialog_title");
        let filter = crate::i18n::t("import.file.filter");
        if let Some(path) = crate::ui::dialogs::open_file(&title, &[(&filter, &["xml"])]) {
            self.path = crate::ui::shown_path::shown_path(&path);
        }
    }
}

/// The summary line of a finished import, for example "Masters: 9 created, 0 altered, 0
/// combined, 1 ignored, 0 not imported."
#[must_use]
pub fn summary_line(summary: &FileImportSummary) -> String {
    let what = match summary.what {
        XmlImport::Masters(_) => crate::i18n::t("import.file.what_masters"),
        XmlImport::Transactions(_) => crate::i18n::t("import.file.what_transactions"),
    };
    crate::i18n::tf(
        "import.file.summary",
        &[
            ("what", &what),
            ("created", &summary.created.to_string()),
            ("altered", &summary.altered.to_string()),
            ("combined", &summary.combined.to_string()),
            ("ignored", &summary.ignored.to_string()),
            ("errors", &summary.errors.to_string()),
        ],
    )
}

/// What the state shows, as lines: the summary line, then every exception as `object: reason`,
/// then every ignored object and every field read but not imported. Empty when idle.
#[must_use]
pub fn state_lines(state: &FileImportState) -> Vec<String> {
    match state {
        FileImportState::Idle => Vec::new(),
        FileImportState::Running => vec![crate::i18n::t("import.file.running")],
        FileImportState::Refused(u) => vec![unsupported_text(u)],
        FileImportState::Failed(text) => {
            vec![crate::i18n::tf("import.file.error", &[("text", text)])]
        }
        FileImportState::Imported(summary) => {
            let mut lines = vec![summary_line(summary)];
            lines.extend(backup_line(summary));
            lines.extend(
                summary
                    .exceptions
                    .iter()
                    .map(|e| format!("{}: {}", e.object, e.reason)),
            );
            lines.extend(summary.ignored_notes.iter().map(ToString::to_string));
            lines.extend(summary.warnings.iter().map(ToString::to_string));
            lines.extend(summary.renumbered.iter().map(ToString::to_string));
            lines.extend(summary.repeats.iter().map(|r| r.note.to_string()));
            lines
        }
    }
}

/// "Backup taken first: <path>", when a backup was taken before the import.
fn backup_line(summary: &FileImportSummary) -> Option<String> {
    summary.backup.as_ref().map(|path| {
        crate::i18n::tf(
            "import.file.backup_taken",
            &[("path", &crate::ui::shown_path::shown_path(path))],
        )
    })
}

/// The behaviours, in the order of the import FAQ.
const BEHAVIOURS: [(MasterBehaviour, &str); 3] = [
    (
        MasterBehaviour::CombineOpeningBalance,
        "import.file.combine",
    ),
    (MasterBehaviour::IgnoreDuplicates, "import.file.ignore"),
    (MasterBehaviour::ModifyWithNewData, "import.file.modify"),
];

/// What the user pressed in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FilePress {
    /// Nothing.
    None,
    /// Import the file.
    Import,
    /// Choose the file with the dialog.
    Choose,
    /// Bring in the vouchers left out as look-alikes.
    BringIn,
}

/// Draws the panel. `can_run` is false with no company open; the reason is said.
pub(super) fn draw_file(
    ui: &mut Ui,
    file: &mut FileImport,
    can_run: bool,
    choice_row: fn(&mut Ui, &str, bool) -> egui::Response,
) -> FilePress {
    let t = tokens(ui);
    let mut press = FilePress::None;
    let head = ui.label(
        RichText::new(crate::i18n::t("import.file.heading"))
            .font(bold_font(ui, crate::theme::TEXT_H2))
            .color(t.text),
    );
    if file.reveal > 0 {
        file.reveal -= 1;
        head.scroll_to_me(Some(egui::Align::TOP));
    }
    ui.add_space(2.0);
    para(ui, &crate::i18n::t("import.file.meta"), TEXT_META, t.text_2);
    ui.add_space(8.0);
    if !can_run {
        note(
            ui,
            NoteKind::Warn,
            &crate::i18n::t("import.file.no_company"),
        );
        ui.add_space(8.0);
    }
    let running = file.state == FileImportState::Running;
    ui.add_enabled_ui(can_run && !running, |ui| {
        draw_choices(ui, file, choice_row);
        press = draw_path(ui, file);
    });
    let show = std::mem::take(&mut file.show_result);
    let progress = file.watch.as_ref().and_then(progress_line);
    if draw_result(ui, &file.state, progress, show) && can_run {
        press = FilePress::BringIn;
    }
    press
}

/// Masters or Transactions, and for masters what to do with one that exists.
fn draw_choices(
    ui: &mut Ui,
    file: &mut FileImport,
    choice_row: fn(&mut Ui, &str, bool) -> egui::Response,
) {
    let t = tokens(ui);
    {
        ui.label(
            RichText::new(crate::i18n::t("import.file.what"))
                .size(TEXT_META)
                .color(t.text_2),
        );
        ui.columns(2, |cols| {
            if let [masters, transactions] = cols {
                if choice_row(
                    masters,
                    &crate::i18n::t("import.file.masters"),
                    file.kind == Some(FileKind::Masters),
                )
                .clicked()
                {
                    file.kind = Some(FileKind::Masters);
                    file.active = true;
                }
                if choice_row(
                    transactions,
                    &crate::i18n::t("import.file.transactions"),
                    file.kind == Some(FileKind::Transactions),
                )
                .clicked()
                {
                    file.kind = Some(FileKind::Transactions);
                    file.active = true;
                }
            }
        });
        if file.kind == Some(FileKind::Masters) {
            ui.add_space(8.0);
            ui.label(
                RichText::new(crate::i18n::t("import.file.existing"))
                    .size(TEXT_META)
                    .color(t.text_2),
            );
            for (behaviour, key) in BEHAVIOURS {
                if choice_row(ui, &crate::i18n::t(key), file.behaviour == Some(behaviour)).clicked()
                {
                    file.behaviour = Some(behaviour);
                    file.active = true;
                }
                ui.add_space(4.0);
            }
        }
        if file.kind == Some(FileKind::Transactions) {
            draw_guid_choice(ui, file, choice_row);
        }
        if file.kind.is_some() {
            draw_backup_choice(ui, file, choice_row);
        }
    }
}

/// For transactions, whether a voucher with the same GUID is overwritten, and the re-import note.
fn draw_guid_choice(
    ui: &mut Ui,
    file: &mut FileImport,
    choice_row: fn(&mut Ui, &str, bool) -> egui::Response,
) {
    let t = tokens(ui);
    ui.add_space(8.0);
    ui.label(
        RichText::new(crate::i18n::t("import.file.guid"))
            .size(TEXT_META)
            .color(t.text_2),
    );
    for (on, key) in [
        (false, "import.file.guid_no"),
        (true, "import.file.guid_yes"),
    ] {
        let picked = file.vouchers.overwrite_same_guid == on;
        if choice_row(ui, &crate::i18n::t(key), picked).clicked() {
            file.vouchers.overwrite_same_guid = on;
            file.active = true;
        }
        ui.add_space(4.0);
    }
    // "Ensure to import this xml file only once. If import is done again and again,
    // transactions will get duplicated" (https://help.tallysolutions.com/import-data-faq/,
    // read 2026-11-27), and with overwrite on "the existing voucher gets overwritten".
    para(
        ui,
        &crate::i18n::t("import.file.reimport"),
        TEXT_META,
        t.text_2,
    );
}

/// Whether to take a backup of the company data before importing ("Select Yes to take a backup
/// of the company data before importing", help.tallysolutions.com/import-data-from-xml-or-json,
/// read 2026-11-27). No default: the page states none.
fn draw_backup_choice(
    ui: &mut Ui,
    file: &mut FileImport,
    choice_row: fn(&mut Ui, &str, bool) -> egui::Response,
) {
    let t = tokens(ui);
    ui.add_space(8.0);
    ui.label(
        RichText::new(crate::i18n::t("import.file.backup"))
            .size(TEXT_META)
            .color(t.text_2),
    );
    for (yes, key) in [
        (true, "import.file.backup_yes"),
        (false, "import.file.backup_no"),
    ] {
        if choice_row(ui, &crate::i18n::t(key), file.backup == Some(yes)).clicked() {
            file.backup = Some(yes);
            file.active = true;
        }
        ui.add_space(4.0);
    }
}

/// The path field, Choose file and Import the file.
/// Height of the path row: one button (`ui::button`'s 32 points).
const PATH_ROW_HEIGHT: f32 = 32.0;

fn draw_path(ui: &mut Ui, file: &mut FileImport) -> FilePress {
    let t = tokens(ui);
    let mut press = FilePress::None;
    {
        ui.add_space(4.0);
        let label = crate::i18n::t("import.file.path");
        ui.label(RichText::new(&label).size(TEXT_META).color(t.text_2));
        // Right to left: the button first, at the right edge, then the field takes what is left,
        // so the row never runs past the panel. The row is one button high: a bare right-to-left
        // layout takes the whole height left in the scroll area and centres the row in it.
        let row = egui::vec2(ui.available_width(), PATH_ROW_HEIGHT);
        ui.allocate_ui_with_layout(
            row,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let choose = crate::i18n::t("import.file.choose");
                if button_icon(
                    ui,
                    Some(Icon::File),
                    &choose,
                    Some("Ctrl+O"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    press = FilePress::Choose;
                }
                let field = a11y::text_edit(
                    ui,
                    &label,
                    crate::ui::form::line(&mut file.path)
                        .hint_text(crate::i18n::t("import.file.path_hint"))
                        .desired_width(ui.available_width()),
                );
                if std::mem::take(&mut file.focus_path) {
                    field.request_focus();
                }
                if field.has_focus() {
                    file.active = true;
                }
            },
        );
        ui.add_space(10.0);
        if button_icon(
            ui,
            Some(Icon::Upload),
            &crate::i18n::t("import.file.run"),
            None,
            ButtonKind::Primary,
        )
        .clicked()
        {
            press = FilePress::Import;
        }
    }
    press
}

/// The result under the form: the summary, then every exception in a two-column list, then the
/// ignored objects, the fields read but not imported, the numbers that changed and the vouchers
/// that look like repeats, each under its own heading. `true` when the user brings the repeats in.
fn draw_result(ui: &mut Ui, state: &FileImportState, progress: Option<String>, show: bool) -> bool {
    let t = tokens(ui);
    let reveal = |r: egui::Response| {
        if show {
            r.scroll_to_me(Some(egui::Align::TOP));
        }
    };
    let summary = match state {
        FileImportState::Idle => return false,
        FileImportState::Running => {
            ui.add_space(10.0);
            reveal(note(
                ui,
                NoteKind::Info,
                &progress.unwrap_or_else(|| crate::i18n::t("import.file.running")),
            ));
            return false;
        }
        FileImportState::Refused(u) => {
            ui.add_space(10.0);
            reveal(note(ui, NoteKind::Bad, &unsupported_text(u)));
            return false;
        }
        FileImportState::Failed(text) => {
            ui.add_space(10.0);
            reveal(note(
                ui,
                NoteKind::Bad,
                &crate::i18n::tf("import.file.error", &[("text", text)]),
            ));
            return false;
        }
        FileImportState::Imported(summary) => summary,
    };
    ui.add_space(10.0);
    reveal(note(
        ui,
        result_kind(summary),
        &[
            Some(summary_line(summary)),
            backup_line(summary),
            Some(crate::ui::shown_path::shown_path(&summary.path)),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n"),
    ));
    for (key, rows) in note_sections(summary) {
        if rows.is_empty() {
            continue;
        }
        ui.add_space(10.0);
        ui.label(
            RichText::new(crate::i18n::tf(key, &[("count", &rows.len().to_string())]))
                .font(bold_font(ui, TEXT_BODY))
                .color(t.text),
        );
        ui.add_space(4.0);
        for (object, reason) in rows {
            ui.columns(2, |cols| {
                if let [left, right] = cols {
                    para(left, &object, TEXT_BODY, t.text);
                    para(right, &reason, TEXT_BODY, t.text_2);
                }
            });
            ui.add_space(2.0);
        }
    }
    !summary.repeats.is_empty() && draw_bring_in(ui)
}

/// The note a finished import is shown in: the tick only when nothing was left out, renumbered or
/// refused, and the mark of a failure when something was refused and nothing went in.
fn result_kind(summary: &FileImportSummary) -> NoteKind {
    let went_in = summary
        .created
        .saturating_add(summary.altered)
        .saturating_add(summary.combined);
    if summary.errors > 0 && went_in == 0 {
        NoteKind::Bad
    } else if summary.errors > 0 || !summary.repeats.is_empty() || !summary.renumbered.is_empty() {
        NoteKind::Warn
    } else {
        NoteKind::Ok
    }
}

/// The summary's notes as the screen draws them: each section's title key with its rows, one
/// row an object in the left column and what happened to it in the right.
pub(super) fn note_sections(
    summary: &FileImportSummary,
) -> [(&'static str, Vec<(String, String)>); 5] {
    [
        (
            "import.file.exceptions",
            summary
                .exceptions
                .iter()
                .map(|e| (e.object.clone(), e.reason.clone()))
                .collect(),
        ),
        ("import.file.ignored", pairs(&summary.ignored_notes)),
        ("import.file.warnings", pairs(&summary.warnings)),
        ("import.renumbered", pairs(&summary.renumbered)),
        (
            "import.repeats",
            summary
                .repeats
                .iter()
                .map(|r| (r.note.object.clone(), r.note.note.clone()))
                .collect(),
        ),
    ]
}

/// Notes as (object, note) pairs, kept apart as the API gives them.
fn pairs(notes: &[ImportNote]) -> Vec<(String, String)> {
    notes
        .iter()
        .map(|n| (n.object.clone(), n.note.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ledgerly_api::{FileImportSummary, XmlImport};

    use super::result_kind;
    use crate::ui::note::NoteKind;

    fn done(created: usize, errors: usize) -> FileImportSummary {
        FileImportSummary {
            what: XmlImport::default_transactions(),
            path: PathBuf::new(),
            created,
            altered: 0,
            combined: 0,
            ignored: 0,
            errors,
            exceptions: Vec::new(),
            ignored_notes: Vec::new(),
            warnings: Vec::new(),
            repeats: Vec::new(),
            renumbered: Vec::new(),
            backup: None,
        }
    }

    // derived: nine refused and none in is a failure, nine refused and one in needs a look, and
    // only a run with nothing refused gets the tick.
    #[test]
    fn a_run_that_brought_nothing_in_has_no_tick() {
        assert_eq!(result_kind(&done(0, 9)), NoteKind::Bad);
        assert_eq!(result_kind(&done(1, 9)), NoteKind::Warn);
        assert_eq!(result_kind(&done(9, 0)), NoteKind::Ok);
    }
}
