//! `ledgerly export stock` (round s27): the stock summary, the godown summary and the batch
//! summary written as CSV or XLSX. The figures are the report engine's
//! (`ledgerly_reports::stock_summary`), the same reports the screens show; this module only picks
//! the report and the period.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, ValueEnum};
use ledgerly_api::{Detail, ExportFormat, ReportKind, default_report_params};
use ledgerly_core::{Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date};

/// Which stock report to write.
#[derive(Debug, Clone, Copy, ValueEnum)]
#[expect(
    clippy::enum_variant_names,
    reason = "the variants are the command line's values, which are the reports' own names"
)]
pub(crate) enum StockReport {
    /// Stock Summary: each item's opening, inwards, outwards and closing quantity and value.
    StockSummary,
    /// Godown Summary: each godown with the items held in it.
    GodownSummary,
    /// Batch Summary: each item kept in batches with its batches under it.
    BatchSummary,
}

impl StockReport {
    fn kind(self) -> ReportKind {
        match self {
            StockReport::StockSummary => ReportKind::StockSummary,
            StockReport::GodownSummary => ReportKind::GodownSummary,
            StockReport::BatchSummary => ReportKind::BatchSummary,
        }
    }
}

/// Arguments of `export stock`.
#[derive(Debug, Args)]
pub(crate) struct StockReportArgs {
    /// The report.
    report: StockReport,
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); closing balances are as on this day.
    #[arg(long)]
    to: String,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// Runs `export stock`.
pub(crate) fn run(args: &StockReportArgs) -> anyhow::Result<ExitCode> {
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
    let mut params = default_report_params(args.report.kind(), &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    params.detail = Detail::Detailed;
    match api
        .export_report(&params, format, &args.out)
        .context("the stock report failed")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
