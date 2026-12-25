//! Alt+N on the profit and loss: Auto Column, one column per month or per quarter (round s39).
//!
//! The product's page says "Profit & Loss A/c > Alt+N (Auto Column)" and "Select Quarterly in the
//! Auto Column field" (<https://help.tallysolutions.com/profit-and-loss-statement-tally/>, read
//! 2026-12-07). Each column is the engine's report for that column's period alone
//! (`ledgerly_reports::columns`); this list only chooses the columns. The list is the same inline
//! list as the day book's F4 (mock `profit-and-loss.auto-column`), with None first and the cursor
//! on the columns shown now.

use egui::Ui;
use ledgerly_api::{
    ColumnSpec, ReportKind, VALUATION_CURRENT_LABEL, VALUATION_METHODS, valuation_method_label,
};
use ledgerly_core::{FinancialYear, GroupId, Period};
use ledgerly_model::ValuationMethod;

use super::model::ViewReport;
use super::{ReportViewScreen, pending_report};
use crate::i18n;
use crate::ui::pick::{PickOption, pick};

/// Width of the list's field.
const FIELD_WIDTH: f32 = 260.0;

/// The columns Auto Column offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoColumns {
    /// One column for the report's period.
    #[default]
    None,
    /// A column for each day (round s43: the Balance Sheet page's "daily, weekly, monthly,
    /// quarterly").
    Daily,
    /// A column for each month.
    Monthly,
    /// A column for each quarter of the financial year.
    Quarterly,
    /// A column for each half of the financial year (round s111,
    /// `ledgerly_reports::params::half_year_periods`).
    HalfYearly,
    /// A column for each financial year (round s111).
    Yearly,
    /// A column for the report as it stands, then one for each stock valuation method (round
    /// s101): offered on the Profit & Loss A/c and the Balance Sheet of a company that values
    /// stock items, and (round s106) on the Stock Summary.
    ValuationMethods,
}

impl AutoColumns {
    /// The word the list and the subtitle show.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            AutoColumns::None => "None",
            AutoColumns::Daily => "Daily",
            AutoColumns::Monthly => "Monthly",
            AutoColumns::Quarterly => "Quarterly",
            AutoColumns::HalfYearly => "Half Yearly",
            AutoColumns::Yearly => "Yearly",
            AutoColumns::ValuationMethods => "Stock Valuation Methods",
        }
    }

    /// The engine's columns for `period`: days are the period's; quarters are the financial year's,
    /// clipped to it.
    ///
    /// # Errors
    /// The reason in words when `period` does not lie inside one financial year.
    pub fn spec(self, period: Period) -> Result<ColumnSpec, String> {
        match self {
            AutoColumns::None => Ok(ColumnSpec::Single),
            AutoColumns::Daily => ledgerly_api::day_periods(period)
                .map(ColumnSpec::Comparative)
                .map_err(|e| e.to_string()),
            AutoColumns::Monthly => Ok(ColumnSpec::Monthly),
            AutoColumns::Quarterly => FinancialYear::containing(period.from())
                .map_err(|e| e.to_string())
                .and_then(|fy| ledgerly_api::quarter_periods(period, fy).map_err(|e| e.to_string()))
                .map(ColumnSpec::Comparative),
            AutoColumns::HalfYearly => FinancialYear::containing(period.from())
                .map_err(|e| e.to_string())
                .and_then(|fy| {
                    ledgerly_api::half_year_periods(period, fy).map_err(|e| e.to_string())
                })
                .map(ColumnSpec::Comparative),
            AutoColumns::Yearly => ledgerly_api::year_periods(period)
                .map(ColumnSpec::Comparative)
                .map_err(|e| e.to_string()),
            AutoColumns::ValuationMethods => Ok(ColumnSpec::ValuationMethods),
        }
    }
}

/// The open list and the columns chosen.
#[derive(Debug, Default)]
pub(super) struct AutoColumn {
    /// Alt+N was pressed.
    pub(super) wanted: bool,
    list: Option<Vec<PickOption<AutoColumns>>>,
    focus_pending: bool,
    /// The columns shown.
    pub(super) chosen: AutoColumns,
    /// A group ledgers drill shown as its group summary while columns are chosen (round s42):
    /// None brings the group ledgers back.
    pub(super) group_ledgers: Option<GroupId>,
}

impl AutoColumn {
    /// Whether the list is open, so the report's own keys wait.
    pub(super) fn is_open(&self) -> bool {
        self.list.is_some()
    }

    /// Closes the list and leaves the report as it was.
    pub(super) fn close(&mut self) {
        self.list = None;
    }

    /// Opens the list if Alt+N asked for it. On a ledger's summary (`ledger`, round s57) the
    /// list is None (the months) and Quarterly, the one choice the Cash/Bank Book page names
    /// (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08: "Press Alt+N
    /// (Auto Column) and select Quarterly").
    ///
    /// `valuation` adds Stock Valuation Methods, last in the list (round s101: the Balance Sheet
    /// page, <https://help.tallysolutions.com/balance-sheet-tally/>, read 2026-12-20: "Select
    /// Stock Valuation Methods in the Auto Column field"). The list is the product's, whose
    /// order the page does not give.
    ///
    /// On the Stock Summary (`stock`, round s106) the list is None and, where `valuation` offers
    /// it, Stock Valuation Methods: the report has no columns by day, month or quarter, and the
    /// list says nothing it cannot do (the Stock Summary page,
    /// <https://help.tallysolutions.com/stock-summary/>, read 2026-12-21: Alt+N, then "Stock
    /// Valuation Methods" in the Auto Repeat Columns screen).
    pub(super) fn open(&mut self, ledger: bool, valuation: bool, stock: bool) {
        if !std::mem::take(&mut self.wanted) {
            return;
        }
        let choices: &[AutoColumns] = if ledger {
            &[AutoColumns::None, AutoColumns::Quarterly]
        } else if stock && valuation {
            &[AutoColumns::None, AutoColumns::ValuationMethods]
        } else if stock {
            &[AutoColumns::None]
        } else if valuation {
            &[
                AutoColumns::None,
                AutoColumns::Daily,
                AutoColumns::Monthly,
                AutoColumns::Quarterly,
                AutoColumns::HalfYearly,
                AutoColumns::Yearly,
                AutoColumns::ValuationMethods,
            ]
        } else {
            &[
                AutoColumns::None,
                AutoColumns::Daily,
                AutoColumns::Monthly,
                AutoColumns::Quarterly,
                AutoColumns::HalfYearly,
                AutoColumns::Yearly,
            ]
        };
        self.list = Some(
            choices
                .iter()
                .copied()
                .map(|c| PickOption::new(c, i18n::lit(c.label())))
                .collect(),
        );
        self.focus_pending = true;
    }

    /// Draws the open list. Returns the columns chosen in this frame.
    fn draw(&mut self, ui: &mut Ui) -> Option<AutoColumns> {
        let list = self.list.as_ref()?;
        let form = ui.scope_id().with("auto-column");
        let id = form.with("columns");
        let mut current = Some(self.chosen);
        let label = i18n::lit("Auto Column");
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
        current
    }
}

impl ReportViewScreen {
    /// Whether the Alt+N list is open.
    #[must_use]
    pub fn auto_column_list_open(&self) -> bool {
        self.auto_column.is_open()
    }

    /// The choices of the open Alt+N list, in order; empty when it is closed.
    #[must_use]
    pub fn auto_column_choices(&self) -> Vec<AutoColumns> {
        self.auto_column
            .list
            .as_ref()
            .map_or_else(Vec::new, |list| list.iter().map(|o| o.value).collect())
    }

    /// The columns Auto Column shows.
    #[must_use]
    pub fn auto_columns(&self) -> AutoColumns {
        self.auto_column.chosen
    }

    /// Asks the engine for the report with `columns`, as choosing them in the Alt+N list does.
    /// The old figures are not left on screen while the engine answers.
    pub fn set_auto_columns(&mut self, columns: AutoColumns) {
        let params = self.report.params;
        let Some(run) = self.worker.as_mut() else {
            return;
        };
        // Round s57: on a ledger's summary None is the months and Quarterly the period's
        // quarters; the list offers nothing else there.
        let ledger = matches!(
            super::ledger_layout(&run.engine),
            Some(super::LedgerLayout::Monthly | super::LedgerLayout::Quarterly)
        );
        let spec = match columns {
            AutoColumns::None if ledger => Ok(ColumnSpec::Monthly),
            AutoColumns::Daily
            | AutoColumns::Monthly
            | AutoColumns::HalfYearly
            | AutoColumns::Yearly
            | AutoColumns::ValuationMethods
                if ledger =>
            {
                Err(format!(
                    "a ledger's summary has no {} columns",
                    columns.label()
                ))
            }
            AutoColumns::None
            | AutoColumns::Daily
            | AutoColumns::Monthly
            | AutoColumns::Quarterly
            | AutoColumns::HalfYearly
            | AutoColumns::Yearly
            | AutoColumns::ValuationMethods => columns.spec(run.engine.period),
        };
        match spec {
            Ok(spec) => run.engine.columns = spec,
            Err(reason) => {
                self.fail(reason);
                return;
            }
        }
        // Round s42: a group's drill is the group ledgers report (GSTIN, opening, movements and
        // closing of every ledger under it), which has no columns; its Auto Column shows the group
        // summary's (mock `balance-sheet.group-monthly`): each column the closing balances one
        // level down at the column's end, in its Debit and Credit pair. None brings the group
        // ledgers back.
        if let ReportKind::GroupLedgers(g) = run.engine.kind
            && columns != AutoColumns::None
        {
            self.auto_column.group_ledgers = Some(g);
            run.engine.kind = ReportKind::GroupSummary(g);
        } else if let ReportKind::GroupSummary(g) = run.engine.kind
            && columns == AutoColumns::None
            && self.auto_column.group_ledgers == Some(g)
        {
            self.auto_column.group_ledgers = None;
            run.engine.kind = ReportKind::GroupLedgers(g);
        }
        self.auto_column.chosen = columns;
        // Choosing closes the list, as choosing in it does.
        self.auto_column.close();
        self.report = pending_report(params);
        self.lines = None;
        self.read.take();
        self.selected = 0;
        self.refresh(params);
    }

    /// Draws the open Auto Column list and runs the report with the columns chosen.
    pub(super) fn draw_auto_column(&mut self, ui: &mut Ui) {
        if let Some(columns) = self.auto_column.draw(ui) {
            self.set_auto_columns(columns);
        }
    }
}

/// The key of the heading of `method`'s column in the language files.
fn heading_key(method: ValuationMethod) -> &'static str {
    match method {
        ValuationMethod::AverageCost => "lit.valuation_average_cost",
        ValuationMethod::Fifo => "lit.valuation_fifo",
        ValuationMethod::LastPurchaseCost => "lit.valuation_last_purchase_cost",
        ValuationMethod::StandardCost => "lit.valuation_standard_cost",
    }
}

/// Puts the headings of a report's stock valuation columns in the language of the screen (round
/// s101). The engine words each heading in English, alone (Profit & Loss A/c) or with the side
/// after it (Balance Sheet, "FIFO Liabilities"), so only the method's own words are replaced.
pub(super) fn translate_headings(report: &mut ViewReport) {
    let mut names: Vec<(&str, String)> =
        vec![(VALUATION_CURRENT_LABEL, i18n::t("lit.valuation_current"))];
    names.extend(
        VALUATION_METHODS
            .into_iter()
            .map(|method| (valuation_method_label(method), i18n::t(heading_key(method)))),
    );
    for column in &mut report.columns {
        let renamed = names.iter().find_map(|(english, shown)| {
            column
                .strip_prefix(*english)
                .filter(|rest| rest.is_empty() || rest.starts_with(' '))
                .map(|rest| format!("{shown}{rest}"))
        });
        if let Some(renamed) = renamed {
            *column = renamed;
        }
    }
}
