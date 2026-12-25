//! The Cost centre classes screen (round s111): each class with the cost centres it gives a line
//! to and their percentages ([`ledgerly_api::CostClass`]; the engine module has the source).
//!
//! Alt+C opens a new class, Enter the class on the cursor, Ctrl+A saves, Alt+D deletes the open
//! class. A class is used on a voucher line's cost centres
//! ([`crate::screens::voucher_entry`]).

use std::str::FromStr;

use egui::{Id, Key, Modifiers, RichText, Ui};
use ledgerly_api::{Api, CostClass, CostClassPart};
use ledgerly_core::{CostCentreId, Decimal, Outcome};

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::currencies::refusal;
use crate::screens::home::draw::{split, title};
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::form::{self, FormKey, Stop};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_with;
use crate::ui::pick::{self, PickOption};
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

const COLUMNS: [Width; 2] = [Width::Fixed(200.0), Width::Rest];

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The classes, by name.
    pub classes: Vec<CostClass>,
    /// The cost centres, each with its category.
    centres: Vec<PickOption<CostCentreId>>,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassesState {
    /// The classes are being read.
    Loading,
    /// They were read.
    Ready(Read),
    /// They could not be read.
    Failed(String),
}

/// One cost centre of the open form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartForm {
    /// The centre; `None` until one is picked.
    pub centre: Option<CostCentreId>,
    /// Its percentage as typed.
    pub percent: String,
}

/// The open form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassForm {
    /// The class name.
    pub name: String,
    /// The centres; a line with neither a centre nor a percentage counts for nothing.
    pub parts: Vec<PartForm>,
}

/// The Cost centre classes screen.
#[derive(Debug)]
pub struct CostClassesScreen {
    state: ClassesState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<ClassForm>,
    /// The class being altered as it was when the form opened.
    opened: Option<CostClass>,
    form_error: Option<String>,
    job: Latest<Result<(), String>>,
    note: Option<String>,
}

impl Default for CostClassesScreen {
    fn default() -> Self {
        Self::new()
    }
}

/// What the form's buttons or keys asked for this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    save: bool,
    close: bool,
    delete: bool,
}

impl CostClassesScreen {
    /// The screen, before it has read the classes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: ClassesState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            opened: None,
            form_error: None,
            job: Latest::default(),
            note: None,
        }
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &ClassesState {
        &self.state
    }

    /// The classes, when they were read.
    #[must_use]
    pub fn classes(&self) -> &[CostClass] {
        match &self.state {
            ClassesState::Ready(read) => &read.classes,
            ClassesState::Loading | ClassesState::Failed(_) => &[],
        }
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut ClassForm> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// Whether a call is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_pending() || self.job.is_pending()
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started || (self.load.is_stale() && !self.job.is_pending()) {
            self.started = true;
            self.load.start(worker, read_all);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => ClassesState::Ready(read),
                Done::Ready(Err(why)) => ClassesState::Failed(why),
                Done::Lost => ClassesState::Failed(t("currencies.worker_stopped")),
            };
            let last = self.classes().len().saturating_sub(1);
            self.selected = self.selected.min(last);
        }
        if let Some(done) = self.job.poll() {
            match done {
                Done::Ready(Ok(())) => {
                    self.close_form();
                    self.note = Some(t("cost_class.saved"));
                }
                Done::Ready(Err(why)) => self.refuse(&why),
                Done::Lost => self.refuse(&t("currencies.worker_stopped")),
            }
            self.load.start(worker, read_all);
        }
    }

    fn refuse(&mut self, why: &str) {
        self.form_error = Some(tf("currencies.not_saved", &[("why", why)]));
    }

    fn close_form(&mut self) {
        self.form = None;
        self.opened = None;
        self.form_error = None;
    }

    /// Opens the form on `class`, or on a new one.
    fn open(&mut self, ctx: &egui::Context, class: Option<CostClass>) {
        self.form = Some(class.as_ref().map_or_else(ClassForm::default, |c| {
            ClassForm {
                name: c.name.clone(),
                parts: c
                    .parts
                    .iter()
                    .map(|p| PartForm {
                        centre: Some(p.centre),
                        percent: p.percent.normalize().to_string(),
                    })
                    .collect(),
            }
        }));
        self.opened = class;
        self.form_error = None;
        self.note = None;
        form::focus_first(ctx, form_id());
    }

    /// The class the form gives.
    fn class(&self) -> Result<CostClass, String> {
        let (Some(form), ClassesState::Ready(read)) = (&self.form, &self.state) else {
            return Err(t("cost_class.err.centre"));
        };
        let mut parts = Vec::new();
        for part in &form.parts {
            let typed = part.percent.trim().trim_end_matches('%').trim();
            if part.centre.is_none() && typed.is_empty() {
                continue;
            }
            let centre = part.centre.ok_or_else(|| t("cost_class.err.centre"))?;
            let option = read.centres.iter().find(|o| o.value == centre);
            parts.push(CostClassPart {
                centre,
                name: option.map_or_else(String::new, |o| o.name.clone()),
                percent: Decimal::from_str(typed)
                    .map_err(|_| tf("cost_class.err.percent", &[("text", typed)]))?,
            });
        }
        Ok(CostClass {
            name: form.name.clone(),
            parts,
        })
    }

    fn act(&mut self, asked: Asked, worker: Option<&ApiWorker>) {
        if asked.close {
            self.close_form();
            return;
        }
        let Some(worker) = worker.filter(|_| asked.save || asked.delete) else {
            return;
        };
        if self.job.is_pending() {
            return;
        }
        let new = if asked.delete {
            None
        } else {
            match self.class() {
                Ok(class) => Some(class),
                Err(why) => return self.refuse(&why),
            }
        };
        let opened = self.opened.clone();
        self.form_error = None;
        self.job
            .start(worker, move |api: &mut Api| save(api, opened.as_ref(), new));
    }

    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if self.form.is_some() {
            // An open list keeps the first Esc for itself.
            let listing = pick::focused_list_open(ui.ctx());
            let altering = self.opened.is_some();
            let past_last = form::keys(ui, form_id()) == FormKey::PastLast;
            let asked = ui.input_mut(|i| Asked {
                save: i.consume_key(Modifiers::COMMAND, Key::A) || past_last,
                close: !listing && i.consume_key(Modifiers::NONE, Key::Escape),
                delete: altering && i.consume_key(Modifiers::ALT, Key::D),
            });
            self.act(asked, worker);
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        let (new, open, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::C),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if new {
            self.open(ui.ctx(), None);
        } else if open && let Some(class) = self.classes().get(self.selected).cloned() {
            self.open(ui.ctx(), Some(class));
        }
        if down {
            let last = self.classes().len().saturating_sub(1);
            self.selected = self.selected.saturating_add(1).min(last);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        let mut new = false;
        page_head_with(
            ui,
            &t("cost_class.title"),
            |ui| {
                let tk = tokens(ui);
                ui.set_max_width((ui.available_width() - 200.0).max(160.0));
                ui.add(
                    egui::Label::new(para_text(&t("cost_class.sub"), TEXT_BODY, tk.text_2)).wrap(),
                );
            },
            |ui| {
                let text = t("cost_class.new");
                new = button(ui, &text, Some("Alt+C"), ButtonKind::Secondary).clicked();
            },
        );
        if new {
            self.open(ui.ctx(), None);
        }
        if let Some(text) = &self.note {
            note(ui, NoteKind::Ok, text);
            ui.add_space(12.0);
        }
        let mut clicked = None;
        let mut asked = Asked::default();
        let altering = self.opened.is_some();
        let (state, selected) = (&self.state, self.selected);
        let error = self.form_error.as_deref();
        let form = &mut self.form;
        split(
            ui,
            |ui| clicked = draw_classes(ui, state, selected),
            |ui| {
                card(ui, |ui| {
                    if let Some(form) = form.as_mut() {
                        asked = draw_form(ui, form, state, altering, error);
                        return;
                    }
                    title(ui, &t("cost_class.about.title"));
                    let text = para_text(&t("cost_class.about"), TEXT_BODY, tokens(ui).text_2);
                    ui.add(egui::Label::new(text).wrap());
                });
            },
        );
        if let Some(index) = clicked {
            self.selected = index;
        }
        self.act(asked, worker);
    }
}

/// Puts `new` in place of `opened` while the company still has it as the form opened it.
fn save(api: &mut Api, opened: Option<&CostClass>, new: Option<CostClass>) -> Result<(), String> {
    let still = |api: &Api| {
        let classes = api.cost_classes()?;
        Ok(opened.is_none_or(|o| classes.contains(o)))
    };
    save_opened(api, "cost_class.title", &true, still, |api| {
        let old = opened.map(|c| c.name.as_str());
        Ok(match (new, old) {
            (Some(class), old) => refusal(api.set_cost_class(old, class)),
            (None, Some(old)) => refusal(api.remove_cost_class(old)),
            (None, None) => Ok(()),
        })
    })?
}

fn read_all(api: &mut Api) -> Result<Read, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let centres = books.masters.cost_centres.values().map(|c| {
        let mut option = PickOption::new(c.id, &c.name);
        let category = books.masters.cost_categories.get(&c.category);
        option.quiet = category.map_or_else(String::new, |g| g.name.clone());
        option
    });
    Ok(Read {
        centres: centres.collect(),
        classes: api.cost_classes().map_err(|e| e.to_string())?,
    })
}

/// "Finance 50%, Marketing 50%".
fn parts_text(class: &CostClass) -> String {
    let parts = class.parts.iter();
    let parts: Vec<String> = parts
        .map(|p| format!("{} {}%", p.name, p.percent.normalize()))
        .collect();
    parts.join(", ")
}

/// The list, or the note in its place. Returns the row clicked, when one was.
fn draw_classes(ui: &mut Ui, state: &ClassesState, selected: usize) -> Option<usize> {
    let read = match state {
        ClassesState::Loading => {
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("cost_class.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        ClassesState::Failed(why) => {
            note(ui, NoteKind::Bad, &tf("cost_class.failed", &[("why", why)]));
            return None;
        }
        ClassesState::Ready(read) => read,
    };
    if read.classes.is_empty() {
        note(ui, NoteKind::Info, &t("cost_class.empty"));
        return None;
    }
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [t("cost_class.name"), t("cost_class.centres")];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = read.classes.iter();
        let cells = cells
            .map(|c| {
                vec![
                    mock_table::text_owned(c.name.clone()),
                    mock_table::text_owned(parts_text(c)),
                ]
            })
            .collect();
        let (_, lines) = mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, class)) in lines.iter().zip(&read.classes).enumerate() {
            let id = ui.make_persistent_id(("cost-class-row", at));
            let response = ui.interact(*line, id, egui::Sense::click());
            let name = a11y::join(&[class.name.as_str(), &parts_text(class)]);
            a11y::name(ui, &response, egui::Role::Row, &name);
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

/// The form its fields are walked under ([`crate::ui::form`]).
fn form_id() -> Id {
    Id::unique("cost-class-form")
}

fn label(ui: &mut Ui, text: &str) {
    let ink = tokens(ui).text_2;
    ui.label(RichText::new(text).size(TEXT_META).color(ink));
}

fn line(ui: &mut Ui, name: &str, text: &mut String, width: f32) {
    let edit = form::line(text).desired_width(width);
    let response = a11y::text_edit(ui, name, edit);
    form::register(ui.ctx(), form_id(), response.id, Stop::Line);
}

fn draw_form(
    ui: &mut Ui,
    f: &mut ClassForm,
    state: &ClassesState,
    altering: bool,
    error: Option<&str>,
) -> Asked {
    title(
        ui,
        &t(if altering {
            "cost_class.alter"
        } else {
            "cost_class.new"
        }),
    );
    let ClassesState::Ready(read) = state else {
        return Asked::default();
    };
    label(ui, &t("cost_class.name"));
    let width = ui.available_width();
    line(ui, &t("cost_class.name"), &mut f.name, width);
    ui.add_space(10.0);
    // A blank line always waits for the next centre.
    if f.parts
        .last()
        .is_none_or(|p| p.centre.is_some() || !p.percent.trim().is_empty())
    {
        f.parts.push(PartForm::default());
    }
    label(ui, &t("cost_class.centres"));
    for (at, part) in f.parts.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let id = Id::unique(("cost-class-centre", at));
            let name = t("cost_class.centre");
            pick::pick(
                ui,
                form_id(),
                id,
                &name,
                (width - 100.0).max(120.0),
                &mut part.centre,
                &read.centres,
                &t("cost_class.pick"),
            );
            line(ui, &t("cost_class.percent"), &mut part.percent, 70.0);
            ui.label("%");
        });
        ui.add_space(4.0);
    }
    label(ui, &t("cost_class.hint"));
    ui.add_space(10.0);
    if let Some(error) = error {
        note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let mut asked = Asked::default();
    ui.horizontal(|ui| {
        let mut one = |key: &str, cap, kind| button(ui, &t(key), Some(cap), kind).clicked();
        asked.save = one("currencies.btn.save", "Ctrl+A", ButtonKind::Primary);
        asked.close = one("currencies.btn.close", "Esc", ButtonKind::Secondary);
        if altering {
            asked.delete = one("currencies.btn.delete", "Alt+D", ButtonKind::Secondary);
        }
    });
    asked
}

impl Screen for CostClassesScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("cost_class.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("cost_class.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        t(match (&self.form, &self.opened) {
            (Some(_), Some(_)) => "cost_class.alter",
            (Some(_), None) => "cost_class.new",
            (None, _) => "cost_class.title",
        })
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.form.is_none() {
            return vec![
                KeyHint::new("J / K", t("currencies.kb.move")),
                KeyHint::new("Enter", t("cost_class.alter")),
                KeyHint::new("Alt+C", t("cost_class.new")),
            ];
        }
        let mut keys = vec![
            KeyHint::new("Ctrl+A", t("currencies.kb.save")),
            KeyHint::new("Tab", t("currencies.kb.next")),
        ];
        if self.opened.is_some() {
            keys.push(KeyHint::new("Alt+D", t("currencies.btn.delete")));
        }
        keys.push(KeyHint::new("Esc", t("currencies.kb.close")));
        keys
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.classes().get(self.selected).map(|c| c.name.clone())
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let worker = ctx.api.as_ref();
        if let Some(w) = worker {
            self.tick(w);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.handle_keys(ui, worker);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.draw(ui, worker));
        ScreenAction::Stay
    }
}
