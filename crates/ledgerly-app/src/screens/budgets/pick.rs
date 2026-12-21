//! The List of Budgets that F10 on the Trial Balance opens (S26).
//!
//! "Open Trial Balance > F10 (Budget Variance) and select the budget from the List of Budgets"
//! (`help.tallysolutions.com/budgets/`, last updated 2026-11-19, read 2026-11-30). Enter on a
//! budget replaces this list with the Trial Balance with that budget's Budget, Actuals and Budget
//! Variance columns, for the Trial Balance's own period and date: the help's screenshot keeps its
//! report's date ("For 1-Apr-23"). Esc returns to the Trial Balance. With no budget the list says
//! there is none: an older release's page says Budget Variance is active only when a budget
//! exists (`help.tallysolutions.com/docs/te9rel64/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm`).
//! The words and the layout are ours; the mock states are `budget-list.default` and `.empty`.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{AnalysisKind, ReportKind, ReportParams};

use super::draw::icon_note;
use super::parse::read_all;
use super::{BudgetRow, BudgetsState};
use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::wire::{Done, Latest};
use crate::ui::card::card_flush;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::NoteKind;
use crate::ui::page_head::page_head;
use crate::worker::ApiWorker;

/// The list's columns: Budget, From, To.
const COLUMNS: [Width; 3] = [Width::Rest, Width::Fixed(160.0), Width::Fixed(160.0)];

/// The List of Budgets for the Trial Balance whose parameters it was opened from.
#[derive(Debug)]
pub struct BudgetPickScreen {
    from: ReportParams,
    state: BudgetsState,
    load: Latest<Result<Vec<(BudgetRow, ledgerly_api::Budget)>, String>>,
    started: bool,
    selected: usize,
}

impl BudgetPickScreen {
    /// The list for the Trial Balance shown with `from`, before it has read the budgets.
    #[must_use]
    pub fn new(from: ReportParams) -> Self {
        Self {
            from,
            state: BudgetsState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
        }
    }

    fn budgets(&self) -> &[BudgetRow] {
        match &self.state {
            BudgetsState::Ready(rows) => rows,
            BudgetsState::Loading | BudgetsState::Failed(_) => &[],
        }
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started {
            self.started = true;
            self.load.start(worker, read_all);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => {
                    BudgetsState::Ready(read.into_iter().map(|(row, _)| row).collect())
                }
                Done::Ready(Err(why)) => BudgetsState::Failed(why),
                Done::Lost => BudgetsState::Failed(t("budgets.worker_stopped")),
            };
            let count = self.budgets().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
    }

    /// The Trial Balance with the columns of the budget on the cursor, at the list's period.
    fn report(&self) -> Option<Box<dyn Screen>> {
        let budget = self.budgets().get(self.selected)?;
        let params = ReportParams {
            kind: ReportKind::Analysis(AnalysisKind::TrialBalanceBudget(budget.name.clone())),
            ..self.from.clone()
        };
        let source = crate::screens::report_view::ReportSource::worker(params);
        crate::screens::report_view::ReportViewScreen::worker(source)
            .map(|s| Box::new(s) as Box<dyn Screen>)
    }

    /// Reads this frame's keys; `true` when Enter asked for the report.
    fn handle_keys(&mut self, ui: &mut Ui) -> bool {
        let (open, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        let count = self.budgets().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        open
    }

    /// The list, or why there is none; `Some(row)` when a row was clicked.
    fn draw_list(&self, ui: &mut Ui) -> Option<usize> {
        let rows = match &self.state {
            BudgetsState::Loading => {
                // The list is on its way: lines to come, never a count (s28).
                crate::ui::skeleton::lines(
                    ui,
                    &crate::ui::skeleton::loading(&t("budgets.pick.title")),
                    &[0.8, 0.62, 0.72, 0.5],
                );
                return None;
            }
            BudgetsState::Failed(why) => {
                icon_note(ui, NoteKind::Bad, &tf("budgets.failed", &[("why", why)]));
                return None;
            }
            BudgetsState::Ready(rows) => rows,
        };
        if rows.is_empty() {
            icon_note(ui, NoteKind::Warn, &t("budgets.pick.empty"));
            return None;
        }
        let mut clicked = None;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let head = [
                t("budgets.col.budget"),
                t("budgets.col.from"),
                t("budgets.col.to"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let cells = rows
                .iter()
                .map(|b| {
                    vec![
                        mock_table::text_owned(b.name.clone()),
                        mock_table::text_owned(crate::ui::format::date(b.period.from())),
                        mock_table::text_owned(crate::ui::format::date(b.period.to())),
                    ]
                })
                .collect();
            let (_, lines) =
                mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(self.selected));
            for (at, (line, b)) in lines.iter().zip(rows).enumerate() {
                let response = ui.interact(
                    *line,
                    ui.make_persistent_id(("budget-pick-row", at)),
                    egui::Sense::click(),
                );
                crate::ui::a11y::name(ui, &response, egui::Role::Row, &b.name);
                if response.double_clicked() {
                    clicked = Some(at);
                }
            }
        });
        clicked
    }
}

impl Screen for BudgetPickScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("budgets.pick.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(tf(
            "budgets.pick.sub",
            &[(
                "period",
                &crate::screens::report_view::period_text(self.from.period),
            )],
        ))
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.budgets().is_empty() {
            return vec![KeyHint::new("Esc", t("budgets.pick.kb.back"))];
        }
        vec![
            KeyHint::new("J / K", t("budgets.kb.move")),
            KeyHint::new("Enter", t("budgets.pick.kb.open")),
            KeyHint::new("Esc", t("budgets.pick.kb.back")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.budgets().get(self.selected).map(|b| b.name.clone())
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if let Some(w) = ctx.api.as_ref() {
            self.tick(w);
        }
        if self.load.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let mut open = self.handle_keys(ui);
        let title = self.title(&crate::i18n::Tr::default());
        let sub = self.subtitle(&crate::i18n::Tr::default());
        page_head(ui, &title, sub.as_deref(), |_| {});
        if let Some(at) = self.draw_list(ui) {
            self.selected = at;
            open = true;
        }
        if open && let Some(screen) = self.report() {
            return ScreenAction::Replace(screen);
        }
        ScreenAction::Stay
    }
}
