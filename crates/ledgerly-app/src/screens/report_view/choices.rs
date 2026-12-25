//! What the reader of a report can choose beside its period and columns (round s111): the ageing
//! method of the bills outstanding (F6), the columnar view (F8) and the extract (Alt+F8) of a
//! register's vouchers, and the scenario a statement is under (Alt+S).
//!
//! Sources, read 2026-12-25: "Press F6 (Ageing Method) to configure the report view as per ageing
//! by bill dates or by due dates"
//! (<https://help.tallysolutions.com/manage-receivables-outstanding-tally-2/>); "In the Voucher
//! Register screen, press F8 (Columnar)" and "press Alt+F8 (Extract)"
//! (<https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>). The product
//! picks a scenario for a new column of a report (Alt+C); here the whole report is under it, and
//! the key, Alt+S, is ours.
//!
//! Every choice is a parameter the engine is run again with; nothing is worked out here. The
//! choices show as a line of buttons under the page head. The scenario's button is there only in a
//! company that has scenarios, or on a report under one.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{
    AnalysisKind, ColumnSpec, Columnar, ColumnarDetail, ColumnarPick, ReportKind, ReportLayout,
    RestColumns, ScenarioMaster,
};
use ledgerly_core::{GroupId, LedgerId};
use ledgerly_model::{Books, Scenario};

use super::{Notice, ReportViewScreen, pending_report};
use crate::i18n::{lit, t, tf};
use crate::screen::{AppCtx, KeyHint};
use crate::screens::wire::{Done, Latest};
use crate::ui::button::{ButtonKind, button};
use crate::ui::pick::{PickOption, pick};

/// Width of a list's field.
const FIELD_WIDTH: f32 = 260.0;

/// The columnar view's form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnarForm {
    /// The group in a column of its own.
    pub group: Option<GroupId>,
    /// The ledger in a column of its own.
    pub ledger: Option<LedgerId>,
    /// How the ledgers not picked are shown.
    pub rest: RestColumns,
    /// The details shown.
    pub details: Vec<ColumnarDetail>,
}

impl ColumnarForm {
    fn of(shown: &ColumnSpec) -> Self {
        let mut form = ColumnarForm {
            group: None,
            ledger: None,
            rest: RestColumns::Each,
            details: Vec::new(),
        };
        if let ColumnSpec::Layout(ReportLayout::Columnar(spec)) = shown {
            form.rest = spec.rest;
            form.details.clone_from(&spec.details);
            for pick in &spec.picked {
                match pick {
                    ColumnarPick::Group(group) => form.group = Some(*group),
                    ColumnarPick::Ledger(ledger) => form.ledger = Some(*ledger),
                }
            }
        }
        form
    }

    /// The layout asked for.
    #[must_use]
    pub fn spec(&self) -> Columnar {
        let group = self.group.map(ColumnarPick::Group);
        let ledger = self.ledger.map(ColumnarPick::Ledger);
        let wanted = |d: &ColumnarDetail| self.details.contains(d);
        Columnar {
            picked: group.into_iter().chain(ledger).collect(),
            rest: self.rest,
            details: ColumnarDetail::ALL.into_iter().filter(wanted).collect(),
        }
    }
}

/// The lists a columnar form picks from.
#[derive(Debug)]
struct ColumnarLists {
    groups: Vec<PickOption<Option<GroupId>>>,
    ledgers: Vec<PickOption<Option<LedgerId>>>,
}

/// What is open.
#[derive(Debug, Default)]
enum Open {
    #[default]
    Nothing,
    /// The ageing methods: from the bill date or not.
    Ageing,
    /// The scenarios, by their place in the list; `None` is the actual books.
    Scenario(Vec<PickOption<Option<usize>>>),
    /// The columnar form.
    Columnar(ColumnarForm, ColumnarLists),
}

/// What a key or a button asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// The list of ageing methods.
    Ageing,
    /// The columnar form.
    Columnar,
    /// The extract, or the vouchers again.
    Extract,
    /// The other detail level of an extract.
    Detail,
    /// The list of scenarios.
    Scenario,
}

/// The choices of a report and what is open of them.
#[derive(Debug, Default)]
pub(super) struct Choices {
    open: Open,
    focus_pending: bool,
    /// What was asked for: it opens once what it lists is at hand.
    wanted: Option<Wanted>,
    /// The company's scenarios, read once for a report that can be under one.
    scenarios: Option<Vec<ScenarioMaster>>,
    load: Latest<Result<Vec<ScenarioMaster>, String>>,
    asked: bool,
}

impl Choices {
    /// Whether a list or the form is open, so the report's own keys wait.
    pub(super) fn is_open(&self) -> bool {
        !matches!(self.open, Open::Nothing)
    }

    /// Closes what is open and leaves the report as it was.
    pub(super) fn close(&mut self) {
        self.open = Open::Nothing;
        self.wanted = None;
    }
}

/// Whether the engine gives a report of `kind` under a scenario by voucher types.
fn takes_scenario(kind: &ReportKind) -> bool {
    match kind {
        ReportKind::TrialBalance
        | ReportKind::BalanceSheet
        | ReportKind::ProfitAndLoss
        | ReportKind::GroupSummary(_)
        | ReportKind::GroupLedgers(_)
        | ReportKind::LedgerVouchers(_)
        | ReportKind::Analysis(
            AnalysisKind::BudgetVariance(_)
            | AnalysisKind::TrialBalanceBudget(_)
            | AnalysisKind::GroupSummaryBudget(..)
            | AnalysisKind::CashBankBook,
        ) => true,
        ReportKind::DayBook
        | ReportKind::Register(_)
        | ReportKind::Outstanding { .. }
        | ReportKind::StockSummary
        | ReportKind::GodownSummary
        | ReportKind::BatchSummary
        | ReportKind::CostCategorySummary
        | ReportKind::CostCentreBreakup(_)
        | ReportKind::CostLedgerBreakup(_)
        | ReportKind::ChequeRegister
        | ReportKind::Analysis(
            AnalysisKind::RatioAnalysis
            | AnalysisKind::CashFlow
            | AnalysisKind::CashFlowSummary
            | AnalysisKind::FundsFlow
            | AnalysisKind::FundsFlowSummary
            | AnalysisKind::MsmeDues
            | AnalysisKind::MsmeYearEnd
            | AnalysisKind::MsmeInterest
            | AnalysisKind::MsmePaidLater
            | AnalysisKind::CashFlowProjection { .. }
            | AnalysisKind::Schedule3BalanceSheet
            | AnalysisKind::Schedule3ProfitAndLoss
            | AnalysisKind::Interest
            | AnalysisKind::LedgerInterest(_)
            | AnalysisKind::InCurrency(..)
            | AnalysisKind::CreditLimits,
        )
        | ReportKind::Forex(_)
        | ReportKind::Audit(_) => false,
    }
}

/// The words of a way to show the ledgers not picked.
fn rest_words(rest: RestColumns) -> String {
    t(match rest {
        RestColumns::Each => "s111.columnar.rest_each",
        RestColumns::One => "s111.columnar.rest_one",
        RestColumns::Hidden => "s111.columnar.rest_hidden",
    })
}

/// The words of an ageing method.
fn ageing_words(by_bill: bool) -> String {
    t(if by_bill {
        "s111.ageing.by_bill"
    } else {
        "s111.ageing.by_due"
    })
}

impl ReportViewScreen {
    fn columns_asked(&self) -> Option<&ColumnSpec> {
        self.worker.as_ref().map(|run| &run.engine.columns)
    }

    /// Whether the report lists the vouchers of a register, in one of its layouts: not its months.
    fn register_vouchers(&self) -> bool {
        self.worker.as_ref().is_some_and(|run| {
            matches!(run.engine.kind, ReportKind::Register(_))
                && run.engine.columns != ColumnSpec::Monthly
        })
    }

    fn bills(&self) -> bool {
        let kind = self.worker.as_ref().map(|run| &run.engine.kind);
        matches!(kind, Some(ReportKind::Outstanding { .. }))
    }

    /// Whether the report shows a register's extract.
    #[must_use]
    pub fn is_extract(&self) -> bool {
        self.columns_asked() == Some(&ColumnSpec::Layout(ReportLayout::Extract))
    }

    /// Whether the bills are aged from the bill date.
    #[must_use]
    pub fn aged_by_bill_date(&self) -> bool {
        self.columns_asked() == Some(&ColumnSpec::Layout(ReportLayout::AgeByBillDate))
    }

    /// The scenario the report is under, by its name in the company's list; `None` for the actual
    /// books. One no longer in the list is called by its kind.
    #[must_use]
    pub fn scenario_name(&self) -> Option<String> {
        let shown = &self.worker.as_ref()?.engine.scenario;
        if *shown == Scenario::Actual {
            return None;
        }
        let mut known = self.choices.scenarios.iter().flatten();
        let named = known.find(|s| s.scenario() == *shown);
        Some(named.map_or_else(|| t("s111.scenario.unnamed"), |s| s.name.clone()))
    }

    /// The open columnar form, for typing into it.
    pub fn columnar_form_mut(&mut self) -> Option<&mut ColumnarForm> {
        match &mut self.choices.open {
            Open::Columnar(form, _) => Some(form),
            Open::Nothing | Open::Ageing | Open::Scenario(_) => None,
        }
    }

    /// Whether the list of scenarios is open.
    #[must_use]
    pub fn scenario_list_open(&self) -> bool {
        matches!(self.choices.open, Open::Scenario(_))
    }

    /// Whether the list of ageing methods is open.
    #[must_use]
    pub fn ageing_list_open(&self) -> bool {
        matches!(self.choices.open, Open::Ageing)
    }

    /// The line under the title of a layout whose rows are not the report's usual ones.
    pub(super) fn layout_subtitle(&self) -> Option<String> {
        let run = self.worker.as_ref()?;
        self.is_extract().then(|| {
            tf(
                "s111.extract.sub",
                &[("period", &super::period_text(run.engine.period))],
            )
        })
    }

    /// Runs the report again after `change`; the old figures are not left on screen meanwhile.
    fn rerun(&mut self, change: impl FnOnce(&mut ledgerly_api::ReportParams)) {
        let Some(run) = self.worker.as_mut() else {
            return;
        };
        change(&mut run.engine);
        self.choices.close();
        let params = self.report.params;
        self.report = pending_report(params);
        self.lines = None;
        self.read.take();
        self.selected = 0;
        self.refresh(params);
    }

    /// Ages the bills outstanding from the bill date, or from the due date.
    pub fn set_ageing(&mut self, by_bill: bool) {
        if self.bills() {
            self.rerun(|engine| {
                engine.columns = if by_bill {
                    ColumnSpec::Layout(ReportLayout::AgeByBillDate)
                } else {
                    ColumnSpec::Single
                };
            });
        }
    }

    /// Shows a register's vouchers in the columnar view `spec`.
    pub fn set_columnar(&mut self, spec: Columnar) {
        if self.register_vouchers() {
            self.rerun(|engine| engine.columns = ColumnSpec::Layout(ReportLayout::Columnar(spec)));
        }
    }

    /// Shows a register's extract, or its vouchers again.
    pub fn set_extract(&mut self, extract: bool) {
        if self.register_vouchers() {
            self.rerun(|engine| {
                engine.columns = if extract {
                    ColumnSpec::Layout(ReportLayout::Extract)
                } else {
                    ColumnSpec::Single
                };
            });
        }
    }

    /// Puts the report under `scenario`.
    pub fn set_scenario(&mut self, scenario: Scenario) {
        if self.can_be_under_a_scenario() {
            self.rerun(|engine| engine.scenario = scenario);
        }
    }

    fn open_columnar(&mut self, books: Option<&Books>) {
        let (Some(columns), Some(books)) = (self.columns_asked(), books) else {
            return;
        };
        let form = ColumnarForm::of(columns);
        let masters = &books.masters;
        let mut groups: Vec<_> = masters
            .groups
            .values()
            .map(|g| PickOption::new(Some(g.id), g.name.clone()))
            .collect();
        groups.sort_by(|a, b| a.name.cmp(&b.name));
        groups.insert(0, PickOption::new(None, t("s111.columnar.no_pick")));
        let mut ledgers: Vec<_> = masters
            .ledgers
            .values()
            .map(|l| PickOption::new(Some(l.id), l.name.clone()))
            .collect();
        ledgers.sort_by(|a, b| a.name.cmp(&b.name));
        ledgers.insert(0, PickOption::new(None, t("s111.columnar.no_pick")));
        self.choices.open = Open::Columnar(form, ColumnarLists { groups, ledgers });
        self.choices.focus_pending = true;
    }

    /// Reads the keys of the choices and opens what they, or a button, asked for.
    pub(super) fn run_choices(&mut self, ui: &Ui, ctx: &AppCtx) {
        self.read_choice_keys(ui);
        self.load_scenarios(ctx);
        if self.choices.load.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        match self.choices.wanted {
            None => {}
            Some(Wanted::Ageing) => {
                self.choices.open = Open::Ageing;
                self.choices.focus_pending = true;
                self.choices.wanted = None;
            }
            Some(Wanted::Columnar) => {
                self.choices.wanted = None;
                self.open_columnar(ctx.books.as_ref());
            }
            Some(Wanted::Extract) => {
                self.choices.wanted = None;
                self.set_extract(!self.is_extract());
            }
            Some(Wanted::Detail) => {
                self.choices.wanted = None;
                self.toggle_detail();
            }
            Some(Wanted::Scenario) => self.open_scenarios(),
        }
    }

    /// Notes what was asked for. The scenarios are read again: one may have been made since.
    fn want(&mut self, wanted: Wanted) {
        self.choices.wanted = Some(wanted);
        if wanted == Wanted::Scenario {
            self.choices.asked = false;
        }
    }

    /// Reads the company's scenarios for a report that can be under one.
    fn load_scenarios(&mut self, ctx: &AppCtx) {
        if self.can_be_under_a_scenario()
            && (!self.choices.asked || self.choices.load.is_stale())
            && let Some(worker) = ctx.api.as_ref()
        {
            self.choices.asked = true;
            self.choices
                .load
                .start(worker, |api| api.scenarios().map_err(|e| e.to_string()));
        }
        match self.choices.load.poll() {
            Some(Done::Ready(Ok(all))) => {
                // The open list names the scenarios by their place, so it is opened again.
                if matches!(self.choices.open, Open::Scenario(_)) {
                    self.choices.open = Open::Nothing;
                    self.choices.wanted = Some(Wanted::Scenario);
                }
                self.choices.scenarios = Some(all);
            }
            Some(Done::Ready(Err(why))) => {
                if self.choices.wanted.take() == Some(Wanted::Scenario) {
                    self.notice = Some(Notice::Error(why));
                }
            }
            Some(Done::Lost) | None => {}
        }
    }

    fn can_be_under_a_scenario(&self) -> bool {
        let run = self.worker.as_ref();
        run.is_some_and(|run| takes_scenario(&run.engine.kind))
    }

    /// Opens the list of scenarios once they are read, or says that there is none.
    fn open_scenarios(&mut self) {
        if self.choices.load.is_pending() {
            return;
        }
        let Some(all) = &self.choices.scenarios else {
            return;
        };
        if all.is_empty() && self.scenario_name().is_none() {
            self.choices.wanted = None;
            self.notice = Some(Notice::Info(t("s111.scenario.none")));
            return;
        }
        let actual = PickOption::new(None, t("s111.scenario.actual"));
        let named = all.iter().enumerate();
        let named = named.map(|(at, s)| PickOption::new(Some(at), s.name.clone()));
        self.choices.open = Open::Scenario(std::iter::once(actual).chain(named).collect());
        self.choices.focus_pending = true;
        self.choices.wanted = None;
    }

    /// The keys of the choices, read before the report's own.
    fn read_choice_keys(&mut self, ui: &Ui) {
        let busy = self.period_edit.is_some()
            || self.types.is_open()
            || self.auto_column.is_open()
            || self.configure.is_open()
            || self.print.preview().is_some();
        if busy {
            return;
        }
        let key = |modifiers, key| ui.ctx().input_mut(|i| i.consume_key(modifiers, key));
        if self.choices.is_open() {
            if matches!(self.choices.open, Open::Columnar(..)) && key(Modifiers::COMMAND, Key::A) {
                self.show_columnar();
            }
            return;
        }
        if self.bills() && key(Modifiers::NONE, Key::F6) {
            self.choices.wanted = Some(Wanted::Ageing);
        }
        if self.register_vouchers() {
            // Alt+F8 before F8: a plain key matches with Alt held too.
            if key(Modifiers::ALT, Key::F8) {
                self.choices.wanted = Some(Wanted::Extract);
            } else if key(Modifiers::NONE, Key::F8) {
                self.choices.wanted = Some(Wanted::Columnar);
            }
        }
        if self.can_be_under_a_scenario() && key(Modifiers::ALT, Key::S) {
            self.want(Wanted::Scenario);
        }
    }

    fn show_columnar(&mut self) {
        if let Some(form) = self.columnar_form_mut() {
            let spec = form.spec();
            self.set_columnar(spec);
        }
    }

    /// `hints` with the keys of the choices this report has, before Esc.
    pub(super) fn with_choice_keys(&self, mut hints: Vec<KeyHint>) -> Vec<KeyHint> {
        let mut own = Vec::new();
        if self.bills() {
            own.push(KeyHint::new("F6", t("s111.ageing.method")));
        }
        if self.register_vouchers() {
            own.push(KeyHint::new("F8", t("s111.columnar.name")));
            let other = if self.is_extract() {
                "s111.extract.back"
            } else {
                "s111.extract.name"
            };
            own.push(KeyHint::new("Alt+F8", t(other)));
            if self.is_extract() {
                own.push(KeyHint::new("Alt+F1", lit(self.detail_switch())));
            }
        }
        if self.shows_scenario() {
            own.push(KeyHint::new("Alt+S", t("s111.scenario.name")));
        }
        let at = hints.iter().position(|hint| hint.keys == "Esc");
        let tail = hints.split_off(at.unwrap_or(hints.len()));
        hints.extend(own);
        hints.extend(tail);
        hints
    }

    /// Whether the scenario's button is shown: the report can be under one, and the company has
    /// some or this one already is.
    fn shows_scenario(&self) -> bool {
        let some = self
            .choices
            .scenarios
            .as_ref()
            .is_some_and(|s| !s.is_empty());
        self.can_be_under_a_scenario() && (some || self.scenario_name().is_some())
    }

    /// The line of buttons under the page head, then the list or form that is open.
    pub(super) fn draw_choices(&mut self, ui: &mut Ui) {
        if self.print.preview().is_some() {
            return;
        }
        if self.bills() || self.register_vouchers() || self.shows_scenario() {
            let clicked = ui.horizontal_wrapped(|ui| self.draw_bar(ui)).inner;
            ui.add_space(8.0);
            if let Some(wanted) = clicked {
                self.choices.close();
                self.want(wanted);
                ui.ctx().request_repaint();
            }
        }
        match self.choices.open {
            Open::Nothing => {}
            Open::Ageing => self.draw_ageing(ui),
            Open::Scenario(_) => self.draw_scenarios(ui),
            Open::Columnar(..) => self.draw_columnar(ui),
        }
    }

    /// The buttons of the choices this report has. Returns the one clicked.
    fn draw_bar(&self, ui: &mut Ui) -> Option<Wanted> {
        let mut clicked = None;
        let mut offer = |words: &str, key: &str, wanted: Wanted| {
            if button(ui, words, Some(key), ButtonKind::Secondary).clicked() {
                clicked = Some(wanted);
            }
        };
        if self.bills() {
            let words = ageing_words(self.aged_by_bill_date());
            offer(&words, "F6", Wanted::Ageing);
        }
        if self.register_vouchers() {
            offer(&t("s111.columnar.name"), "F8", Wanted::Columnar);
            if self.is_extract() {
                offer(&t("s111.extract.back"), "Alt+F8", Wanted::Extract);
                offer(&lit(self.detail_switch()), "Alt+F1", Wanted::Detail);
            } else {
                offer(&t("s111.extract.name"), "Alt+F8", Wanted::Extract);
            }
        }
        if self.shows_scenario() {
            let name = self.scenario_name();
            let name = name.unwrap_or_else(|| t("s111.scenario.actual"));
            let words = tf("s111.scenario.shown", &[("name", &name)]);
            offer(&words, "Alt+S", Wanted::Scenario);
        }
        clicked
    }

    fn draw_ageing(&mut self, ui: &mut Ui) {
        let options: Vec<_> = [false, true]
            .into_iter()
            .map(|by_bill| PickOption::new(by_bill, ageing_words(by_bill)))
            .collect();
        let mut current = Some(self.aged_by_bill_date());
        let label = t("s111.ageing.method");
        let focus = std::mem::take(&mut self.choices.focus_pending);
        if list(ui, "ageing", &label, &mut current, &options, focus)
            && let Some(by_bill) = current
        {
            self.set_ageing(by_bill);
        }
    }

    fn draw_scenarios(&mut self, ui: &mut Ui) {
        let shown = self.worker.as_ref().map(|run| run.engine.scenario.clone());
        let all = self.choices.scenarios.clone().unwrap_or_default();
        let at = all.iter().position(|s| Some(s.scenario()) == shown);
        let focus = std::mem::take(&mut self.choices.focus_pending);
        let Open::Scenario(options) = &self.choices.open else {
            return;
        };
        let mut current = Some(at);
        let label = t("s111.scenario.name");
        if !list(ui, "scenario", &label, &mut current, options, focus) {
            return;
        }
        let chosen = current.flatten().and_then(|at| all.get(at));
        self.set_scenario(chosen.map_or(Scenario::Actual, ScenarioMaster::scenario));
    }

    fn draw_columnar(&mut self, ui: &mut Ui) {
        let focus = std::mem::take(&mut self.choices.focus_pending);
        let Open::Columnar(form, lists) = &mut self.choices.open else {
            return;
        };
        let (mut show, mut close, mut back) = (false, false, false);
        ui.group(|ui| {
            ui.label(t("s111.columnar.lead"));
            let mut group = Some(form.group);
            let label = t("s111.columnar.group");
            if list(ui, "group", &label, &mut group, &lists.groups, focus) {
                form.group = group.flatten();
            }
            let mut ledger = Some(form.ledger);
            let label = t("s111.columnar.ledger");
            if list(ui, "ledger", &label, &mut ledger, &lists.ledgers, false) {
                form.ledger = ledger.flatten();
            }
            let rest: Vec<_> = [RestColumns::Each, RestColumns::One, RestColumns::Hidden]
                .into_iter()
                .map(|rest| PickOption::new(rest, rest_words(rest)))
                .collect();
            let mut chosen = Some(form.rest);
            let label = t("s111.columnar.rest");
            if list(ui, "rest", &label, &mut chosen, &rest, false) {
                form.rest = chosen.unwrap_or_default();
            }
            ui.horizontal_wrapped(|ui| {
                for detail in ColumnarDetail::ALL {
                    let mut on = form.details.contains(&detail);
                    if ui.checkbox(&mut on, lit(detail.heading())).changed() {
                        form.details.retain(|d| *d != detail);
                        if on {
                            form.details.push(detail);
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let words = t("s111.columnar.show");
                show = button(ui, &words, Some("Ctrl+A"), ButtonKind::Primary).clicked();
                close = button(ui, &lit("Cancel"), Some("Esc"), ButtonKind::Secondary).clicked();
                back = button(ui, &t("s111.extract.back"), None, ButtonKind::Secondary).clicked();
            });
        });
        ui.add_space(8.0);
        if show {
            self.show_columnar();
        } else if close {
            self.choices.close();
        } else if back {
            self.set_extract(false);
        }
    }
}

/// One labelled pick list. Returns whether an option was chosen in this frame.
fn list<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    label: &str,
    current: &mut Option<T>,
    options: &[PickOption<T>],
    focus: bool,
) -> bool {
    let form = ui.scope_id().with("s111-choices");
    let id = form.with(name);
    if focus {
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
    ui.horizontal(|ui| {
        ui.label(label);
        pick(ui, form, id, label, FIELD_WIDTH, current, options, "").chosen
    })
    .inner
}
