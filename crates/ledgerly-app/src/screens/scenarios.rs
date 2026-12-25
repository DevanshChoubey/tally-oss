//! The Scenarios screen (round s111): the company's scenarios, each a name and the voucher types
//! whose provisional vouchers a statement takes beside the actual ones.
//!
//! <https://help.tallysolutions.com/scenarios/>, read 2026-12-25: "Enter a scenario Name"; "Ensure
//! Include actuals is set to Yes"; "Select the voucher types to Include"; "You can alter the
//! Scenarios whenever your business requirements change, and delete them when they are no longer
//! needed". Its Exclude list takes out types chosen under Include, so one list of ticks says both.
//! The words, the layout and the keys are ours.
//!
//! Alt+C opens the form for a new scenario and Enter the form of the one on the cursor; Ctrl+A
//! saves, Alt+D removes. T, B and P open the Trial Balance, the Balance Sheet and the Profit and
//! Loss under the scenario on the cursor. Every change is an audited setting change
//! ([`ledgerly_api::Api::add_scenario`]); the list is read again after it.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Api, ReportKind, ScenarioMaster};
use ledgerly_core::{Outcome, VoucherTypeId};
use ledgerly_model::Books;

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::home::draw::split;
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

/// The list's columns: Scenario, Voucher types.
const COLUMNS: [Width; 2] = [Width::Fixed(200.0), Width::Rest];

/// The open form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScenarioForm {
    /// The scenario as it was when the form opened; `None` for a new one.
    opened: Option<ScenarioMaster>,
    /// The name typed.
    pub name: String,
    /// The voucher types ticked.
    pub types: Vec<VoucherTypeId>,
}

/// What can be done with the scenario on the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    TrialBalance,
    BalanceSheet,
    ProfitAndLoss,
    Alter,
    Remove,
}

/// What a change brought back.
#[derive(Debug)]
enum Changed {
    Saved(String, Result<(), String>),
    Removed(String, Result<(), String>),
}

/// The Scenarios screen.
#[derive(Debug, Default)]
pub struct ScenariosScreen {
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    /// The scenarios, once read.
    list: Option<Vec<ScenarioMaster>>,
    failed: Option<String>,
    load: Latest<Result<Vec<ScenarioMaster>, String>>,
    started: bool,
    selected: usize,
    form: Option<ScenarioForm>,
    focus_name: bool,
    form_error: Option<String>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
}

fn refusal(answer: Result<Outcome<()>, String>) -> Result<(), String> {
    match answer? {
        Outcome::Value(()) => Ok(()),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// The company's scenario of `shown`'s name as the books hold it now.
fn held(
    api: &Api,
    shown: &ScenarioMaster,
) -> Result<Option<ScenarioMaster>, ledgerly_api::ApiError> {
    let all = api.scenarios()?;
    Ok(all.into_iter().find(|s| s.name == shown.name))
}

impl ScenariosScreen {
    /// The screen, before it has read the scenarios.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The scenarios, when they were read.
    #[must_use]
    pub fn scenarios(&self) -> &[ScenarioMaster] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut ScenarioForm> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// Whether the scenarios are being read or changed.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.list.is_none() && self.failed.is_none()
            || self.load.is_pending()
            || self.job.is_pending()
    }

    fn tick(&mut self, worker: &ApiWorker) {
        let read = |api: &mut Api| api.scenarios().map_err(|e| e.to_string());
        if !self.started || (self.load.is_stale() && !self.job.is_pending()) {
            self.started = true;
            self.load.start(worker, read);
        }
        match self.load.poll() {
            Some(Done::Ready(Ok(all))) => {
                self.selected = self.selected.min(all.len().saturating_sub(1));
                self.list = Some(all);
                self.failed = None;
            }
            Some(Done::Ready(Err(why))) => self.failed = Some(why),
            Some(Done::Lost) => self.failed = Some(t("budgets.worker_stopped")),
            None => {}
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.load.start(worker, read);
        }
    }

    fn finish(&mut self, done: Done<Changed>) {
        match done {
            Done::Lost => self.note = Some((NoteKind::Bad, t("budgets.worker_stopped"))),
            Done::Ready(Changed::Saved(name, Ok(()))) => {
                self.form = None;
                self.note = Some((NoteKind::Ok, tf("s111.scenarios.saved", &[("name", &name)])));
            }
            Done::Ready(Changed::Saved(_, Err(why))) => {
                self.form_error = Some(tf("budgets.not_saved", &[("why", &why)]));
            }
            Done::Ready(Changed::Removed(name, Ok(()))) => {
                let text = tf("s111.scenarios.removed", &[("name", &name)]);
                self.note = Some((NoteKind::Ok, text));
            }
            Done::Ready(Changed::Removed(_, Err(why))) => {
                let text = tf("budgets.not_removed", &[("why", &why)]);
                self.note = Some((NoteKind::Bad, text));
            }
        }
    }

    fn open(&mut self, shown: Option<ScenarioMaster>) {
        self.form = Some(match shown {
            Some(shown) => ScenarioForm {
                name: shown.name.clone(),
                types: shown.types.clone(),
                opened: Some(shown),
            },
            None => ScenarioForm::default(),
        });
        self.form_error = None;
        self.note = None;
        self.focus_name = true;
    }

    fn save(&mut self, worker: &ApiWorker) {
        let Some(form) = self.form.clone() else {
            return;
        };
        if self.job.is_pending() {
            return;
        }
        self.form_error = None;
        self.job.start(worker, move |api: &mut Api| {
            let name = form.name.trim().to_owned();
            let result = match &form.opened {
                None => api
                    .add_scenario(&name, &form.types)
                    .map_err(|e| e.to_string()),
                Some(old) => save_opened(
                    api,
                    "s111.scenarios.title",
                    &Some(old.clone()),
                    |api| held(api, old),
                    |api| api.alter_scenario(&old.name, &name, &form.types),
                ),
            };
            Changed::Saved(name, refusal(result))
        });
    }

    fn remove(&mut self, worker: &ApiWorker) {
        let Some(shown) = self.scenarios().get(self.selected).cloned() else {
            return;
        };
        self.job.start(worker, move |api: &mut Api| {
            let result = save_opened(
                api,
                "s111.scenarios.title",
                &Some(shown.clone()),
                |api| held(api, &shown),
                |api| api.remove_scenario(&shown.name),
            );
            Changed::Removed(shown.name.clone(), refusal(result))
        });
    }

    /// The report of `kind` under the scenario on the cursor.
    fn report(&self, books: Option<&Books>, kind: ReportKind) -> Option<Box<dyn Screen>> {
        let scenario = self.scenarios().get(self.selected)?.scenario();
        let mut params = crate::shell::navigate::default_params(kind, books?).ok()?;
        params.scenario = scenario;
        let source = crate::screens::report_view::ReportSource::worker(params);
        crate::screens::report_view::ReportViewScreen::worker(source)
            .map(|s| Box::new(s) as Box<dyn Screen>)
    }

    /// Reads this frame's keys; returns the report asked for.
    fn read_keys(&mut self, ui: &Ui, worker: Option<&ApiWorker>) -> Option<ReportKind> {
        self.typed.guard(ui, self.form.is_some());
        let key = |modifiers, key| ui.ctx().input_mut(|i| i.consume_key(modifiers, key));
        if self.form.is_some() {
            if key(Modifiers::NONE, Key::Escape) {
                self.form = None;
            } else if key(Modifiers::COMMAND, Key::A)
                && let Some(worker) = worker
            {
                self.save(worker);
            }
            return None;
        }
        if key(Modifiers::ALT, Key::C) {
            self.open(None);
            return None;
        }
        if key(Modifiers::ALT, Key::D) {
            if let Some(worker) = worker {
                self.remove(worker);
            }
            return None;
        }
        let last = self.scenarios().len().saturating_sub(1);
        if key(Modifiers::NONE, Key::ArrowDown) | key(Modifiers::NONE, Key::J) {
            self.selected = self.selected.saturating_add(1).min(last);
        }
        if key(Modifiers::NONE, Key::ArrowUp) | key(Modifiers::NONE, Key::K) {
            self.selected = self.selected.saturating_sub(1);
        }
        if key(Modifiers::NONE, Key::Enter)
            && let Some(shown) = self.scenarios().get(self.selected).cloned()
        {
            self.open(Some(shown));
            return None;
        }
        if key(Modifiers::NONE, Key::T) {
            Some(ReportKind::TrialBalance)
        } else if key(Modifiers::NONE, Key::B) {
            Some(ReportKind::BalanceSheet)
        } else if key(Modifiers::NONE, Key::P) {
            Some(ReportKind::ProfitAndLoss)
        } else {
            None
        }
    }

    /// The scenarios, or why there are none to show. Returns the row clicked.
    fn draw_list(&self, ui: &mut Ui, books: Option<&Books>) -> Option<usize> {
        if let Some(why) = &self.failed {
            let text = tf("s111.scenarios.failed", &[("why", why)]);
            note(ui, NoteKind::Bad, &text);
            return None;
        }
        let Some(all) = &self.list else {
            let title = crate::ui::skeleton::loading(&t("s111.scenarios.title"));
            crate::ui::skeleton::lines(ui, &title, &[0.8, 0.62, 0.72]);
            return None;
        };
        if all.is_empty() {
            note(ui, NoteKind::Info, &t("s111.scenarios.empty"));
            return None;
        }
        let mut clicked = None;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let head = [t("s111.scenario.name"), t("s111.scenarios.types")];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let cells = all.iter().map(|s| {
                vec![
                    mock_table::text_owned(s.name.clone()),
                    mock_table::muted_owned(type_names(books, &s.types)),
                ]
            });
            let cells = cells.collect();
            let (_, lines) =
                mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(self.selected));
            for (at, (line, s)) in lines.iter().zip(all).enumerate() {
                let id = ui.make_persistent_id(("scenario-row", at));
                let response = ui.interact(*line, id, egui::Sense::click());
                a11y::name(ui, &response, egui::Role::Row, &s.name);
                if response.clicked() {
                    clicked = Some(at);
                }
            }
        });
        clicked
    }

    /// The open form. Returns whether Save and Close were clicked.
    fn draw_form(&mut self, ui: &mut Ui, books: Option<&Books>) -> (bool, bool) {
        let focus = std::mem::take(&mut self.focus_name);
        let Some(form) = self.form.as_mut() else {
            return (false, false);
        };
        let ink = tokens(ui).text_2;
        ui.label(para_text(
            &t("s111.scenarios.lead"),
            crate::theme::TEXT_BODY,
            ink,
        ));
        ui.add_space(8.0);
        let label = t("budgets.form.name");
        ui.label(&label);
        let edit = egui::TextEdit::singleline(&mut form.name).desired_width(ui.available_width());
        let response = a11y::text_edit(ui, &label, edit);
        if focus {
            response.request_focus();
        }
        ui.add_space(8.0);
        ui.label(t("s111.scenarios.types"));
        for (id, name) in types_by_name(books) {
            let mut on = form.types.contains(&id);
            if ui.checkbox(&mut on, name).changed() {
                form.types.retain(|t| *t != id);
                if on {
                    form.types.push(id);
                }
            }
        }
        ui.add_space(8.0);
        if let Some(error) = &self.form_error {
            note(ui, NoteKind::Bad, error);
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            let save = t("budgets.btn.save");
            let save = button(ui, &save, Some("Ctrl+A"), ButtonKind::Primary).clicked();
            let close = t("budgets.btn.close");
            let close = button(ui, &close, Some("Esc"), ButtonKind::Secondary).clicked();
            (save, close)
        })
        .inner
    }

    /// The buttons of what can be done with the scenario on the cursor. Returns the one clicked.
    fn draw_actions(&self, ui: &mut Ui) -> Option<Act> {
        let actions = [
            ("s111.scenarios.trial", "T", Act::TrialBalance),
            ("s111.scenarios.sheet", "B", Act::BalanceSheet),
            ("s111.scenarios.profit", "P", Act::ProfitAndLoss),
            ("s111.scenarios.alter", "Enter", Act::Alter),
            ("s111.scenarios.remove", "Alt+D", Act::Remove),
        ];
        let shown = self.scenarios().get(self.selected)?;
        ui.label(tf("s111.scenarios.under", &[("name", &shown.name)]));
        ui.add_space(8.0);
        let mut clicked = None;
        for (words, cap, act) in actions {
            if button(ui, &t(words), Some(cap), ButtonKind::Secondary).clicked() {
                clicked = Some(act);
            }
            ui.add_space(6.0);
        }
        clicked
    }

    fn draw(&mut self, ui: &mut Ui, ctx: &AppCtx) -> Option<ReportKind> {
        let books = ctx.books.as_ref();
        let mut new = false;
        let sub = t("s111.scenarios.sub");
        page_head(ui, &t("s111.scenarios.title"), Some(&sub), |ui| {
            let words = t("s111.scenarios.new");
            new = button(ui, &words, Some("Alt+C"), ButtonKind::Secondary).clicked();
        });
        if new {
            self.open(None);
        }
        if let Some((kind, text)) = &self.note {
            note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let (mut row, mut action, mut done) = (None, None, (false, false));
        let screen = std::cell::RefCell::new(&mut *self);
        split(
            ui,
            |ui| row = screen.borrow().draw_list(ui, books),
            |ui| {
                card(ui, |ui| {
                    let mut screen = screen.borrow_mut();
                    if screen.form.is_some() {
                        done = screen.draw_form(ui, books);
                    } else {
                        action = screen.draw_actions(ui);
                    }
                });
            },
        );
        if let Some(row) = row {
            self.selected = row;
        }
        let worker = ctx.api.as_ref();
        match done {
            (true, _) => {
                if let Some(worker) = worker {
                    self.save(worker);
                }
            }
            (false, true) => self.form = None,
            (false, false) => {}
        }
        match action? {
            Act::TrialBalance => Some(ReportKind::TrialBalance),
            Act::BalanceSheet => Some(ReportKind::BalanceSheet),
            Act::ProfitAndLoss => Some(ReportKind::ProfitAndLoss),
            Act::Remove => {
                if let Some(worker) = worker {
                    self.remove(worker);
                }
                None
            }
            Act::Alter => {
                let shown = self.scenarios().get(self.selected).cloned();
                self.open(shown);
                None
            }
        }
    }
}

/// The company's voucher types, by name.
fn types_by_name(books: Option<&Books>) -> Vec<(VoucherTypeId, String)> {
    let types = books
        .into_iter()
        .flat_map(|b| b.masters.voucher_types.values());
    let mut types: Vec<_> = types.map(|t| (t.id, t.name.clone())).collect();
    types.sort_by(|a, b| a.1.cmp(&b.1));
    types
}

/// The names of `types`, in order; one no longer in the books is called so.
fn type_names(books: Option<&Books>, types: &[VoucherTypeId]) -> String {
    let name = |id: &VoucherTypeId| {
        let held = books.and_then(|b| b.masters.voucher_types.get(id));
        held.map_or_else(|| t("s111.scenarios.gone"), |held| held.name.clone())
    };
    types.iter().map(name).collect::<Vec<_>>().join(", ")
}

impl Screen for ScenariosScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("s111.scenarios.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("s111.scenarios.sub"))
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.form.is_some() {
            return vec![
                KeyHint::new("Ctrl+A", t("budgets.kb.save")),
                KeyHint::new("Tab", t("budgets.kb.next")),
                KeyHint::new("Esc", t("budgets.kb.close")),
            ];
        }
        vec![
            KeyHint::new("J / K", t("budgets.kb.move")),
            KeyHint::new("Enter", t("s111.scenarios.alter")),
            KeyHint::new("Alt+C", t("s111.scenarios.new")),
            KeyHint::new("Alt+D", t("s111.scenarios.remove")),
            KeyHint::new("T", t("s111.scenarios.trial")),
            KeyHint::new("B", t("s111.scenarios.sheet")),
            KeyHint::new("P", t("s111.scenarios.profit")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.scenarios().get(self.selected).map(|s| s.name.clone())
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if let Some(worker) = ctx.api.as_ref() {
            self.tick(worker);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let mut wanted = self.read_keys(ui, ctx.api.as_ref());
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(kind) = self.draw(ui, ctx) {
                    wanted = Some(kind);
                }
            });
        wanted
            .and_then(|kind| self.report(ctx.books.as_ref(), kind))
            .map_or(ScreenAction::Stay, ScreenAction::Push)
    }
}
