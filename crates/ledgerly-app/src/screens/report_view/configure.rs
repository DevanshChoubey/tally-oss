//! F12 (Configure) on a ledger's summaries (round s57): one Yes or No option, in the same inline
//! list as Auto Column (mock `balance-sheet.ledger-quarterly-configure` and
//! `.ledger-daily-configure`).
//!
//! The Cash/Bank Book page (<https://help.tallysolutions.com/cash-bank-book-tally/>, read
//! 2026-12-08) names two: on the Ledger Monthly Summary with Auto Column Quarterly, "Set the Show
//! Total Column to Yes if you want the total of Closing Balances to appear in the report"; on the
//! Daily Breakup of Ledger, "Press F12 (Configure) ... and set Show Highest Balance & Lowest
//! Balance to Yes, to see the highest or lowest cash balance recorded in the month". Both start
//! at No. The figures they show are the engine's: the Total column is the engine's own, hidden
//! while the option is No, and the highest and lowest balance come with the breakup's answer
//! (`ledgerly_api::highest_and_lowest`).

use egui::Ui;

use super::ReportViewScreen;
use crate::i18n;
use crate::ui::pick::{PickOption, pick};

/// Width of the list's field.
const FIELD_WIDTH: f32 = 260.0;

/// The option F12 sets on the report shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigOption {
    /// The Ledger Monthly Summary with quarters: the total of the quarters' closing balances.
    ShowTotalColumn,
    /// The Daily Breakup of Ledger: the highest and lowest day's closing balance.
    ShowHighestLowest,
}

impl ConfigOption {
    /// The option's name, as the page words it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ConfigOption::ShowTotalColumn => "Show Total Column",
            ConfigOption::ShowHighestLowest => "Show Highest Balance & Lowest Balance",
        }
    }
}

/// The values the options hold.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct ConfigValues {
    /// Show Total Column is Yes.
    pub(super) show_total: bool,
    /// Show Highest Balance & Lowest Balance is Yes.
    pub(super) show_high_low: bool,
}

/// The open list and the options set.
#[derive(Debug, Default)]
pub(super) struct Configure {
    /// F12 was pressed.
    pub(super) wanted: bool,
    list: Option<(ConfigOption, Vec<PickOption<bool>>)>,
    focus_pending: bool,
    /// The options as set.
    pub(super) values: ConfigValues,
}

impl Configure {
    /// Whether the list is open, so the report's own keys wait.
    pub(super) fn is_open(&self) -> bool {
        self.list.is_some()
    }

    /// Closes the list and leaves the option as it was.
    pub(super) fn close(&mut self) {
        self.list = None;
    }

    /// Opens the list for `option` if F12 asked for it; F12 on a report with no option does
    /// nothing.
    pub(super) fn open(&mut self, option: Option<ConfigOption>) {
        if !std::mem::take(&mut self.wanted) {
            return;
        }
        let Some(option) = option else {
            return;
        };
        let list = [false, true]
            .into_iter()
            .map(|yes| PickOption::new(yes, i18n::lit(if yes { "Yes" } else { "No" })))
            .collect();
        self.list = Some((option, list));
        self.focus_pending = true;
    }

    /// The value `option` holds now.
    fn value(&self, option: ConfigOption) -> bool {
        match option {
            ConfigOption::ShowTotalColumn => self.values.show_total,
            ConfigOption::ShowHighestLowest => self.values.show_high_low,
        }
    }

    /// Draws the open list. Returns the option and the value chosen in this frame.
    fn draw(&mut self, ui: &mut Ui) -> Option<(ConfigOption, bool)> {
        let (option, list) = self.list.as_ref()?;
        let option = *option;
        let form = ui.scope_id().with("configure");
        let id = form.with("option");
        let mut current = Some(self.value(option));
        let label = i18n::lit(option.label());
        let mut chosen = false;
        if std::mem::take(&mut self.focus_pending) {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        ui.horizontal(|ui| {
            ui.label(label.as_str());
            chosen = pick(ui, form, id, &label, FIELD_WIDTH, &mut current, list, "").chosen;
        });
        if !chosen {
            return None;
        }
        self.list = None;
        current.map(|value| (option, value))
    }
}

impl ReportViewScreen {
    /// Whether the F12 list is open.
    #[must_use]
    pub fn configure_list_open(&self) -> bool {
        self.configure.is_open()
    }

    /// The name of the option F12 sets on the report shown, or `None` when it has none.
    #[must_use]
    pub fn configure_option(&self) -> Option<&'static str> {
        self.config_option().map(ConfigOption::label)
    }

    /// Sets Show Total Column, as choosing it in the F12 list does.
    pub fn set_show_total_column(&mut self, yes: bool) {
        self.configure.values.show_total = yes;
        self.relayout_ledger_lines();
    }

    /// Sets Show Highest Balance & Lowest Balance, as choosing it in the F12 list does.
    pub fn set_show_highest_lowest(&mut self, yes: bool) {
        self.configure.values.show_high_low = yes;
        self.relayout_ledger_lines();
    }

    /// Draws the open F12 list and applies the value chosen.
    pub(super) fn draw_configure(&mut self, ui: &mut Ui) {
        match self.configure.draw(ui) {
            Some((ConfigOption::ShowTotalColumn, yes)) => self.set_show_total_column(yes),
            Some((ConfigOption::ShowHighestLowest, yes)) => self.set_show_highest_lowest(yes),
            None => {}
        }
    }
}
