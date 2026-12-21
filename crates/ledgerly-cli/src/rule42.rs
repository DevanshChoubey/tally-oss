//! `ledgerly export rule42`: the Rule 42 working of a tax period, or of the financial year with
//! `--year`, as tab-separated text (round s95): step, tax head, amount in rupees. The figures are
//! the engine's ([`ledgerly_api::Api::rule42_month`], [`ledgerly_api::Api::rule42_year`]), the
//! same as the Rule 42 screen shows. A working the engine cannot give is an error line, never a
//! figure. Not a filing format.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::Args;
use ledgerly_api::{rule42_month_text, rule42_year_text};
use ledgerly_core::{FinancialYear, Gstin, Outcome, Period};

/// Arguments of `export rule42`.
#[derive(Debug, Args)]
pub(crate) struct Rule42Args {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
    /// First day of the tax period (YYYY-MM-DD); with `--year`, any day of the financial year.
    #[arg(long)]
    from: String,
    /// Last day of the tax period (YYYY-MM-DD); not needed with `--year`.
    #[arg(long, required_unless_present = "year")]
    to: Option<String>,
    /// Work out Rule 42(2) for the financial year that holds `--from`, not one period.
    #[arg(long)]
    year: bool,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Runs `export rule42`.
pub(crate) fn run(args: &Rule42Args) -> anyhow::Result<ExitCode> {
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let from = crate::parse_date("--from", &args.from)?;
    let api = crate::open_company(&args.file)?;
    api.allow_report(
        ledgerly_api::security::ReportFacility::GstReports,
        ledgerly_api::security::Action::Print,
    )?;
    let outcome = if args.year {
        let fy = FinancialYear::containing(from)
            .map_err(|e| anyhow!("--from is outside the supported calendar ({e})"))?;
        api.rule42_year(&gstin, fy)
            .context("the Rule 42 working failed")?
            .map(|y| rule42_year_text(&y))
    } else {
        let Some(to) = args.to.as_deref() else {
            return Err(anyhow!("--to is needed unless --year is given"));
        };
        let period = Period::new(from, crate::parse_date("--to", to)?)
            .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
        api.rule42_month(&gstin, period)
            .context("the Rule 42 working failed")?
            .map(|m| rule42_month_text(&m))
    };
    match outcome {
        Outcome::Value(text) => {
            match &args.out {
                Some(path) => crate::write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(crate::EXIT_COULD_NOT_RUN))
        }
    }
}
