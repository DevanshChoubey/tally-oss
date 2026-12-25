//! Dispatch of the analysis reports of round s26 ([`ledgerly_reports::analysis`]).
//!
//! Ratio Analysis divides figures of the Balance Sheet as of the report date and of the Profit &
//! Loss A/c for the period, so it runs both statements here, with the stock valued as those
//! statements value it, and hands them to the engine. The Funds Flow reads the Balance Sheet of
//! every date [`ledgerly_reports::funds_flow::sheet_dates`] names, and its summary the Profit &
//! Loss A/c of the period too; the Cash Flow reads the postings alone.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Outcome};
use ledgerly_model::Books;
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::budget_columns::{base_params, budget_columns, budget_of};
use ledgerly_reports::budgets::budget_variance;
use ledgerly_reports::cash_flow::{cash_flow, cash_flow_summary};
use ledgerly_reports::cash_flow_projection::cash_flow_projection;
use ledgerly_reports::credit_limits::credit_limits;
use ledgerly_reports::funds_flow::{self, funds_flow, funds_flow_summary, sheet_dates};
use ledgerly_reports::in_currency;
use ledgerly_reports::interest::{interest_receivable_payable, ledger_interest_report};
use ledgerly_reports::msme::dues::msme_dues;
use ledgerly_reports::msme::interest::msme_interest;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::ratios::{ratio_analysis, refused};
use ledgerly_reports::{ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};

use crate::ApiError;
use crate::facade::Api;
use crate::report::{opening_valuations, valuations_at};

/// Runs the analysis report `kind` with `p`.
///
/// # Errors
/// [`ApiError::Report`] when an engine rejects the parameters or a sum overflows.
pub(crate) fn run(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    kind: &AnalysisKind,
) -> Result<Outcome<Report>, ApiError> {
    match kind {
        AnalysisKind::RatioAnalysis => ratios(books, p),
        AnalysisKind::CashFlow => Ok(cash_flow(books, p)?),
        AnalysisKind::CashFlowSummary => Ok(cash_flow_summary(books, p)?),
        AnalysisKind::CashFlowProjection { cash, overdue } => {
            Ok(cash_flow_projection(books, p, *cash, *overdue)?)
        }
        AnalysisKind::FundsFlow => funds(books, p, false),
        AnalysisKind::FundsFlowSummary => funds(books, p, true),
        AnalysisKind::CreditLimits => Ok(credit_limits(books, p, &api.counts_post_dated()?)?),
        AnalysisKind::Interest => Ok(interest_receivable_payable(
            books,
            p,
            &api.interest_terms()?,
        )?),
        AnalysisKind::LedgerInterest(_) => {
            Ok(ledger_interest_report(books, p, &api.interest_terms()?)?)
        }
        AnalysisKind::InCurrency(..) => {
            let Some(base) = in_currency::base_params(p) else {
                return Ok(Outcome::unsupported(
                    "statement in a foreign currency",
                    "the report is not one",
                ));
            };
            match crate::report::run(api, books, &base)? {
                Outcome::Value(base) => Ok(in_currency::in_currency(books, p, &base)?),
                Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
            }
        }
        AnalysisKind::CashBankBook => {
            Ok(ledgerly_reports::cash_bank_book::cash_bank_book(books, p)?)
        }
        AnalysisKind::BudgetVariance(name) => variance(api, books, p, name),
        AnalysisKind::TrialBalanceBudget(name) | AnalysisKind::GroupSummaryBudget(_, name) => {
            with_budget_columns(api, books, p, name)
        }
        AnalysisKind::MsmeDues => Ok(msme_dues(books, p, &api.msme_suppliers()?)?),
        AnalysisKind::MsmeYearEnd => crate::msme::year_end(api, books, p),
        AnalysisKind::MsmePaidLater => crate::msme::paid_later(api, books, p),
        AnalysisKind::MsmeInterest => {
            let (facts, rates) = (api.msme_suppliers()?, api.msme_bank_rates()?);
            Ok(msme_interest(books, p, &facts, &rates)?)
        }
        AnalysisKind::Schedule3BalanceSheet => crate::schedule3::balance_sheet(api, books, p),
        AnalysisKind::Schedule3ProfitAndLoss => crate::schedule3::profit_and_loss(api, books, p),
    }
}

/// The Trial Balance or a Group Summary with the columns of the stored budget `name` (case does
/// not matter); `Unsupported` when no budget has that name, or the base report is unsupported.
fn with_budget_columns(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    name: &str,
) -> Result<Outcome<Report>, ApiError> {
    let budgets = crate::budgets::budgets_in(&api.journal()?)?;
    let Some(budget) = budgets.iter().find(|b| b.name.eq_ignore_ascii_case(name)) else {
        return Ok(Outcome::unsupported(
            "budget columns",
            format!("there is no budget named {name}"),
        ));
    };
    // Refused before the base report runs, so that the refusal names the budget columns.
    if let Some(refused) = ledgerly_reports::budgets::refused(p) {
        return Ok(refused);
    }
    // The engine checks the report names its budget; the stored name may differ in case.
    let kind = match budget_of(&p.kind) {
        Some((Some(group), _)) => AnalysisKind::GroupSummaryBudget(group, budget.name.clone()),
        Some((None, _)) | None => AnalysisKind::TrialBalanceBudget(budget.name.clone()),
    };
    let params = ReportParams {
        kind: ReportKind::Analysis(kind),
        ..p.clone()
    };
    let Some(base_p) = base_params(&params) else {
        return Ok(Outcome::unsupported(
            "budget columns",
            "the report has no budget columns",
        ));
    };
    match crate::report::run(api, books, &base_p)? {
        Outcome::Value(base) => Ok(budget_columns(books, &params, budget, &base)?),
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
    }
}

/// The Budget Variance of the stored budget `name` (case does not matter); `Unsupported` when
/// no budget has that name.
fn variance(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    name: &str,
) -> Result<Outcome<Report>, ApiError> {
    let budgets = crate::budgets::budgets_in(&api.journal()?)?;
    let Some(budget) = budgets.iter().find(|b| b.name.eq_ignore_ascii_case(name)) else {
        return Ok(Outcome::unsupported(
            "budget variance",
            format!("there is no budget named {name}"),
        ));
    };
    // The engine checks the report names its budget; the stored name may differ in case.
    let params = ReportParams {
        kind: ReportKind::Analysis(AnalysisKind::BudgetVariance(budget.name.clone())),
        ..p.clone()
    };
    Ok(budget_variance(books, &params, budget)?)
}

/// The parameters of a statement an analysis report reads: the same period, date and scenario,
/// one column, unfiltered.
pub(crate) fn statement(p: &ReportParams, kind: ReportKind, detail: Detail) -> ReportParams {
    ReportParams {
        kind,
        detail,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
        ..p.clone()
    }
}

/// The Profit & Loss A/c of `p`'s period, its stock valued as that statement values it.
fn period_profit_loss(books: &Books, p: &ReportParams) -> Result<Outcome<Report>, ApiError> {
    let pl_params = statement(p, ReportKind::ProfitAndLoss, Detail::Condensed);
    let opening = opening_valuations(books, p.period.from());
    let closing = valuations_at(books, p.period.to());
    Ok(profit_loss(books, &pl_params, &opening, &closing)?)
}

/// The Funds Flow (`summary` false) or its summary, from the balance sheets it reads.
fn funds(books: &Books, p: &ReportParams, summary: bool) -> Result<Outcome<Report>, ApiError> {
    // Refused before the statements run, so that the refusal names the funds flow.
    if let Some(refused) = funds_flow::refused(p) {
        return Ok(refused);
    }
    let mut sheets: BTreeMap<Date, Outcome<Report>> = BTreeMap::new();
    for on in sheet_dates(books, p)? {
        let bs_params = ReportParams {
            as_of: on,
            ..statement(p, ReportKind::BalanceSheet, Detail::Condensed)
        };
        let bs = balance_sheet(books, &bs_params, &valuations_at(books, on))?;
        sheets.insert(on, bs);
    }
    if summary {
        let pl = period_profit_loss(books, p)?;
        Ok(funds_flow_summary(books, p, &sheets, &pl)?)
    } else {
        Ok(funds_flow(books, p, &sheets)?)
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
    let pl = period_profit_loss(books, p)?;
    Ok(ratio_analysis(books, p, &bs, &pl)?)
}
