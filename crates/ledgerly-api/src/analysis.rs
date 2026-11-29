//! Dispatch of the analysis reports of round s26 ([`ledgerly_reports::analysis`]).
//!
//! Ratio Analysis divides figures of the Balance Sheet as of the report date and of the Profit &
//! Loss A/c for the period, so it runs both statements here, with the stock valued as those
//! statements value it, and hands them to the engine.

use ledgerly_core::Outcome;
use ledgerly_model::Books;
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::ratios::{ratio_analysis, refused};
use ledgerly_reports::{ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};

use crate::ApiError;
use crate::report::{opening_valuations, valuations_at};

/// Runs the analysis report `kind` with `p`.
///
/// # Errors
/// [`ApiError::Report`] when an engine rejects the parameters or a sum overflows.
pub(crate) fn run(
    books: &Books,
    p: &ReportParams,
    kind: &AnalysisKind,
) -> Result<Outcome<Report>, ApiError> {
    match kind {
        AnalysisKind::RatioAnalysis => ratios(books, p),
    }
}

/// The parameters of a statement an analysis report reads: the same period, date and scenario,
/// one column, unfiltered.
fn statement(p: &ReportParams, kind: ReportKind, detail: Detail) -> ReportParams {
    ReportParams {
        kind,
        detail,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
        ..p.clone()
    }
}

fn ratios(books: &Books, p: &ReportParams) -> Result<Outcome<Report>, ApiError> {
    // Refused before the statements run, so that the refusal names the ratio report.
    if let Some(refused) = refused(p) {
        return Ok(refused);
    }
    // Detailed, so that the sub-groups (Cash-in-Hand, Bank Accounts, Sundry Debtors) have rows.
    let bs_params = statement(p, ReportKind::BalanceSheet, Detail::Detailed);
    let bs = balance_sheet(books, &bs_params, &valuations_at(books, p.as_of))?;
    let pl_params = statement(p, ReportKind::ProfitAndLoss, Detail::Condensed);
    let opening = opening_valuations(books, p.period.from());
    let closing = valuations_at(books, p.period.to());
    let pl = profit_loss(books, &pl_params, &opening, &closing)?;
    Ok(ratio_analysis(books, p, &bs, &pl)?)
}
