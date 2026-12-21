//! `ledgerly gst-facts ...`: what the company records about its GST returns (round s110): the day
//! the annual return of a year was furnished, which can end the time to take input credit
//! (CGST Act s.16(4)) and to reduce tax by a credit note (s.34(2)) before 30 November, and whether
//! the company pays tax as an e-commerce operator under s.9(5).

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_core::{FinancialYear, Gstin, Outcome};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// The `gst-facts` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum GstFactsCmd {
    /// Show what is recorded for a GSTIN.
    Show(Target),
    /// Record the day the annual return (GSTR-9) of a financial year was furnished, or remove it.
    AnnualReturn(AnnualReturnArgs),
    /// Say whether the company is an e-commerce operator that pays tax under section 9(5).
    Operator(OperatorArgs),
}

/// The registration a command is about.
#[derive(Debug, Args)]
pub(crate) struct Target {
    /// The company file.
    file: PathBuf,
    /// The GSTIN of the registration.
    #[arg(long)]
    gstin: String,
}

/// Arguments of `gst-facts annual-return`.
#[derive(Debug, Args)]
pub(crate) struct AnnualReturnArgs {
    #[command(flatten)]
    target: Target,
    /// The calendar year the financial year starts in (2025 for 2025-26).
    #[arg(long)]
    year: i32,
    /// The day the annual return was furnished (YYYY-MM-DD).
    #[arg(long, required_unless_present = "remove")]
    furnished_on: Option<String>,
    /// Remove the day recorded for the year.
    #[arg(long, conflicts_with = "furnished_on")]
    remove: bool,
}

/// Arguments of `gst-facts operator`.
#[derive(Debug, Args)]
pub(crate) struct OperatorArgs {
    #[command(flatten)]
    target: Target,
    /// Whether the company pays tax as an operator under section 9(5).
    #[arg(long, value_enum)]
    pays: Answer,
}

/// Yes or no.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Answer {
    /// It does.
    Yes,
    /// It does not.
    No,
}

fn gstin(target: &Target) -> anyhow::Result<Gstin> {
    Gstin::parse(&target.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))
}

fn finish(outcome: &Outcome<()>) -> ExitCode {
    match outcome {
        Outcome::Value(()) => {
            println!("Recorded.");
            ExitCode::SUCCESS
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

/// Runs one `gst-facts` subcommand.
pub(crate) fn run(cmd: &GstFactsCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        GstFactsCmd::Show(target) => {
            let gstin = gstin(target)?;
            let api = open_company(&target.file)?;
            let returns = api.annual_returns(&gstin)?;
            if returns.is_empty() {
                println!("annual return\tnone recorded");
            }
            for (year, day) in returns {
                let year = FinancialYear::april(year)
                    .map_err(|e| anyhow!("a stored year is not a financial year ({e})"))?;
                println!("annual return\t{}\tfurnished {day}", year.label());
            }
            let operator = match api.pays_as_operator(&gstin)? {
                Some(true) => "yes",
                Some(false) => "no",
                None => "not recorded",
            };
            println!("pays tax as an operator under section 9(5)\t{operator}");
            Ok(ExitCode::SUCCESS)
        }
        GstFactsCmd::AnnualReturn(args) => {
            let gstin = gstin(&args.target)?;
            let year = FinancialYear::april(args.year)
                .map_err(|e| anyhow!("--year is not a financial year ({e})"))?;
            // `clap` lets a call through only with a day or with `--remove`.
            let day = args
                .furnished_on
                .as_deref()
                .map(|d| parse_date("--furnished-on", d))
                .transpose()?;
            let mut api = open_company_for_changes(&args.target.file)?;
            let outcome = api
                .set_annual_return(&gstin, year, day)
                .context("the annual return was not recorded")?;
            Ok(finish(&outcome))
        }
        GstFactsCmd::Operator(args) => {
            let gstin = gstin(&args.target)?;
            let mut api = open_company_for_changes(&args.target.file)?;
            let pays = match args.pays {
                Answer::Yes => true,
                Answer::No => false,
            };
            let outcome = api
                .set_pays_as_operator(&gstin, Some(pays))
                .context("the answer was not recorded")?;
            Ok(finish(&outcome))
        }
    }
}
