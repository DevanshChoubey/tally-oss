//! Creating and altering a group company (mock `group.create`, `group.alter` and their refusals).
//! The members are marked in the list of the companies the picker knows; the group is checked and
//! written on a file job (`GroupCompany::new` reads each member's name and the day its books begin).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Id, Key, Modifiers, RichText, Sense, vec2};
use ledgerly_api::{GROUP_FILE_EXTENSION, GroupCompany, GroupError};

use super::period::typed_date;
use super::words;
use crate::i18n::{Tr, lit};
use crate::recent::{self, RecentCompany};
use crate::screens::report_view::parse_period_date;
use crate::shell::{KeyHint, spawn_file_job};
use crate::theme::{RADIUS_S, TEXT_BODY, TEXT_H2, TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{bold_font, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// A company the group can take as a member.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    path: PathBuf,
    name: String,
    detail: String,
    marked: bool,
}

/// The part of the form the keyboard is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Start,
    Members,
}

impl Field {
    fn next(self) -> Self {
        match self {
            Field::Name => Field::Start,
            Field::Start => Field::Members,
            Field::Members => Field::Name,
        }
    }
}

/// Why the form could not be saved.
#[derive(Debug)]
enum Fail {
    /// A sentence of the screen's own, in the language it was made in.
    Text(String),
    /// The group cannot be made, or its file cannot be written.
    Group(GroupError),
    /// A group company of this name is already there.
    Exists,
    /// The file system's own words.
    Io(String),
}

impl Fail {
    /// The words in the language on screen.
    fn words(&self) -> String {
        match self {
            Fail::Text(text) | Fail::Io(text) => text.clone(),
            Fail::Group(error) => words::error_text(error),
            Fail::Exists => lit("A group company with this name already exists."),
        }
    }
}

/// The answer of the save job.
enum Saved {
    /// The group is written.
    Done,
    /// It is not, and why.
    Failed(Fail),
}

/// What a frame of the form asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Save,
    Leave,
}

/// The form that creates a group company, or alters one that exists.
pub struct GroupFormScreen {
    dir: PathBuf,
    folder: Option<PathBuf>,
    file: Option<PathBuf>,
    name: String,
    start: String,
    candidates: Vec<Candidate>,
    cursor: usize,
    field: Field,
    focused: Option<Field>,
    job: Option<Receiver<Result<Saved, String>>>,
    error: Option<Fail>,
    saved: bool,
}

impl std::fmt::Debug for GroupFormScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupFormScreen")
            .field("name", &self.name)
            .field("candidates", &self.candidates.len())
            .finish_non_exhaustive()
    }
}

/// The same file as the file system resolves it, so two spellings of one path are one.
fn same(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Characters a file name cannot hold on some system.
fn bad_file_name(name: &str) -> bool {
    name.chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

impl GroupFormScreen {
    /// The form for a new group, or for the group in `file`, with the companies of the picker's list
    /// and the data folder as candidates. It reads those files, so it runs on a file job.
    ///
    /// # Errors
    /// [`GroupError::File`] when the group's file cannot be read.
    pub(crate) fn open(
        dir: PathBuf,
        folder: Option<PathBuf>,
        file: Option<PathBuf>,
    ) -> Result<Self, GroupError> {
        let companies = companies_for_group(&dir, folder.as_deref());
        Ok(match file {
            None => Self::create(dir, folder, &companies),
            Some(file) => {
                let group = GroupCompany::load(&file)?;
                Self::alter(dir, folder, file, &group, &companies)
            }
        })
    }

    /// A form for a new group. `companies` are the companies the picker knows; `dir` is the
    /// picker's list folder and `folder` the data folder the group file is written to.
    #[must_use]
    pub fn create(dir: PathBuf, folder: Option<PathBuf>, companies: &[RecentCompany]) -> Self {
        Self {
            dir,
            folder,
            file: None,
            name: String::new(),
            start: String::new(),
            candidates: companies
                .iter()
                .map(|c| Candidate {
                    path: c.path.clone(),
                    name: c.name.clone(),
                    detail: c.detail.clone(),
                    marked: false,
                })
                .collect(),
            cursor: 0,
            field: Field::Name,
            focused: None,
            job: None,
            error: None,
            saved: false,
        }
    }

    /// A form that alters the group in `file`: its members are marked, and a member the picker
    /// does not list is added to the list so it can be unmarked.
    #[must_use]
    pub fn alter(
        dir: PathBuf,
        folder: Option<PathBuf>,
        file: PathBuf,
        group: &GroupCompany,
        companies: &[RecentCompany],
    ) -> Self {
        let mut form = Self::create(dir, folder, companies);
        form.file = Some(file);
        form.name.clone_from(&group.name);
        form.start = typed_date(group.from);
        for member in &group.members {
            let wanted = same(&member.path);
            match form.candidates.iter_mut().find(|c| same(&c.path) == wanted) {
                Some(found) => found.marked = true,
                None => form.candidates.push(Candidate {
                    path: member.path.clone(),
                    name: member.name.clone(),
                    detail: String::new(),
                    marked: true,
                }),
            }
        }
        form
    }

    /// Types the name (for a capture or a test that does not drive the text field).
    pub fn set_name(&mut self, name: &str) {
        name.clone_into(&mut self.name);
    }

    /// Types the start date.
    pub fn set_start(&mut self, start: &str) {
        start.clone_into(&mut self.start);
    }

    /// The companies listed, top first, each with whether it is marked.
    #[must_use]
    pub fn members_marked(&self) -> Vec<(String, bool)> {
        self.candidates
            .iter()
            .map(|c| (c.name.clone(), c.marked))
            .collect()
    }

    /// The refusal on screen, if any, in the language on screen.
    #[must_use]
    pub fn refusal(&self) -> Option<String> {
        self.error.as_ref().map(Fail::words)
    }

    /// The name typed so far.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Marks or unmarks the company under the cursor.
    pub fn toggle(&mut self) {
        if let Some(c) = self.candidates.get_mut(self.cursor) {
            c.marked = !c.marked;
        }
    }

    /// Moves the cursor in the list of companies, staying inside it.
    pub fn move_by(&mut self, delta: isize) {
        let last = self.candidates.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Starts saving: reads the start date, then checks and writes the group on a file job.
    fn save(&mut self) {
        if self.job.is_some() {
            return;
        }
        self.error = None;
        let Ok(from) = parse_period_date(&self.start) else {
            self.error = Some(Fail::Text(lit("Type the date as DD-MM-YYYY.")));
            return;
        };
        let name = self.name.trim().to_owned();
        if bad_file_name(&name) {
            self.error = Some(Fail::Text(lit(
                "Use a name without slashes, colons or other file name symbols.",
            )));
            return;
        }
        let paths: Vec<PathBuf> = self
            .candidates
            .iter()
            .filter(|c| c.marked)
            .map(|c| c.path.clone())
            .collect();
        let creating = self.file.is_none();
        let target = self.file.clone().or_else(|| {
            self.folder
                .as_ref()
                .map(|f| f.join(format!("{name}.{GROUP_FILE_EXTENSION}")))
        });
        let Some(target) = target else {
            self.error = Some(Fail::Text(lit(
                "There is no data folder to keep the group company in.",
            )));
            return;
        };
        match spawn_file_job(move || Ok(write_group(&name, &paths, from, &target, creating))) {
            Ok(rx) => self.job = Some(rx),
            Err(why) => self.error = Some(Fail::Io(why)),
        }
    }

    fn collect(&mut self) {
        let Some(rx) = self.job.as_ref() else { return };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err(lit("The group company could not be saved; try again."))
            }
        };
        self.job = None;
        match answer {
            Ok(Saved::Done) => self.saved = true,
            Ok(Saved::Failed(fail)) => self.refuse(fail),
            Err(why) => self.refuse(Fail::Text(why)),
        }
    }

    /// Shows why the save job stopped. The fields were not drawn while it ran, so egui took the
    /// keyboard from the one that had it; the field is given it again when it is drawn.
    fn refuse(&mut self, fail: Fail) {
        self.error = Some(fail);
        self.focused = None;
    }

    fn take_keys(&mut self, ui: &egui::Ui) -> Option<Want> {
        let in_text = self.field != Field::Members;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::S) {
                return Some(Want::Save);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                return Some(Want::Leave);
            }
            if i.consume_key(Modifiers::NONE, Key::Tab) {
                self.field = self.field.next();
            }
            if !in_text {
                if i.consume_key(Modifiers::NONE, Key::Space) {
                    self.toggle();
                }
                if i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown)
                {
                    self.move_by(1);
                }
                if i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp)
                {
                    self.move_by(-1);
                }
            }
            None
        })
    }

    fn draw_text_fields(&mut self, ui: &mut egui::Ui) {
        let t = tokens(ui);
        for (field, label, id) in [
            (Field::Name, lit("Name"), Id::unique("group_name")),
            (Field::Start, lit("Starts on"), Id::unique("group_start")),
        ] {
            ui.add_space(8.0);
            ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
            if field == Field::Start {
                ui.label(
                    RichText::new(lit("Type the date as DD-MM-YYYY."))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
            }
            let text = if field == Field::Name {
                &mut self.name
            } else {
                &mut self.start
            };
            let edit = egui::TextEdit::singleline(text)
                .id(id)
                .font(egui::FontId::proportional(TEXT_INPUT))
                .desired_width(320.0);
            let response = ui.add(edit);
            if response.gained_focus() {
                self.field = field;
            }
            if self.field == field && self.focused != Some(field) {
                response.request_focus();
                self.focused = Some(field);
            }
            if self.field != field && response.has_focus() {
                response.surrender_focus();
            }
        }
    }

    fn draw_members(&mut self, ui: &mut egui::Ui) {
        let t = tokens(ui);
        ui.add_space(14.0);
        ui.label(RichText::new(lit("Member companies")).font(bold_font(ui, TEXT_H2)));
        para(
            ui,
            &lit("Choose two or more. Space marks a company."),
            TEXT_META,
            t.text_2,
        );
        ui.add_space(6.0);
        let in_list = self.field == Field::Members;
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for (i, c) in self.candidates.iter().enumerate() {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    if in_list && i == self.cursor {
                        ui.painter().rect_filled(rect, RADIUS_S, t.accent_soft);
                    }
                    let mark = if c.marked { "[x]" } else { "[ ]" };
                    let at = rect.min + vec2(10.0, 6.0);
                    ui.painter().text(
                        at,
                        egui::Align2::LEFT_TOP,
                        mark,
                        egui::FontId::monospace(TEXT_BODY),
                        t.text,
                    );
                    ui.painter().text(
                        at + vec2(34.0, 0.0),
                        egui::Align2::LEFT_TOP,
                        &c.name,
                        bold_font(ui, TEXT_BODY),
                        t.text,
                    );
                    ui.painter().text(
                        at + vec2(34.0, 18.0),
                        egui::Align2::LEFT_TOP,
                        &c.detail,
                        egui::FontId::proportional(TEXT_META),
                        t.text_3,
                    );
                    if response.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.cursor = i;
            self.field = Field::Members;
            self.toggle();
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        let title = self.title_text();
        let sub = lit(
            "A group company has no books of its own. Its reports add up the reports of its member companies.",
        );
        page_head(ui, &title, Some(&sub), |_| {});
        card(ui, |ui| {
            if let Some(fail) = &self.error {
                note(ui, NoteKind::Bad, &fail.words());
            }
            self.draw_text_fields(ui);
            self.draw_members(ui);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if button(ui, &lit("Save"), Some("Ctrl+S"), ButtonKind::Primary).clicked() {
                    want = Some(Want::Save);
                }
                if button(ui, &lit("Cancel"), Some("Esc"), ButtonKind::Secondary).clicked() {
                    want = Some(Want::Leave);
                }
            });
        });
        want
    }

    fn title_text(&self) -> String {
        if self.file.is_some() {
            lit("Alter group company")
        } else {
            lit("Create group company")
        }
    }

    /// The picker the form came from, listing the groups again.
    fn back(&self) -> ScreenAction {
        ScreenAction::Replace(Box::new(crate::screens::start::start_again(
            &self.dir,
            self.folder.as_deref(),
        )))
    }
}

/// Checks the group and writes its file. A new group never overwrites a file that is there.
fn write_group(
    name: &str,
    paths: &[PathBuf],
    from: ledgerly_core::Date,
    target: &Path,
    creating: bool,
) -> Saved {
    let group = match GroupCompany::new(name, paths, from) {
        Ok(group) => group,
        Err(error) => return Saved::Failed(Fail::Group(error)),
    };
    if creating && target.exists() {
        return Saved::Failed(Fail::Exists);
    }
    if let Some(parent) = target.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        return Saved::Failed(Fail::Io(error.to_string()));
    }
    match group.save(target) {
        Ok(()) => Saved::Done,
        Err(error) => Saved::Failed(Fail::Group(error)),
    }
}

impl Screen for GroupFormScreen {
    fn title(&self, tr: &Tr) -> String {
        if self.file.is_some() {
            tr.lit("Alter group company")
        } else {
            tr.lit("Create group company")
        }
    }

    fn shows_breadcrumbs(&self) -> bool {
        false
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("", self.title(tr)),
            KeyHint::new("Tab", tr.lit("Next field")),
            KeyHint::new("J / K", tr.lit("Move")),
            KeyHint::new("Space", tr.lit("Mark")),
            KeyHint::new("Ctrl+S", tr.lit("Save")),
            KeyHint::new("Esc", tr.lit("Cancel")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.candidates.get(self.cursor).map(|c| c.name.clone())
    }

    fn ui(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        self.collect();
        if self.saved {
            return self.back();
        }
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            para(
                ui,
                &lit("Saving the group company..."),
                TEXT_BODY,
                tokens(ui).text_2,
            );
            return ScreenAction::Stay;
        }
        let keyed = self.take_keys(ui);
        let drawn = self.draw(ui);
        match keyed.or(drawn) {
            None => ScreenAction::Stay,
            Some(Want::Save) => {
                self.save();
                ScreenAction::Stay
            }
            Some(Want::Leave) => self.back(),
        }
    }
}

/// The candidates the picker offers a new group: the companies of the picker's list and the data
/// folder, A to Z.
fn companies_for_group(dir: &Path, folder: Option<&Path>) -> Vec<RecentCompany> {
    let listed = recent::load(dir).unwrap_or_default();
    recent::switch_list(folder, listed)
}
