//! The Start screen: the companies opened lately, shown when the app starts and the list is not
//! empty (mock `SCREENS.start`, state `start.recent`). With no list the app starts on company
//! setup instead.

mod listing;

use crate::i18n::Tr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Key, Modifiers, Rect, RichText, Sense, vec2};

use crate::recent::{self, GroupListing, RecentCompany};
use crate::screens::group_company::GroupFormScreen;
use crate::shell::navigate::{self, IMPORT_KEY};
use crate::shell::{GatewayScreen, KeyHint, spawn_file_job, spawn_worded_job};
use crate::theme::{RADIUS_S, TEXT_BODY, TEXT_H1, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, card::card, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};
use listing::{Listing, Wanted};

/// Said while the company files are read for a list or a form.
const READING: &str = "Reading the company files...";

/// The answer of the job that makes the group form: the form, or why the group cannot be read.
type FormAnswer = Result<GroupFormScreen, ledgerly_api::GroupError>;

/// What a press on the Start screen asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// Open the selected company.
    Open,
    /// Create a company.
    Create,
    /// Import from another app.
    Import,
    /// Pick a file.
    PickFile,
    /// Open a company another computer shares.
    Join,
    /// Go back to the open company (the F3 switch).
    Back,
    /// Create a group company.
    CreateGroup,
    /// Alter the selected group company.
    AlterGroup,
    /// Ask whether to delete the selected group company.
    AskDelete,
    /// Delete the group company that was asked about.
    ConfirmDelete,
    /// Leave the question without deleting.
    KeepGroup,
}

/// The answer of the job that deletes a group company's file.
enum Deleted {
    /// The file is gone.
    Done,
    /// It is not, and why.
    Failed(ledgerly_api::GroupError),
}

/// The Start screen.
pub struct StartScreen {
    dir: PathBuf,
    entries: Vec<RecentCompany>,
    selected: usize,
    picker: fn() -> Option<PathBuf>,
    /// The open on the file job's thread: the company and its name as read from the file.
    job: Option<Receiver<crate::recent::Opened>>,
    notice: Option<String>,
    opened: bool,
    /// The file being opened, for the gate that may follow.
    opening: Option<PathBuf>,
    /// The unlock or sign-in to show next (S23 gate).
    gate: Option<crate::screens::gate::GateScreen>,
    /// Opened with F3 from an open company: "Switch company", Esc goes back.
    switching: bool,
    /// The data folder the switch lists, for its lead line.
    folder: Option<PathBuf>,
    /// The row of the company open now, in the switch: drawn with a check.
    open_now: Option<usize>,
    /// The group companies in the data folder, listed under the companies (round s108).
    groups: Vec<GroupListing>,
    /// The data folder the groups are listed from and written to.
    group_folder: Option<PathBuf>,
    /// The list being read on a file job.
    listing: Listing,
    /// The group form being made on a file job.
    form: Option<Receiver<Result<FormAnswer, String>>>,
    /// The group file that is being deleted on a file job.
    deleting: Option<Receiver<Result<Deleted, String>>>,
    /// Asked whether to delete the selected group company.
    asking: bool,
}

impl std::fmt::Debug for StartScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartScreen")
            .field("entries", &self.entries.len())
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl StartScreen {
    /// The screen for `entries`, read from the list in `dir`; `dir` is where an opened company is
    /// recorded again.
    #[must_use]
    pub fn new(dir: PathBuf, entries: Vec<RecentCompany>) -> Self {
        Self {
            dir,
            entries,
            selected: 0,
            picker: crate::screens::setup::default_file_dialog,
            job: None,
            notice: None,
            opened: false,
            opening: None,
            gate: None,
            switching: false,
            folder: None,
            open_now: None,
            groups: Vec::new(),
            group_folder: None,
            listing: Listing::Done,
            form: None,
            deleting: None,
            asking: false,
        }
    }

    /// The same screen listing the group companies in `folder` under the companies. They are read
    /// on a file job once the screen is drawn ([`StartScreen::busy`] until then).
    #[must_use]
    pub fn with_group_folder(mut self, folder: Option<PathBuf>) -> Self {
        if folder.is_some() && !self.listing.pending() {
            self.listing = Listing::Due(Wanted::Groups);
        }
        self.group_folder = folder;
        self
    }

    /// The company switch over a group's report: every company of the data folder `folder` and of
    /// the list in `dir`, then the group companies, read on a file job. `open_now` is marked.
    #[must_use]
    pub fn switch_reading(
        dir: PathBuf,
        folder: Option<PathBuf>,
        open_now: Option<PathBuf>,
    ) -> Self {
        let mut screen = Self::new(dir, Vec::new());
        screen.switching = true;
        screen.listing = Listing::Due(Wanted::Switch(open_now));
        screen.folder.clone_from(&folder);
        screen.group_folder = folder;
        screen
    }

    /// The names of the group companies listed, top first.
    #[must_use]
    pub fn group_names(&self) -> Vec<String> {
        self.groups.iter().map(|g| g.name.clone()).collect()
    }

    /// The group row the keyboard is on, when it is on one.
    fn selected_group(&self) -> Option<&GroupListing> {
        self.selected
            .checked_sub(self.entries.len())
            .and_then(|i| self.groups.get(i))
    }

    /// Whether a group company row is selected.
    #[must_use]
    pub fn group_selected(&self) -> bool {
        self.selected_group().is_some()
    }

    /// The same screen as the company switch (F3): titled "Switch company", the open company
    /// marked, Esc going back to it.
    #[must_use]
    pub fn for_switch(mut self, open_now: Option<&std::path::Path>) -> Self {
        self.switching = true;
        (self.open_now, self.selected) = listing::mark_open(&mut self.entries, open_now);
        self
    }

    /// The same screen naming `folder` as the data folder its list comes from.
    #[must_use]
    pub fn with_folder(mut self, folder: Option<PathBuf>) -> Self {
        self.folder = folder;
        self
    }

    /// The same screen with `picker` as the file dialog of "Open a file".
    #[must_use]
    pub fn with_picker(mut self, picker: fn() -> Option<PathBuf>) -> Self {
        self.picker = picker;
        self
    }

    /// The names listed, top first.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|c| c.name.clone()).collect()
    }

    /// Each row's last-opened column, top first ("Open now" for the open company in the switch).
    #[must_use]
    pub fn last_opened(&self) -> Vec<String> {
        self.entries.iter().map(|c| c.last_opened.clone()).collect()
    }

    /// The row the keyboard is on.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Moves the selection by `delta` rows and stays inside the list.
    pub fn move_by(&mut self, delta: isize) {
        let last = self
            .entries
            .len()
            .saturating_add(self.groups.len())
            .saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    /// Starts opening the file at `path` in the background.
    fn open_path(&mut self, path: PathBuf) {
        if self.job.is_some() {
            return;
        }
        if let Some(gate) = crate::screens::gate::gate_for_file(&path, Some(self.dir.clone())) {
            self.gate = Some(gate);
            return;
        }
        self.opening = Some(path.clone());
        let dir = self.dir.clone();
        match spawn_file_job(move || recent::open_and_name(&path, Some(dir.as_path()))) {
            Ok(rx) => {
                self.job = Some(rx);
                self.notice = Some(crate::i18n::lit("Opening the company file..."));
            }
            Err(reason) => self.notice = Some(reason),
        }
    }

    /// Starts opening the selected company.
    pub fn open_selected(&mut self) {
        if let Some(entry) = self.entries.get(self.selected) {
            self.open_path(entry.path.clone());
        }
    }

    /// Opens the selected group company's reports, when a group row is selected and can be read.
    fn open_group(&self) -> Option<ScreenAction> {
        let group = self.selected_group().filter(|g| g.readable)?;
        Some(ScreenAction::Replace(Box::new(
            crate::screens::group_company::GroupReportScreen::new(
                group.path.clone(),
                self.dir.clone(),
                self.group_folder.clone(),
            )
            .opened_from_switch(self.switching),
        )))
    }

    /// Enter on a row: a group company's reports, or the company opened.
    fn open_row(&mut self) -> ScreenAction {
        if let Some(action) = self.open_group() {
            return action;
        }
        if self.group_selected() {
            self.notice = Some(crate::i18n::lit(
                "This file could not be read as a group company.",
            ));
        } else {
            self.open_selected();
        }
        ScreenAction::Stay
    }

    /// Starts making the form for a new group company, or for the selected one, on a file job: it
    /// lists the companies of the data folder and reads the group's file.
    fn group_form(&mut self, alter: bool) {
        let file = if alter {
            let Some(listing) = self.selected_group().filter(|g| g.readable) else {
                self.notice = Some(crate::i18n::lit(
                    "This file could not be read as a group company.",
                ));
                return;
            };
            Some(listing.path.clone())
        } else {
            None
        };
        let (dir, folder) = (self.dir.clone(), self.group_folder.clone());
        match spawn_worded_job(move || Ok(GroupFormScreen::open(dir, folder, file))) {
            Ok(rx) => {
                self.form = Some(rx);
                self.notice = Some(crate::i18n::lit(READING));
            }
            Err(why) => self.notice = Some(why),
        }
    }

    /// The form, once its job has made it.
    fn form_ready(&mut self) -> Option<ScreenAction> {
        let answer = match self.form.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(crate::i18n::lit(
                "The company files could not be listed; try again.",
            )),
        };
        self.form = None;
        self.notice = None;
        match answer {
            Ok(Ok(form)) => return Some(ScreenAction::Replace(Box::new(form))),
            Ok(Err(error)) => {
                self.notice = Some(crate::screens::group_company::error_text(&error));
            }
            Err(why) => self.notice = Some(why),
        }
        None
    }

    /// Takes the list its job has read. The row the keyboard is on is kept when only the groups,
    /// which stand under the companies, are new.
    fn take_list(&mut self) {
        let Some(answer) = self.listing.poll(&self.dir, self.group_folder.as_deref()) else {
            return;
        };
        match answer {
            Ok(listed) => {
                if let Some(companies) = listed.companies {
                    self.entries = companies.entries;
                    self.open_now = companies.open_now;
                    self.selected = companies.selected;
                }
                self.groups = listed.groups;
            }
            Err(why) => self.notice = Some(why),
        }
    }

    /// Takes what the group jobs have answered. While one is still at work the next frame is asked
    /// for: the answer comes from another thread, so nothing else would wake the window.
    fn take_answers(&mut self, ctx: &egui::Context) -> Option<ScreenAction> {
        let action = self.deleted().or_else(|| self.form_ready());
        if action.is_none() {
            self.take_list();
            if self.busy() {
                crate::ui::skeleton::poll_repaint(ctx);
            }
        }
        action
    }

    /// Whether the companies or the group companies are still being read, or a form is being made
    /// or a group deleted: an answer is to come.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.listing.pending() || self.form.is_some() || self.deleting.is_some()
    }

    /// Deletes the selected group file on a file job. Only the group file goes; its members are
    /// not opened.
    fn delete_group(&mut self) {
        self.asking = false;
        let Some(path) = self.selected_group().map(|g| g.path.clone()) else {
            return;
        };
        match spawn_file_job(move || {
            Ok(match ledgerly_api::GroupCompany::delete(&path) {
                Ok(()) => Deleted::Done,
                Err(error) => Deleted::Failed(error),
            })
        }) {
            Ok(rx) => self.deleting = Some(rx),
            Err(why) => self.notice = Some(why),
        }
    }

    /// The answer of the delete job: the picker again, listing the groups that are left.
    fn deleted(&mut self) -> Option<ScreenAction> {
        let answer = match self.deleting.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(crate::i18n::lit(
                "The group company could not be deleted; try again.",
            )),
        };
        self.deleting = None;
        match answer {
            Ok(Deleted::Done) => Some(ScreenAction::Replace(Box::new(start_again(
                &self.dir,
                self.group_folder.as_deref(),
            )))),
            Ok(Deleted::Failed(error)) => {
                self.notice = Some(crate::screens::group_company::error_text(&error));
                None
            }
            Err(why) => {
                self.notice = Some(why);
                None
            }
        }
    }

    fn collect(&mut self, ctx: &mut AppCtx) {
        let Some(rx) = self.job.as_ref() else { return };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("The company file could not be opened; try again.".to_owned())
            }
        };
        self.job = None;
        let path = self.opening.take();
        let opened = path.clone();
        match answer.and_then(|(api, named)| {
            crate::screens::gate::after_open(ctx, api, path, Some(self.dir.clone()))
                .map(|gate| (gate, named))
        }) {
            Ok((Some(gate), _)) => self.gate = Some(gate),
            Ok((None, named)) => {
                if named.is_some() {
                    ctx.opening = named;
                }
                ctx.company_file = opened;
                ctx.reset_to_home = true;
                self.opened = true;
            }
            Err(reason) => self.notice = Some(reason),
        }
    }

    fn take_keys(&mut self, ui: &egui::Ui) -> Option<Want> {
        let groups_on = !self.switching && self.group_folder.is_some();
        // The switch lists the groups to open them; altering and deleting are the picker's.
        let on_group = self.group_selected() && !self.switching;
        let asking = self.asking;
        ui.input_mut(|i| {
            if asking {
                if i.consume_key(Modifiers::NONE, Key::Enter) {
                    return Some(Want::ConfirmDelete);
                }
                return i
                    .consume_key(Modifiers::NONE, Key::Escape)
                    .then_some(Want::KeepGroup);
            }
            if groups_on && i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N) {
                return Some(Want::CreateGroup);
            }
            if on_group && i.consume_key(Modifiers::COMMAND, Key::Enter) {
                return Some(Want::AlterGroup);
            }
            if on_group && i.consume_key(Modifiers::ALT, Key::D) {
                return Some(Want::AskDelete);
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                return Some(Want::Create);
            }
            if i.consume_key(Modifiers::COMMAND, Key::J) {
                return Some(Want::Join);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                return Some(Want::Open);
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
            None
        })
    }

    /// The company rows. A double click asks to open the row.
    fn draw_rows(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        for (i, c) in self.entries.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            if i == self.selected {
                ui.painter().rect_filled(rect, RADIUS_S, t.accent_soft);
            }
            let left = rect.min + vec2(10.0, 6.0);
            ui.painter().text(
                left,
                egui::Align2::LEFT_TOP,
                &c.name,
                bold_font(ui, TEXT_BODY),
                t.text,
            );
            ui.painter().text(
                left + vec2(0.0, 20.0),
                egui::Align2::LEFT_TOP,
                detail_words(&c.detail),
                egui::FontId::proportional(TEXT_META),
                t.text_3,
            );
            ui.painter().text(
                egui::pos2(rect.right() - 160.0, rect.top() + 6.0),
                egui::Align2::RIGHT_TOP,
                &c.financial_year,
                egui::FontId::proportional(TEXT_BODY),
                t.text_2,
            );
            let shown = ui.painter().text(
                egui::pos2(rect.right() - 10.0, rect.top() + 6.0),
                egui::Align2::RIGHT_TOP,
                crate::ui::format::stored_date_in(&c.last_opened, &crate::i18n::current()),
                egui::FontId::proportional(TEXT_BODY),
                t.text_2,
            );
            if self.open_now == Some(i) {
                let size = 14.0;
                let at = egui::Rect::from_min_size(
                    egui::pos2(shown.left() - size - 4.0, shown.center().y - size / 2.0),
                    vec2(size, size),
                );
                crate::ui::icon::paint(ui.painter(), at, crate::ui::icon::Icon::Check, t.ok);
            }
            if response.clicked() {
                self.selected = i;
            }
            if response.double_clicked() {
                want = Some(Want::Open);
            }
        }
        want
    }

    /// The group company rows, under the companies. A double click asks to open the row.
    fn draw_group_rows(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let t = tokens(ui);
        let mut want = None;
        let first = self.entries.len();
        for (j, g) in self.groups.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            if first.saturating_add(j) == self.selected {
                ui.painter().rect_filled(rect, RADIUS_S, t.accent_soft);
            }
            let left = rect.min + vec2(10.0, 6.0);
            ui.painter().text(
                left,
                egui::Align2::LEFT_TOP,
                &g.name,
                bold_font(ui, TEXT_BODY),
                t.text,
            );
            ui.painter().text(
                left + vec2(0.0, 20.0),
                egui::Align2::LEFT_TOP,
                &g.detail,
                egui::FontId::proportional(TEXT_META),
                t.text_3,
            );
            if response.clicked() {
                self.selected = first.saturating_add(j);
            }
            if response.double_clicked() {
                self.selected = first.saturating_add(j);
                want = Some(Want::Open);
            }
        }
        want
    }

    /// The question before a group company is deleted: the members are not touched.
    fn draw_delete_question(&self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        let name = self.selected_group()?.name.clone();
        crate::ui::note::note(
            ui,
            crate::ui::note::NoteKind::Bad,
            &crate::i18n::lit("Delete this group company?"),
        );
        ui.label(RichText::new(name).font(bold_font(ui, TEXT_BODY)));
        para(
            ui,
            &crate::i18n::lit(
                "Only the group file is deleted. Its member companies are not touched.",
            ),
            TEXT_BODY,
            tokens(ui).text,
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if button(
                ui,
                &crate::i18n::lit("Delete"),
                Some("Enter"),
                ButtonKind::Danger,
            )
            .clicked()
            {
                want = Some(Want::ConfirmDelete);
            }
            if button(
                ui,
                &crate::i18n::lit("Cancel"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                want = Some(Want::KeepGroup);
            }
        });
        want
    }

    /// The buttons of the group companies: create, and alter and delete on a group row.
    fn draw_group_buttons(&self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        if self.switching || self.group_folder.is_none() {
            return want;
        }
        ui.horizontal(|ui| {
            if button(
                ui,
                &crate::i18n::lit("Create group company"),
                Some("Ctrl+Shift+N"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                want = Some(Want::CreateGroup);
            }
            if self.group_selected() {
                if button(
                    ui,
                    &crate::i18n::lit("Alter group"),
                    Some("Ctrl+Enter"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::AlterGroup);
                }
                if button(
                    ui,
                    &crate::i18n::lit("Delete group"),
                    Some("Alt+D"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    want = Some(Want::AskDelete);
                }
            }
        });
        want
    }

    /// The button row; the switch has no import.
    fn draw_buttons(&self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        let none = self.entries.is_empty() && self.groups.is_empty();
        ui.horizontal(|ui| {
            if !none
                && button(
                    ui,
                    &crate::i18n::lit("Open selected"),
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked()
            {
                want = Some(Want::Open);
            }
            if button(
                ui,
                &crate::i18n::lit("Create company"),
                Some("Ctrl+N"),
                if none {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
            )
            .clicked()
            {
                want = Some(Want::Create);
            }
            if !self.switching
                && button(
                    ui,
                    &crate::i18n::lit("Import from another app"),
                    None,
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                want = Some(Want::Import);
            }
            if button(
                ui,
                &crate::i18n::lit("Open a file"),
                None,
                ButtonKind::Secondary,
            )
            .clicked()
            {
                want = Some(Want::PickFile);
            }
            if self.switching
                && button(
                    ui,
                    &crate::i18n::lit("Back"),
                    Some("Esc"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                want = Some(Want::Back);
            }
        });
        want
    }

    fn draw(&mut self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        ui.add_space(40.0);
        let side = ((ui.available_width() - 760.0) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(760.0));
                card(ui, |ui| {
                    let t = tokens(ui);
                    if self.switching {
                        draw_switch_title(ui, &t);
                        ui.add_space(6.0);
                        let lead = self.folder.as_deref().map_or_else(
                            || crate::i18n::lit("The companies opened lately, A to Z."),
                            |folder| {
                                crate::i18n::tf(
                                    "s23.switch.lead",
                                    &[("folder", &crate::paths::display(folder))],
                                )
                            },
                        );
                        para(ui, &lead, TEXT_META, t.text_2);
                        ui.add_space(10.0);
                    } else {
                        draw_title_row(ui, &t);
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(crate::i18n::lit("Recent companies"))
                                .font(bold_font(ui, TEXT_BODY)),
                        );
                        ui.add_space(6.0);
                    }
                    if self.entries.is_empty() && self.groups.is_empty() {
                        let none = if self.listing.pending() {
                            crate::i18n::lit(READING)
                        } else {
                            crate::i18n::lit("There is no other company yet.")
                        };
                        para(ui, &none, TEXT_BODY, t.text);
                    } else {
                        draw_heads(ui);
                        if let Some(w) = self.draw_rows(ui) {
                            want = Some(w);
                        }
                        if let Some(w) = self.draw_group_rows(ui) {
                            want = Some(w);
                        }
                    }
                    ui.add_space(12.0);
                    if self.asking {
                        if let Some(w) = self.draw_delete_question(ui) {
                            want = Some(w);
                        }
                    } else {
                        if let Some(w) = self.draw_buttons(ui) {
                            want = Some(w);
                        }
                        ui.add_space(6.0);
                        if let Some(w) = self.draw_group_buttons(ui) {
                            want = Some(w);
                        }
                    }
                    ui.add_space(12.0);
                    if crate::screens::lan::join_line(ui) {
                        want = Some(Want::Join);
                    }
                    if let Some(text) = &self.notice {
                        ui.add_space(8.0);
                        para(ui, text, TEXT_META, t.text_3);
                    }
                });
            });
        });
        want
    }
}

/// The picker listed again, after a group company was made, altered or deleted, or when its
/// reports are left: the companies of the list in `dir` and the group companies in `folder`, read
/// on a file job.
#[must_use]
pub fn start_again(dir: &std::path::Path, folder: Option<&std::path::Path>) -> StartScreen {
    let mut screen = StartScreen::new(dir.to_path_buf(), Vec::new());
    screen.listing = Listing::Due(Wanted::Picker);
    screen.group_folder = folder.map(std::path::Path::to_path_buf);
    screen
}

/// The column heads of the company list.
fn draw_heads(ui: &mut egui::Ui) {
    let t = tokens(ui);
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    for (x, align, text) in [
        (
            head.left() + 10.0,
            egui::Align2::LEFT_CENTER,
            &crate::i18n::lit("Company"),
        ),
        (
            head.right() - 160.0,
            egui::Align2::RIGHT_CENTER,
            &crate::i18n::lit("Financial year"),
        ),
        (
            head.right() - 10.0,
            egui::Align2::RIGHT_CENTER,
            &crate::i18n::lit("Last opened"),
        ),
    ] {
        ui.painter().text(
            egui::pos2(x, head.center().y),
            align,
            text,
            bold_font(ui, TEXT_META),
            t.text_3,
        );
    }
}

impl Screen for StartScreen {
    fn title(&self, tr: &Tr) -> String {
        if self.switching {
            tr.lit("Switch company")
        } else {
            "Start".to_owned()
        }
    }

    fn shows_breadcrumbs(&self) -> bool {
        !self.switching
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.switching && self.entries.is_empty() && self.groups.is_empty() {
            return vec![
                KeyHint::new("", tr.lit("Switch company")),
                KeyHint::new("Ctrl+N", tr.lit("Create company")),
                KeyHint::new("Ctrl+J", tr.t("lan.join.key")),
                KeyHint::new("Esc", tr.lit("Back")),
            ];
        }
        if self.switching {
            return vec![
                KeyHint::new("", tr.lit("Switch company")),
                KeyHint::new("J / K", tr.lit("Move")),
                KeyHint::new("Enter", tr.lit("Open")),
                KeyHint::new("Ctrl+N", tr.lit("Create company")),
                KeyHint::new("Ctrl+J", tr.t("lan.join.key")),
                KeyHint::new("Esc", tr.lit("Back")),
            ];
        }
        if self.asking {
            return vec![
                KeyHint::new("", tr.lit("Delete group")),
                KeyHint::new("Enter", tr.lit("Delete")),
                KeyHint::new("Esc", tr.lit("Cancel")),
            ];
        }
        let mut hints = vec![
            KeyHint::new("", "Start"),
            KeyHint::new("J / K", "Move"),
            KeyHint::new("Enter", "Open"),
            KeyHint::new("Ctrl+N", "Create"),
        ];
        if self.group_folder.is_some() {
            hints.push(KeyHint::new("Ctrl+Shift+N", tr.lit("Create group company")));
        }
        if self.group_selected() {
            hints.push(KeyHint::new("Ctrl+Enter", tr.lit("Alter group")));
            hints.push(KeyHint::new("Alt+D", tr.lit("Delete group")));
        }
        hints.push(KeyHint::new("Ctrl+J", tr.t("lan.join.key")));
        hints.push(KeyHint::new("Esc", "Quit"));
        hints
    }

    fn opening_company(&self) -> bool {
        self.job.is_some()
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.entries
            .get(self.selected)
            .map(|c| c.name.clone())
            .or_else(|| self.selected_group().map(|g| g.name.clone()))
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.collect(ctx);
        if let Some(action) = self.take_answers(ui.ctx()) {
            return action;
        }
        if std::mem::take(&mut self.opened) {
            return ScreenAction::Replace(Box::new(GatewayScreen::new()));
        }
        if let Some(gate) = self.gate.take() {
            return ScreenAction::Push(Box::new(gate));
        }
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
            // The file opens on another thread: the status, then Home's shape (s28).
            let status = self
                .notice
                .clone()
                .unwrap_or_else(|| crate::i18n::lit("Opening the company file..."));
            crate::screens::home::draw::opening(ui, &status);
            return ScreenAction::Stay;
        }
        let keyed = self.take_keys(ui);
        let drawn = self.draw(ui);
        let want = keyed.or(drawn);
        if want.is_some() && self.form.take().is_some() {
            // Something else is asked for, so the form being made is not wanted.
            self.notice = None;
        }
        match want {
            None => ScreenAction::Stay,
            Some(Want::Open) => self.open_row(),
            Some(asked @ (Want::CreateGroup | Want::AlterGroup)) => {
                self.group_form(asked == Want::AlterGroup);
                crate::ui::skeleton::poll_repaint(ui.ctx());
                ScreenAction::Stay
            }
            Some(Want::AskDelete) => {
                self.asking = self.group_selected();
                ScreenAction::Stay
            }
            Some(Want::ConfirmDelete) => {
                self.delete_group();
                crate::ui::skeleton::poll_repaint(ui.ctx());
                ScreenAction::Stay
            }
            Some(Want::KeepGroup) => {
                self.asking = false;
                ScreenAction::Stay
            }
            Some(Want::Create) => {
                let setup = Box::new(
                    crate::screens::setup::SetupScreen::default().with_recent_dir(self.dir.clone()),
                );
                // From the switch, Esc on the wizard goes back to the open company.
                if self.switching {
                    ScreenAction::Push(setup)
                } else {
                    ScreenAction::Replace(setup)
                }
            }
            Some(Want::Import) => match navigate::screen_for_key(IMPORT_KEY, ctx) {
                Some(Ok(screen)) => ScreenAction::Push(screen),
                Some(Err(e)) => {
                    self.notice = Some(e.to_string());
                    ScreenAction::Stay
                }
                None => {
                    self.notice = Some("that screen is not available yet".to_owned());
                    ScreenAction::Stay
                }
            },
            Some(Want::Join) => {
                ScreenAction::Push(Box::new(crate::screens::lan::JoinScreen::default()))
            }
            Some(Want::Back) => ScreenAction::Pop,
            Some(Want::PickFile) => {
                if let Some(path) = (self.picker)() {
                    self.open_path(path);
                }
                ScreenAction::Stay
            }
        }
    }
}

/// The switch's title row (mock `start.switch`): "Switch company" at the left, the key at the
/// right.
fn draw_switch_title(ui: &mut egui::Ui, t: &crate::theme::Tokens) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(
        row.left_center(),
        egui::Align2::LEFT_CENTER,
        crate::i18n::lit("Switch company"),
        bold_font(ui, TEXT_H1),
        t.text,
    );
    ui.painter().text(
        row.right_center(),
        egui::Align2::RIGHT_CENTER,
        crate::i18n::lit("F3 from any screen"),
        egui::FontId::proportional(TEXT_META),
        t.text_3,
    );
}

/// The mock's `.spread` row: the name at the left, the meta text and a check at the right, painted
/// in place on one row.
fn draw_title_row(ui: &mut egui::Ui, t: &crate::theme::Tokens) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(
        row.left_center(),
        egui::Align2::LEFT_CENTER,
        "Ledgerly",
        bold_font(ui, TEXT_H1),
        t.text,
    );
    let check = Rect::from_center_size(
        egui::pos2(row.right() - 7.0, row.center().y),
        vec2(14.0, 14.0),
    );
    icon::paint(ui.painter(), check, Icon::Check, t.text_3);
    ui.painter().text(
        egui::pos2(check.left() - 6.0, row.center().y),
        egui::Align2::RIGHT_CENTER,
        crate::i18n::lit("Saved on this computer"),
        egui::FontId::proportional(TEXT_META),
        t.text_3,
    );
}
/// The line under a company's name in the language on screen. The list keeps it in English
/// ("Partnership firm \u{b7} Maharashtra"); the kind is translated, the state's name is as the law's
/// list has it.
fn detail_words(detail: &str) -> String {
    match detail.split_once(" \u{b7} ") {
        Some((kind, state)) => format!("{} \u{b7} {state}", crate::i18n::lit(kind)),
        None => crate::i18n::lit(detail),
    }
}
