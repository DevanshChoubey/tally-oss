//! The Start screen: the companies opened lately, shown when the app starts and the list is not
//! empty (mock `SCREENS.start`, state `start.recent`). With no list the app starts on company
//! setup instead.

use crate::i18n::Tr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Key, Modifiers, Rect, RichText, Sense, vec2};

use crate::recent::{self, RecentCompany};
use crate::shell::navigate::{self, IMPORT_KEY};
use crate::shell::{GatewayScreen, KeyHint, spawn_file_job};
use crate::theme::{RADIUS_S, TEXT_BODY, TEXT_H1, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, card::card, para, tokens};
use crate::{AppCtx, Screen, ScreenAction};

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
        }
    }

    /// The same screen as the company switch (F3): titled "Switch company", the open company
    /// marked, Esc going back to it.
    #[must_use]
    pub fn for_switch(mut self, open_now: Option<&std::path::Path>) -> Self {
        self.switching = true;
        if let Some(open) = open_now {
            // The same file can be named two ways (a link, `..`), so the paths are compared as
            // the file system resolves them.
            let same =
                |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            let open = same(open);
            for (i, entry) in self.entries.iter_mut().enumerate() {
                if same(&entry.path) == open {
                    entry.detail = format!("{} · {}", entry.detail, crate::i18n::lit("open now"));
                    // UX review F-27: the open company's last-opened column says so, with a check,
                    // instead of a date or "Not opened yet".
                    entry.last_opened = crate::i18n::lit("Open now");
                    self.open_now = Some(i);
                }
            }
            if let Some(other) = self.entries.iter().position(|e| same(&e.path) != open) {
                self.selected = other;
            }
        }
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
        let last = self.entries.len().saturating_sub(1);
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
                self.notice = Some("Opening the company file...".to_owned());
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
        ui.input_mut(|i| {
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
                &c.detail,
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
                &c.last_opened,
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

    /// The button row; the switch has no import.
    fn draw_buttons(&self, ui: &mut egui::Ui) -> Option<Want> {
        let mut want = None;
        let none = self.entries.is_empty();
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
                    if self.entries.is_empty() {
                        let none = crate::i18n::lit("There is no other company yet.");
                        para(ui, &none, TEXT_BODY, t.text);
                    } else {
                        draw_heads(ui);
                        if let Some(w) = self.draw_rows(ui) {
                            want = Some(w);
                        }
                    }
                    ui.add_space(12.0);
                    if let Some(w) = self.draw_buttons(ui) {
                        want = Some(w);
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
        if self.switching && self.entries.is_empty() {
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
        vec![
            KeyHint::new("", "Start"),
            KeyHint::new("J / K", "Move"),
            KeyHint::new("Enter", "Open"),
            KeyHint::new("Ctrl+N", "Create"),
            KeyHint::new("Ctrl+J", tr.t("lan.join.key")),
            KeyHint::new("Esc", "Quit"),
        ]
    }

    fn opening_company(&self) -> bool {
        self.job.is_some()
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.entries.get(self.selected).map(|c| c.name.clone())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.collect(ctx);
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
        match keyed.or(drawn) {
            None => ScreenAction::Stay,
            Some(Want::Open) => {
                self.open_selected();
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
