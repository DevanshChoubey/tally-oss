//! The budgets screen (S26): the company's budgets and their lines, and the Budget Variance a
//! budget opens.
//!
//! # What it shows
//!
//! Each budget ([`ledgerly_api::Api::budgets`]): its Name, the budget it is Under and its Period
//! of Budget, with the count of its lines. Beside them, the lines of the budget on the cursor: the
//! group, ledger or cost centre, its Type of Budget (or a cost centre's figure) and the amount. A
//! budget is a Name, Under and a Period of Budget with budgets for groups, ledgers and cost
//! centres, a group or ledger On Nett Transactions or On Closing Balance
//! (`help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`, read 2026-11-30);
//! a cost centre's budget is Expenses, Income or Closing Balance
//! (`help.tallysolutions.com/article/te9rel61/Advanced_Features/Advanced_Accounting_Features/Creating_Budgets_for_Cost_Centres.htm`).
//! The words, the layout and the keys are ours. The mock states are `budgets.default`, `.empty`,
//! `.budget-form`, `.line-form` and `.removed` (design/mock-v2/index.html, `SCREENS['budgets']`).
//!
//! # What it does
//!
//! Alt+C opens the form for a new budget and Alt+L the form for a line of the budget on the
//! cursor; Ctrl+A saves either through [`ledgerly_api::Api::add_budget`] or
//! [`ledgerly_api::Api::set_budget_line`], which refuse a name already taken and a master that does
//! not exist. A line names its group, ledger or cost centre by name; a name that is more than one
//! of them is refused, never guessed. Alt+D removes the budget on the cursor. Enter opens the
//! budget's Budget Variance for its Period of Budget. Every change is an audited setting change;
//! Esc closes a form. The screen is read again after each change.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{AnalysisKind, Api, Budget, ReportKind};
use ledgerly_core::{Period, SignedAmount};

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::home::draw::split;
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::mock_table::Width;
use crate::ui::note::NoteKind;
use crate::ui::page_head::page_head;
use crate::worker::ApiWorker;

mod draw;
mod parse;
mod pick;

use draw::{draw_form, draw_left, draw_lines, icon_note};
pub use parse::{line_of, parse_period, parse_rupees};
use parse::{read_all, refusal, set_line};
pub use pick::BudgetPickScreen;

/// The budgets table's columns: Budget, Under, From, To, Lines.
const BUDGET_COLUMNS: [Width; 5] = [
    Width::Rest,
    Width::Fixed(90.0),
    Width::Fixed(100.0),
    Width::Fixed(100.0),
    Width::Fixed(52.0),
];

/// One line of a budget, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRow {
    /// The group, ledger or cost centre's name.
    pub master: String,
    /// The Type of Budget, or the cost centre's figure.
    pub how: String,
    /// The amount with its side.
    pub amount: SignedAmount,
}

/// One budget, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetRow {
    /// The name.
    pub name: String,
    /// The budget it is under; `None` for Primary.
    pub under: Option<String>,
    /// The Period of Budget.
    pub period: Period,
    /// Its lines, in the order they were set.
    pub lines: Vec<LineRow>,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetsState {
    /// The budgets are being read.
    Loading,
    /// The budgets were read.
    Ready(Vec<BudgetRow>),
    /// They could not be read.
    Failed(String),
}

/// The new budget form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BudgetForm {
    /// The name.
    pub name: String,
    /// The budget it is under, by name; empty for Primary.
    pub under: String,
    /// The first day, DD-MM-YYYY.
    pub from: String,
    /// The last day, DD-MM-YYYY.
    pub to: String,
}

/// The budget line form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineForm {
    /// The budget, by name.
    pub budget: String,
    /// The group, ledger or cost centre, by name.
    pub master: String,
    /// "Closing balance" or "Nett transactions"; for a cost centre "Expenses", "Income" or
    /// "Closing balance".
    pub how: String,
    /// The amount in rupees.
    pub amount: String,
    /// "Dr" or "Cr".
    pub side: String,
}

/// The form that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A new budget.
    Budget(BudgetForm),
    /// A line of a budget.
    Line(LineForm),
}

/// What a change brought back: `Err` holds the reason it was refused.
/// The report a key on the list opens for the budget on the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    /// Enter: the Budget Variance.
    Variance,
    /// T: the Trial Balance with the budget's columns.
    TrialBalance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Changed {
    /// A budget was created.
    Budget {
        name: String,
        result: Result<(), String>,
    },
    /// A line was set.
    Line {
        budget: String,
        master: String,
        result: Result<(), String>,
    },
    /// A budget was removed.
    Removed {
        name: String,
        result: Result<(), String>,
    },
}

/// The budgets screen.
#[derive(Debug)]
pub struct BudgetsScreen {
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    state: BudgetsState,
    load: Latest<Result<Vec<(BudgetRow, Budget)>, String>>,
    /// The budgets as they are listed.
    read: Vec<Budget>,
    /// The budgets as they were listed when the form opened.
    opened: Vec<Budget>,
    started: bool,
    selected: usize,
    form: Option<Form>,
    focus_first: bool,
    form_error: Option<String>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
}

impl Default for BudgetsScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl BudgetsScreen {
    /// The screen, before it has read the budgets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            typed: crate::ui::leave::Typed::default(),
            state: BudgetsState::Loading,
            load: Latest::default(),
            read: Vec::new(),
            opened: Vec::new(),
            started: false,
            selected: 0,
            form: None,
            focus_first: false,
            form_error: None,
            job: Latest::default(),
            note: None,
        }
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &BudgetsState {
        &self.state
    }

    /// The budgets, when they were read.
    #[must_use]
    pub fn budgets(&self) -> &[BudgetRow] {
        match &self.state {
            BudgetsState::Ready(rows) => rows,
            BudgetsState::Loading | BudgetsState::Failed(_) => &[],
        }
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut Form> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// The note the screen shows, when there is one.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(_, text)| text.as_str())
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
                Done::Ready(Ok(read)) => {
                    let (rows, budgets) = read.into_iter().unzip();
                    self.read = budgets;
                    BudgetsState::Ready(rows)
                }
                Done::Ready(Err(why)) => BudgetsState::Failed(why),
                Done::Lost => BudgetsState::Failed(t("budgets.worker_stopped")),
            };
            let count = self.budgets().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.load.start(worker, read_all);
        }
    }

    fn cursor_name(&self) -> String {
        self.budgets()
            .get(self.selected)
            .map_or_else(String::new, |b| b.name.clone())
    }

    fn open(&mut self, form: Form) {
        self.form = Some(form);
        self.opened.clone_from(&self.read);
        self.form_error = None;
        self.focus_first = true;
    }

    fn open_budget(&mut self) {
        self.open(Form::Budget(BudgetForm::default()));
    }

    fn open_line(&mut self) {
        let budget = self.cursor_name();
        self.open(Form::Line(LineForm {
            budget,
            ..LineForm::default()
        }));
    }

    fn save(&mut self, worker: &ApiWorker) {
        let Some(form) = self.form.clone() else {
            return;
        };
        match form {
            Form::Budget(f) => {
                let period = match parse_period(&f.from, &f.to) {
                    Ok(p) => p,
                    Err(why) => {
                        self.form_error = Some(tf("budgets.not_saved", &[("why", &why)]));
                        return;
                    }
                };
                self.form_error = None;
                let name = f.name.trim().to_owned();
                let under = f.under.trim().to_owned();
                self.job.start(worker, move |api: &mut Api| {
                    let under = (!under.is_empty()).then_some(under.as_str());
                    let result = refusal(
                        api.add_budget(&name, under, period)
                            .map_err(|e| e.to_string()),
                    );
                    Changed::Budget { name, result }
                });
            }
            Form::Line(f) => {
                self.form_error = None;
                let opened = self.opened.clone();
                self.job.start(worker, move |api: &mut Api| {
                    let result = set_line(api, &opened, &f);
                    Changed::Line {
                        budget: f.budget.trim().to_owned(),
                        master: f.master.trim().to_owned(),
                        result,
                    }
                });
            }
        }
    }

    fn remove(&mut self, worker: &ApiWorker) {
        let Some(shown) = self.read.get(self.selected).cloned() else {
            return;
        };
        self.job.start(worker, move |api: &mut Api| {
            let name = shown.name.clone();
            let now = |api: &Api| {
                let budgets = api.budgets()?;
                Ok(budgets.into_iter().find(|b| b.name == shown.name))
            };
            let result = refusal(save_opened(
                api,
                "budgets.title",
                &Some(shown.clone()),
                now,
                |api| api.remove_budget(&shown.name),
            ));
            Changed::Removed { name, result }
        });
    }

    fn finish(&mut self, done: Done<Changed>) {
        let changed = match done {
            Done::Ready(changed) => changed,
            Done::Lost => {
                self.note = Some((NoteKind::Bad, t("budgets.worker_stopped")));
                return;
            }
        };
        match changed {
            Changed::Budget { name, result } => {
                self.finish_form(result, || tf("budgets.saved_budget", &[("name", &name)]));
            }
            Changed::Line {
                budget,
                master,
                result,
            } => self.finish_form(result, || {
                tf(
                    "budgets.saved_line",
                    &[("master", &master), ("budget", &budget)],
                )
            }),
            Changed::Removed { name, result } => {
                self.note = Some(match result {
                    Ok(()) => (NoteKind::Ok, tf("budgets.removed", &[("name", &name)])),
                    Err(why) => (NoteKind::Bad, tf("budgets.not_removed", &[("why", &why)])),
                });
            }
        }
    }

    /// Closes the form with `saved`'s note, or keeps it open with the refusal.
    fn finish_form(&mut self, result: Result<(), String>, saved: impl FnOnce() -> String) {
        match result {
            Ok(()) => {
                self.form = None;
                self.note = Some((NoteKind::Ok, saved()));
            }
            Err(why) => self.form_error = Some(tf("budgets.not_saved", &[("why", &why)])),
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.form_error = None;
    }

    /// The Budget Variance (`open` [`Open::Variance`]) or the Trial Balance with the budget's
    /// columns ([`Open::TrialBalance`]) of the budget on the cursor, for its Period of Budget.
    fn report(&self, ctx: &AppCtx, open: Open) -> Option<Box<dyn Screen>> {
        let budget = self.budgets().get(self.selected)?;
        let books = ctx.books.as_ref()?;
        let kind = match open {
            Open::Variance => AnalysisKind::BudgetVariance(budget.name.clone()),
            Open::TrialBalance => AnalysisKind::TrialBalanceBudget(budget.name.clone()),
        };
        let kind = ReportKind::Analysis(kind);
        let mut params = ledgerly_api::default_report_params(kind, books).ok()?;
        params.period = budget.period;
        params.as_of = budget.period.to();
        let source = crate::screens::report_view::ReportSource::worker(params);
        crate::screens::report_view::ReportViewScreen::worker(source)
            .map(|s| Box::new(s) as Box<dyn Screen>)
    }

    /// Reads this frame's keys; returns the report Enter or T asked for.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) -> Option<Open> {
        self.typed.guard(ui, self.form.is_some());
        if self.form.is_some() {
            let (save, close) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::A),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if close {
                self.close_form();
            } else if save && let Some(w) = worker {
                self.save(w);
            }
            return None;
        }
        if ui.ctx().text_edit_focused() {
            return None;
        }
        let (trial, (new, line, remove, open, down, up)) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::T),
                (
                    i.consume_key(Modifiers::ALT, Key::C),
                    i.consume_key(Modifiers::ALT, Key::L),
                    i.consume_key(Modifiers::ALT, Key::D),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::J)
                        || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::K)
                        || i.consume_key(Modifiers::NONE, Key::ArrowUp),
                ),
            )
        });
        if new {
            self.open_budget();
        } else if line {
            self.open_line();
        } else if remove && let Some(w) = worker {
            self.remove(w);
        }
        let count = self.budgets().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if open {
            Some(Open::Variance)
        } else if trial {
            Some(Open::TrialBalance)
        } else {
            None
        }
    }

    fn draw_head(&mut self, ui: &mut Ui) {
        let (mut new, mut line) = (false, false);
        page_head(ui, &t("budgets.title"), Some(&t("budgets.sub")), |ui| {
            line = button(
                ui,
                &t("budgets.btn.line"),
                Some("Alt+L"),
                ButtonKind::Secondary,
            )
            .clicked();
            new = button(
                ui,
                &t("budgets.btn.new"),
                Some("Alt+C"),
                ButtonKind::Secondary,
            )
            .clicked();
        });
        if new {
            self.open_budget();
        } else if line {
            self.open_line();
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        self.draw_head(ui);
        if let Some((kind, text)) = &self.note {
            icon_note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let state = self.state.clone();
        let selected = self.selected;
        let mut clicked = None;
        let (mut save, mut close) = (false, false);
        split(
            ui,
            |ui| clicked = draw_left(ui, &state, selected),
            |ui| {
                card(ui, |ui| {
                    let focus = std::mem::take(&mut self.focus_first);
                    let error = self.form_error.clone();
                    match self.form.as_mut() {
                        Some(form) => (save, close) = draw_form(ui, form, error.as_deref(), focus),
                        None => draw_lines(ui, &state, selected),
                    }
                });
            },
        );
        if let Some(index) = clicked {
            self.selected = index;
        }
        if close {
            self.close_form();
        } else if save && let Some(w) = worker {
            self.save(w);
        }
    }
}

impl Screen for BudgetsScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("budgets.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("budgets.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        match &self.form {
            Some(Form::Budget(_)) => t("budgets.form.title"),
            Some(Form::Line(_)) => t("budgets.line.title"),
            None => t("budgets.title"),
        }
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        match &self.form {
            Some(_) => vec![
                KeyHint::new("Ctrl+A", t("budgets.kb.save")),
                KeyHint::new("Tab", t("budgets.kb.next")),
                KeyHint::new("Esc", t("budgets.kb.close")),
            ],
            None => vec![
                KeyHint::new("J / K", t("budgets.kb.move")),
                KeyHint::new("Enter", t("budgets.kb.open")),
                KeyHint::new("T", t("budgets.kb.trial")),
                KeyHint::new("Alt+C", t("budgets.kb.new")),
                KeyHint::new("Alt+L", t("budgets.kb.line")),
                KeyHint::new("Alt+D", t("budgets.kb.remove")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.budgets().get(self.selected).map(|b| b.name.clone())
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let worker = ctx.api.as_ref();
        if let Some(w) = worker {
            self.tick(w);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let open = self.handle_keys(ui, worker);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.draw(ui, worker);
            });
        if let Some(open) = open
            && let Some(screen) = self.report(ctx, open)
        {
            return ScreenAction::Push(screen);
        }
        ScreenAction::Stay
    }
}
