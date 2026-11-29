//! `ledgerly export forex` and `ledgerly forex-adjust` (round s26): the Unadjusted Forex
//! Gain/Loss statement, one ledger's forex statement, its vouchers with the foreign-currency
//! amounts, and the receivables or payables in a foreign currency, as CSV or XLSX; and the journal
//! that moves the forex gain or loss to the forex gain/loss ledger. The figures are the report
//! engine's (`ledgerly_reports::forex`), the same report the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::Args;
use ledgerly_api::{
    Api, Books, Command, ExportFormat, ForexReport, ReportKind, default_report_params,
};
use ledgerly_core::{LedgerId, Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// Arguments of `export forex`.
#[derive(Debug, Args)]
pub(crate) struct ForexArgs {
    /// The company file.
    file: PathBuf,
    /// The day the gain or loss is worked out on (YYYY-MM-DD), at that day's Standard Rate.
    #[arg(long)]
    as_of: String,
    /// One ledger's forex statement, by name; with `--vouchers`, its vouchers with the
    /// foreign-currency amount and rate of each.
    #[arg(long, conflicts_with_all = ["receivables", "payables"])]
    ledger: Option<String>,
    /// With `--ledger`: the ledger's vouchers from `--from` to `--as-of`.
    #[arg(long, requires = "ledger")]
    vouchers: bool,
    /// With `--vouchers`: the first day of the period (YYYY-MM-DD); the books' beginning when
    /// left out.
    #[arg(long, requires = "vouchers")]
    from: Option<String>,
    /// The receivables in a foreign currency, bill by bill.
    #[arg(long, conflicts_with = "payables")]
    receivables: bool,
    /// The payables in a foreign currency, bill by bill.
    #[arg(long)]
    payables: bool,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// Arguments of `forex-adjust`.
#[derive(Debug, Args)]
pub(crate) struct ForexAdjustArgs {
    /// The company file.
    file: PathBuf,
    /// The day of the journal (YYYY-MM-DD); the gain or loss is worked out at that day's
    /// Standard Rate.
    #[arg(long)]
    as_of: String,
    /// The forex gain/loss ledger, by name, that takes the total.
    #[arg(long)]
    forex_ledger: String,
}

fn books_of(api: &Api) -> anyhow::Result<Result<Books, ExitCode>> {
    Ok(match api.books().context("cannot read the books")? {
        Outcome::Value(books) => Ok(books),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Err(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    })
}

fn ledger_named(books: &Books, name: &str) -> anyhow::Result<LedgerId> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.eq_ignore_ascii_case(name))
        .map(|l| l.id)
        .ok_or_else(|| anyhow!("there is no ledger named {name}"))
}

/// Runs `export forex`. With no `--ledger`, `--receivables` or `--payables` it writes the
/// Unadjusted Forex Gain/Loss statement.
pub(crate) fn run(args: &ForexArgs) -> anyhow::Result<ExitCode> {
    let as_of = parse_date("--as-of", &args.as_of)?;
    let format = ExportFormat::from_path(&args.out)
        .ok_or_else(|| anyhow!("--out must name a .csv or .xlsx file"))?;
    let api = open_company(&args.file)?;
    let books = match books_of(&api)? {
        Ok(books) => books,
        Err(code) => return Ok(code),
    };
    let report = match (&args.ledger, args.receivables, args.payables) {
        (Some(name), _, _) => {
            let ledger = ledger_named(&books, name)?;
            if args.vouchers {
                ForexReport::LedgerVouchers(ledger)
            } else {
                ForexReport::Ledger(ledger)
            }
        }
        (None, true, _) => ForexReport::Outstanding { receivable: true },
        (None, false, true) => ForexReport::Outstanding { receivable: false },
        (None, false, false) => ForexReport::Unadjusted,
    };
    let mut params = default_report_params(ReportKind::Forex(report), &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    let from = match &args.from {
        Some(text) => parse_date("--from", text)?,
        None => params.period.from(),
    };
    params.period = Period::new(from, as_of)
        .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --as-of"))?;
    params.as_of = as_of;
    match api
        .export_report(&params, format, &args.out)
        .context("the forex report failed")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// Runs `forex-adjust`: drafts the adjustment journal and posts it, or says there is nothing to
/// adjust.
pub(crate) fn run_adjust(args: &ForexAdjustArgs) -> anyhow::Result<ExitCode> {
    let as_of = parse_date("--as-of", &args.as_of)?;
    let mut api = open_company_for_changes(&args.file)?;
    let books = match books_of(&api)? {
        Ok(books) => books,
        Err(code) => return Ok(code),
    };
    let forex_ledger = ledger_named(&books, &args.forex_ledger)?;
    let draft = match api
        .forex_adjustment_draft(as_of, forex_ledger)
        .context("cannot draft the forex adjustment")?
    {
        Outcome::Value(Some(draft)) => draft,
        Outcome::Value(None) => {
            println!("nothing to adjust: no ledger has a forex gain or loss on {as_of}");
            return Ok(ExitCode::SUCCESS);
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    match api
        .execute(Command::PostVoucher(draft))
        .context("the forex adjustment journal was not posted")?
    {
        Outcome::Value(result) => {
            let Some(posted) = result.posted else {
                bail!("the forex adjustment journal was not posted");
            };
            println!(
                "posted the forex adjustment journal {} dated {}",
                posted.number.as_deref().unwrap_or("(unnumbered)"),
                posted.date
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
