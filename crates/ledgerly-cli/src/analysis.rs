//! `ledgerly export analysis` (round s26): the analysis reports written as CSV or XLSX. The figures
//! are the report engine's (`ledgerly_reports::analysis`), the same reports the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, ValueEnum};
use ledgerly_api::{AnalysisKind, ExportFormat, ReportKind, default_report_params};
use ledgerly_core::{Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date};

/// Which analysis report to write.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum AnalysisReport {
    /// Ratio Analysis: the principal groups and the principal ratios for the period, balances as
    /// on its last day.
    RatioAnalysis,
    /// Cash Flow: the inflow, outflow and nett flow of cash and bank for each month.
    CashFlow,
    /// Cash Flow Summary: the period's cash in and out by group.
    CashFlowSummary,
    /// Funds Flow: the working capital before and after each month and its movement.
    FundsFlow,
    /// Funds Flow Summary: the period's sources and applications of funds.
    FundsFlowSummary,
    /// MSME Supplier Dues: the bills of micro and small suppliers with the last day to pay under
    /// MSMED Act s.15, when they were paid, the days late, and what is unpaid on the last day.
    MsmeDues,
    /// MSME Year-end Disallowance: what a closed financial year may not deduct because it was not
    /// paid to a micro or small supplier in time. The period must be the whole year.
    MsmeYearEnd,
    /// MSME Interest on Late Payment: the compound interest of MSMED Act s.16 for the whole months
    /// a micro or small supplier was paid late, at three times the bank rates entered with
    /// `ledgerly msme bank-rate`.
    MsmeInterest,
    /// MSME Deductions on Payment: what an earlier year could not deduct and this financial year
    /// can, because it was paid in it. The period must be the whole year.
    MsmePaidLater,
    /// Parties Over Credit Limit: the parties past their credit limit, or with overdue bills
    /// where that is checked, on the last day.
    CreditLimits,
}

impl AnalysisReport {
    fn kind(self) -> AnalysisKind {
        match self {
            AnalysisReport::RatioAnalysis => AnalysisKind::RatioAnalysis,
            AnalysisReport::CashFlow => AnalysisKind::CashFlow,
            AnalysisReport::CashFlowSummary => AnalysisKind::CashFlowSummary,
            AnalysisReport::FundsFlow => AnalysisKind::FundsFlow,
            AnalysisReport::FundsFlowSummary => AnalysisKind::FundsFlowSummary,
            AnalysisReport::MsmeDues => AnalysisKind::MsmeDues,
            AnalysisReport::MsmeYearEnd => AnalysisKind::MsmeYearEnd,
            AnalysisReport::MsmeInterest => AnalysisKind::MsmeInterest,
            AnalysisReport::MsmePaidLater => AnalysisKind::MsmePaidLater,
            AnalysisReport::CreditLimits => AnalysisKind::CreditLimits,
        }
    }
}

/// Arguments of `export analysis`.
#[derive(Debug, Args)]
pub(crate) struct AnalysisArgs {
    /// The report.
    report: AnalysisReport,
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); balances are as on this day.
    #[arg(long)]
    to: String,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// Runs `export analysis`.
pub(crate) fn run(args: &AnalysisArgs) -> anyhow::Result<ExitCode> {
    let period = Period::new(
        parse_date("--from", &args.from)?,
        parse_date("--to", &args.to)?,
    )
    .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
    let format = ExportFormat::from_path(&args.out)
        .ok_or_else(|| anyhow!("--out must name a .csv or .xlsx file"))?;
    let api = open_company(&args.file)?;
    let books = match api.books().context("cannot read the books")? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let mut params = default_report_params(ReportKind::Analysis(args.report.kind()), &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    match api
        .export_report(&params, format, &args.out)
        .context("the analysis report failed")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
