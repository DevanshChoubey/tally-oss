//! The analysis reports of round s26, behind one [`crate::ReportKind::Analysis`] variant so that the
//! shared `ReportKind` grows by one arm: ratio analysis ([`crate::ratios`]) first, the others
//! added here as they are built.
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
}

impl AnalysisKind {
    /// The report's title as the engine gives it.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self {
            AnalysisKind::RatioAnalysis => crate::ratios::TITLE,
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

/// The parameters of the report `drill` names, run over the same period, date and scenario as
/// `base`. The Balance Sheet and the Profit & Loss A/c open condensed, in one column, unfiltered:
/// the only form they compute.
#[must_use]
pub fn drill_params(drill: AnalysisDrill, base: &crate::ReportParams) -> crate::ReportParams {
    let kind = match drill {
        AnalysisDrill::BalanceSheet => crate::ReportKind::BalanceSheet,
        AnalysisDrill::ProfitAndLoss => crate::ReportKind::ProfitAndLoss,
    };
    crate::ReportParams {
        kind,
        detail: crate::Detail::Condensed,
        columns: crate::ColumnSpec::Single,
        filter: crate::ReportFilter::default(),
        exceptions_only: false,
        ..base.clone()
    }
}
