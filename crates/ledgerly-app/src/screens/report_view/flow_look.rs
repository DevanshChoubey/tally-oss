//! The mock looks of the analysis reports of round s26 beyond Ratio Analysis: the Cash Flow, the
//! Funds Flow and their summaries (`cash-flow.*` and `funds-flow.*` in the mock). The title,
//! breadcrumb, line under the title and key hints of each; the rows are the engine's, drawn as the
//! generic table draws them.

use ledgerly_api::AnalysisKind;
use ledgerly_core::Period;

use super::mock::Mock;

/// Which flow report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FlowLook {
    /// `cash-flow.default`: the Cash Flow by month.
    Cash,
    /// `cash-flow.summary`: one month's Cash Flow Summary.
    CashSummary,
    /// `funds-flow.default`: the Funds Flow by month.
    Funds,
    /// `funds-flow.summary`: one month's Funds Flow Summary.
    FundsSummary,
}

/// The mock look of an analysis report; `None` for the MSME reports, the Budget Variance and the
/// reports with budget columns, which the mock draws as the generic report table (`budget-variance.default`,
/// `budget-columns.trial-balance`, `budget-columns.group`).
pub(super) fn mock_of(kind: &AnalysisKind) -> Option<Mock> {
    match kind {
        AnalysisKind::RatioAnalysis => Some(Mock::Ratios),
        AnalysisKind::CashFlow => Some(Mock::Flow(FlowLook::Cash)),
        AnalysisKind::CashFlowSummary => Some(Mock::Flow(FlowLook::CashSummary)),
        AnalysisKind::FundsFlow => Some(Mock::Flow(FlowLook::Funds)),
        AnalysisKind::FundsFlowSummary => Some(Mock::Flow(FlowLook::FundsSummary)),
        AnalysisKind::BudgetVariance(_)
        | AnalysisKind::TrialBalanceBudget(_)
        | AnalysisKind::GroupSummaryBudget(..)
        | AnalysisKind::MsmeDues
        | AnalysisKind::MsmeYearEnd
        | AnalysisKind::CashBankBook
        | AnalysisKind::CashFlowProjection { .. }
        | AnalysisKind::Schedule3BalanceSheet
        | AnalysisKind::Schedule3ProfitAndLoss
        | AnalysisKind::MsmeInterest
        | AnalysisKind::MsmePaidLater
        | AnalysisKind::CreditLimits
        | AnalysisKind::Interest
        | AnalysisKind::LedgerInterest(_)
        | AnalysisKind::InCurrency(..) => None,
    }
}

impl FlowLook {
    /// The page title, as the engine titles the report.
    pub(super) fn page_title(self) -> &'static str {
        match self {
            FlowLook::Cash => "Cash Flow",
            FlowLook::CashSummary => "Cash Flow Summary",
            FlowLook::Funds => "Funds Flow",
            FlowLook::FundsSummary => "Funds Flow Summary",
        }
    }

    /// The breadcrumb's last part and the key bar's name.
    pub(super) fn crumb(self) -> &'static str {
        match self {
            FlowLook::Cash => "Cash flow",
            FlowLook::CashSummary => "Cash flow summary",
            FlowLook::Funds => "Funds flow",
            FlowLook::FundsSummary => "Funds flow summary",
        }
    }

    /// The line under the title: the period and what the rows are.
    pub(super) fn subtitle(self, period: Period) -> String {
        let from = period.from();
        let start = format!(
            "{} {}",
            from.day(),
            crate::ui::format::month_abbrev_in(from.month(), &crate::i18n::current())
        );
        let key = match self {
            FlowLook::Cash => "report.sub.cash_flow",
            FlowLook::CashSummary => "report.sub.cash_flow_summary",
            FlowLook::Funds => "report.sub.funds_flow",
            FlowLook::FundsSummary => "report.sub.funds_flow_summary",
        };
        crate::i18n::tf(
            key,
            &[
                ("start", &start),
                ("end", &crate::ui::format::date(period.to())),
            ],
        )
    }

    /// The key hints after the report's name, as (key, action).
    pub(super) fn keys(self) -> Vec<(&'static str, &'static str)> {
        match self {
            FlowLook::Cash | FlowLook::Funds | FlowLook::FundsSummary => vec![
                ("J / K", "Move"),
                ("Enter", "Open"),
                ("Esc", "Back"),
                ("Ctrl+E", "Export"),
                ("F2", "Period"),
            ],
            // The summary's groups open nothing (`ledgerly_reports::cash_flow`).
            FlowLook::CashSummary => vec![("J / K", "Move"), ("Esc", "Back"), ("Ctrl+E", "Export")],
        }
    }
}
