//! The analysis reports of round s26, behind one [`crate::ReportKind::Analysis`] variant so that the
//! shared `ReportKind` grows by one arm: ratio analysis ([`crate::ratios`]), cash flow
//! ([`crate::cash_flow`]), funds flow ([`crate::funds_flow`]), budget variance
//! ([`crate::budgets`]) and the budget columns of the Trial Balance and Group Summary
//! ([`crate::budget_columns`]).
//!
//! A row of an analysis report that is explained by another whole report (the Current Ratio by
//! the Balance Sheet, the Gross Profit % by the Profit & Loss A/c) carries
//! [`crate::DrillKey::Analysis`] with an [`AnalysisDrill`]; [`crate::drill::drill_down`] turns it
//! into that report's parameters.
//!
//! Figures that are not money (ratios, percentages, days) are exact decimals divided from paise
//! and rounded to two places, half away from zero, then written as text. The rounding is ours: the
//! product's help does not say how many places it shows.

use ledgerly_core::Paise;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

/// Which analysis report.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnalysisKind {
    /// Ratio Analysis: the principal groups and principal ratios ([`crate::ratios`]).
    RatioAnalysis,
    /// Cash Flow: the inflow and outflow of cash and bank for each month ([`crate::cash_flow`]).
    CashFlow,
    /// Cash Flow Summary: one period's cash flow by group ([`crate::cash_flow`]).
    CashFlowSummary,
    /// Cash Flow Projection: the bank balance expected for each month left of the year
    /// ([`crate::cash_flow_projection`]).
    CashFlowProjection {
        /// Whether the Cash-in-Hand is in the balance.
        cash: bool,
        /// Whether the bills past their due date are in the first month.
        overdue: bool,
    },
    /// Funds Flow: the movement of working capital for each month ([`crate::funds_flow`]).
    FundsFlow,
    /// Funds Flow Summary: one period's sources and applications of funds ([`crate::funds_flow`]).
    FundsFlowSummary,
    /// Budget Variance: the lines of the named budget against the books ([`crate::budgets`]).
    BudgetVariance(String),
    /// The Trial Balance with the Budget, Actuals and Budget Variance columns of the named budget
    /// ([`crate::budget_columns`]).
    TrialBalanceBudget(String),
    /// The Group Summary of a group with the Budget, Actuals and Budget Variance columns of the
    /// named budget ([`crate::budget_columns`]).
    GroupSummaryBudget(ledgerly_core::GroupId, String),
    /// The bills of micro and small suppliers against the time MSMED Act s.15 gives
    /// ([`crate::msme::dues`]).
    MsmeDues,
    /// The sums owed to micro and small suppliers that a closed year may not deduct
    /// ([`crate::msme::year_end`]).
    MsmeYearEnd,
    /// The interest of MSMED Act s.16 on what micro and small suppliers were paid late
    /// ([`crate::msme::interest`]).
    MsmeInterest,
    /// The sums of an earlier year deducted in the year they were paid to micro and small
    /// suppliers ([`crate::msme::paid_later`]).
    MsmePaidLater,
    /// The parties past their credit limit or with overdue bills ([`crate::credit_limits`]).
    CreditLimits,
    /// The interest every ledger with interest settings bears ([`crate::interest`]).
    Interest,
    /// The workings of one ledger's interest ([`crate::interest`]).
    LedgerInterest(ledgerly_core::LedgerId),
    /// A financial statement in a foreign currency at the rate the user gave
    /// ([`crate::in_currency`]).
    InCurrency(
        crate::in_currency::CurrencyStatement,
        ledgerly_core::CurrencyId,
        ledgerly_core::Rate,
    ),
    /// The Balance Sheet in the form of Schedule III, Division I ([`crate::schedule3`]).
    Schedule3BalanceSheet,
    /// The Statement of Profit and Loss in that form ([`crate::schedule3`]).
    Schedule3ProfitAndLoss,
    /// The Cash/Bank Book: the cash and bank ledgers with their balances
    /// ([`crate::cash_bank_book`]).
    CashBankBook,
}

impl AnalysisKind {
    /// The report's title as the engine gives it.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self {
            AnalysisKind::RatioAnalysis => crate::ratios::TITLE,
            AnalysisKind::CashFlow => crate::cash_flow::TITLE,
            AnalysisKind::CashFlowSummary => crate::cash_flow::SUMMARY_TITLE,
            AnalysisKind::CashFlowProjection { .. } => crate::cash_flow_projection::TITLE,
            AnalysisKind::FundsFlow => crate::funds_flow::TITLE,
            AnalysisKind::FundsFlowSummary => crate::funds_flow::SUMMARY_TITLE,
            AnalysisKind::BudgetVariance(_) => crate::budgets::TITLE,
            AnalysisKind::TrialBalanceBudget(_) => crate::budget_columns::TRIAL_BALANCE_TITLE,
            AnalysisKind::GroupSummaryBudget(..) => crate::budget_columns::GROUP_SUMMARY_TITLE,
            AnalysisKind::MsmeDues => crate::msme::dues::TITLE,
            AnalysisKind::MsmeYearEnd => crate::msme::year_end::TITLE,
            AnalysisKind::MsmeInterest => crate::msme::interest::TITLE,
            AnalysisKind::MsmePaidLater => crate::msme::paid_later::TITLE,
            AnalysisKind::CreditLimits => crate::credit_limits::TITLE,
            AnalysisKind::Interest => crate::interest::TITLE,
            AnalysisKind::LedgerInterest(_) => crate::interest::LEDGER_TITLE,
            AnalysisKind::InCurrency(statement, ..) => statement.title(),
            AnalysisKind::Schedule3BalanceSheet => crate::schedule3::SHEET_TITLE,
            AnalysisKind::Schedule3ProfitAndLoss => crate::schedule3::PROFIT_TITLE,
            AnalysisKind::CashBankBook => crate::cash_bank_book::TITLE,
        }
    }
}

/// The whole report an analysis row drills into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnalysisDrill {
    /// The Balance Sheet as of the same date.
    BalanceSheet,
    /// The Profit & Loss A/c for the same period.
    ProfitAndLoss,
    /// The Cash Flow Summary of one month of the Cash Flow.
    CashFlowSummary(ledgerly_core::Period),
    /// The Funds Flow Summary of one month of the Funds Flow.
    FundsFlowSummary(ledgerly_core::Period),
    /// The workings of one ledger's interest, over the same period.
    LedgerInterest(ledgerly_core::LedgerId),
}

/// Places a non-money figure is rounded to.
const PLACES: u32 = 2;

/// `numerator / denominator × scale`, rounded to two places half away from zero; `None` when the
/// denominator is zero.
pub(crate) fn quotient(numerator: Paise, denominator: Paise, scale: Decimal) -> Option<Decimal> {
    if denominator.is_zero() {
        return None;
    }
    let n = Decimal::from(numerator.get());
    let d = Decimal::from(denominator.get());
    let q = n.checked_div(d)?.checked_mul(scale)?;
    Some(q.round_dp_with_strategy(PLACES, RoundingStrategy::MidpointAwayFromZero))
}

/// A decimal with exactly two places ("0.50", "-1.25").
pub(crate) fn two_places(value: Decimal) -> String {
    let mut v = value;
    v.rescale(PLACES);
    v.to_string()
}

/// The parameters of the report `drill` names. The Balance Sheet and the Profit & Loss A/c run
/// over the same period, date and scenario as `base`; a month's summary runs over that month, as
/// of its last day. All open condensed, in one column, unfiltered: the only form they compute.
#[must_use]
pub fn drill_params(drill: AnalysisDrill, base: &crate::ReportParams) -> crate::ReportParams {
    let (kind, period) = match drill {
        AnalysisDrill::BalanceSheet => (crate::ReportKind::BalanceSheet, base.period),
        AnalysisDrill::ProfitAndLoss => (crate::ReportKind::ProfitAndLoss, base.period),
        AnalysisDrill::CashFlowSummary(month) => (
            crate::ReportKind::Analysis(AnalysisKind::CashFlowSummary),
            month,
        ),
        AnalysisDrill::FundsFlowSummary(month) => (
            crate::ReportKind::Analysis(AnalysisKind::FundsFlowSummary),
            month,
        ),
        AnalysisDrill::LedgerInterest(ledger) => (
            crate::ReportKind::Analysis(AnalysisKind::LedgerInterest(ledger)),
            base.period,
        ),
    };
    let as_of = if period == base.period {
        base.as_of
    } else {
        period.to()
    };
    crate::ReportParams {
        kind,
        period,
        as_of,
        detail: crate::Detail::Condensed,
        columns: crate::ColumnSpec::Single,
        filter: crate::ReportFilter::default(),
        exceptions_only: false,
        ..base.clone()
    }
}
