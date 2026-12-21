//! `ledgerly export cost-centres`: the Cost Category Summary, one cost centre's break-up or one
//! ledger's break-up for a period, written as CSV or XLSX (round s25). The figures are the
//! report engine's (`ledgerly_reports::cost_centres`), the same report the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::Args;
use ledgerly_api::{Books, ExportFormat, ReportKind, default_report_params};
use ledgerly_core::{CostCentreId, Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date};

/// Arguments of `export cost-centres`.
#[derive(Debug, Args)]
pub(crate) struct CostCentresArgs {
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); balances are as on this day.
    #[arg(long)]
    to: String,
    /// The break-up of this cost centre, by name: its ledgers grouped by ledger group.
    #[arg(long, conflicts_with = "ledger")]
    centre: Option<String>,
    /// The cost category of `--centre`, by name. Needed when centres of that name are in more
    /// than one category (a centre's name is unique only within its category).
    #[arg(long, requires = "centre")]
    category: Option<String>,
    /// The break-up of this ledger, by name: its cost centres in each cost category.
    #[arg(long)]
    ledger: Option<String>,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// The one cost centre named `name`, in `category` when it is given.
///
/// # Errors
/// When there is none, or when centres of that name are in several categories and none is named.
pub(crate) fn centre_named(
    books: &Books,
    name: &str,
    category: Option<&str>,
) -> anyhow::Result<CostCentreId> {
    let named: Vec<_> = books
        .masters
        .cost_centres
        .values()
        .filter(|c| c.name.eq_ignore_ascii_case(name))
        .filter(|c| {
            category.is_none_or(|cat| {
                books
                    .masters
                    .cost_categories
                    .get(&c.category)
                    .is_some_and(|k| k.name.eq_ignore_ascii_case(cat))
            })
        })
        .collect();
    match (named.as_slice(), category) {
        ([centre], _) => Ok(centre.id),
        ([], Some(cat)) => bail!("there is no cost centre named {name} in the category {cat}"),
        ([], None) => bail!("there is no cost centre named {name}"),
        ([_, _, ..], _) => bail!(
            "cost centres named {name} are in {} categories; name one with --category",
            named.len()
        ),
    }
}

/// Runs `export cost-centres`. With neither `--centre` nor `--ledger` it writes the Cost
/// Category Summary.
pub(crate) fn run(args: &CostCentresArgs) -> anyhow::Result<ExitCode> {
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
    let kind = match (&args.centre, &args.ledger) {
        (Some(name), _) => {
            ReportKind::CostCentreBreakup(centre_named(&books, name, args.category.as_deref())?)
        }
        (None, Some(name)) => {
            let ledger = books
                .masters
                .ledgers
                .values()
                .find(|l| l.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| anyhow!("there is no ledger named {name}"))?;
            ReportKind::CostLedgerBreakup(ledger.id)
        }
        (None, None) => ReportKind::CostCategorySummary,
    };
    let mut params = default_report_params(kind, &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    match api
        .export_report(&params, format, &args.out)
        .context("the cost centre report failed")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
