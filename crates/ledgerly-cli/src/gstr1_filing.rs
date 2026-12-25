//! `ledgerly gstr1-filed ...` and `ledgerly export gstr1-amendments` (round s110): the record that
//! a GSTR-1 was filed, and the amendment tables worked out from it.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::security::{Action, ReportFacility};
use ledgerly_core::{Gstin, Outcome, Period, Unsupported};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date, write_atomic};

/// The `gstr1-filed` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum FiledCmd {
    /// List the returns recorded as filed.
    List(CompanyArgs),
    /// Record that a return was filed, with its documents and rows as the books give them now.
    /// Record it on the day it is filed (after a GSTR-1A, if there was one), oldest return first.
    Record(RecordArgs),
    /// Take back the last return recorded. The audit log keeps the record.
    Withdraw(WithdrawArgs),
    /// Record the day the annual return of a year was filed: from then on details of that year can
    /// no longer be corrected.
    AnnualReturn(AnnualArgs),
}

/// The company and registration.
#[derive(Debug, Args)]
pub(crate) struct CompanyArgs {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
}

/// A return period.
#[derive(Debug, Args)]
struct PeriodArgs {
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD).
    #[arg(long)]
    to: String,
}

/// Whether the amendment tables were in the return.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum AmendmentsWere {
    /// They were filed in this return as `export gstr1-amendments` lists them.
    Filed,
    /// They were not; they stay for a later return.
    LeftOut,
}

/// Arguments of `gstr1-filed record`.
#[derive(Debug, Args)]
pub(crate) struct RecordArgs {
    #[command(flatten)]
    company: CompanyArgs,
    #[command(flatten)]
    period: PeriodArgs,
    /// The day the return was filed (YYYY-MM-DD).
    #[arg(long)]
    on: String,
    /// Whether the amendments of earlier periods were filed in it. Needed when there are any.
    #[arg(long, value_enum)]
    amendments: Option<AmendmentsWere>,
}

/// Arguments of `gstr1-filed withdraw`.
#[derive(Debug, Args)]
pub(crate) struct WithdrawArgs {
    #[command(flatten)]
    company: CompanyArgs,
    #[command(flatten)]
    period: PeriodArgs,
}

/// Arguments of `gstr1-filed annual-return`.
#[derive(Debug, Args)]
pub(crate) struct AnnualArgs {
    #[command(flatten)]
    company: CompanyArgs,
    /// The financial year, by the year it starts in (2025 for 2025-26).
    #[arg(long)]
    year: i32,
    /// The day it was filed (YYYY-MM-DD).
    #[arg(
        long,
        required_unless_present = "withdraw",
        conflicts_with = "withdraw"
    )]
    on: Option<String>,
    /// Take the record back.
    #[arg(long)]
    withdraw: bool,
}

/// Arguments of `export gstr1-amendments`.
#[derive(Debug, Args)]
pub(crate) struct AmendmentsArgs {
    #[command(flatten)]
    company: CompanyArgs,
    #[command(flatten)]
    period: PeriodArgs,
    /// The day the return will be filed (YYYY-MM-DD): the time limit is tested on it.
    #[arg(long)]
    on: String,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Arguments of `export gstr1a`.
#[derive(Debug, Args)]
pub(crate) struct Gstr1aArgs {
    #[command(flatten)]
    company: CompanyArgs,
    #[command(flatten)]
    period: PeriodArgs,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

impl CompanyArgs {
    fn gstin(&self) -> anyhow::Result<Gstin> {
        Gstin::parse(&self.gstin)
            .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))
    }
}

impl PeriodArgs {
    fn parse(&self) -> anyhow::Result<Period> {
        Period::new(
            parse_date("--from", &self.from)?,
            parse_date("--to", &self.to)?,
        )
        .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))
    }
}

fn refuse(u: &Unsupported) -> ExitCode {
    eprintln!("unsupported: {}: {}", u.what, u.reason);
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

/// Runs a `gstr1-filed` command.
pub(crate) fn run(cmd: &FiledCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        FiledCmd::List(args) => list(args),
        FiledCmd::Record(args) => record(args),
        FiledCmd::Withdraw(args) => {
            let (gstin, period) = (args.company.gstin()?, args.period.parse()?);
            let mut api = open_company_for_changes(&args.company.file)?;
            match api
                .withdraw_gstr1_filed(&gstin, period)
                .context("the record was not withdrawn")?
            {
                Outcome::Value(()) => {
                    println!("withdrawn: GSTR-1 of {} to {}", period.from(), period.to());
                    Ok(ExitCode::SUCCESS)
                }
                Outcome::Unsupported(u) => Ok(refuse(&u)),
            }
        }
        FiledCmd::AnnualReturn(args) => {
            let gstin = args.company.gstin()?;
            let on = args
                .on
                .as_deref()
                .map(|d| parse_date("--on", d))
                .transpose()?;
            let mut api = open_company_for_changes(&args.company.file)?;
            match api
                .record_annual_return_filed(&gstin, args.year, on)
                .context("the annual return was not recorded")?
            {
                Outcome::Value(()) => {
                    match on {
                        Some(day) => println!("recorded: annual return filed on {day}"),
                        None => println!("withdrawn: the annual return is not recorded as filed"),
                    }
                    Ok(ExitCode::SUCCESS)
                }
                Outcome::Unsupported(u) => Ok(refuse(&u)),
            }
        }
    }
}

fn list(args: &CompanyArgs) -> anyhow::Result<ExitCode> {
    let gstin = args.gstin()?;
    let api = open_company(&args.file)?;
    let filed = api
        .gstr1_filed(&gstin)
        .context("the filed returns could not be read")?;
    println!("from\tto\tfiled_on\trecorded_on\tdocuments\tamendments");
    for f in &filed {
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            f.period.from(),
            f.period.to(),
            f.filed_on,
            f.recorded_on,
            f.tables.documents.len(),
            f.amendments
                .documents
                .len()
                .saturating_add(f.amendments.rows.len())
                .saturating_add(f.amendments.late.len())
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn record(args: &RecordArgs) -> anyhow::Result<ExitCode> {
    let (gstin, period) = (args.company.gstin()?, args.period.parse()?);
    let on = parse_date("--on", &args.on)?;
    let with = args.amendments.map(|a| match a {
        AmendmentsWere::Filed => true,
        AmendmentsWere::LeftOut => false,
    });
    let mut api = open_company_for_changes(&args.company.file)?;
    match api
        .record_gstr1_filed(&gstin, period, on, with)
        .context("the return was not recorded")?
    {
        Outcome::Value(f) => {
            println!(
                "recorded: GSTR-1 of {} to {} filed on {on}, {} documents",
                period.from(),
                period.to(),
                f.tables.documents.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(refuse(&u)),
    }
}

/// What the GSTR-3B of `period` has from earlier returns recorded as filed (round s111).
pub(crate) fn earlier_lines(
    api: &ledgerly_api::Api,
    gstin: &Gstin,
    period: Period,
) -> anyhow::Result<Vec<String>> {
    let e = api
        .earlier_returns(gstin, period)
        .context("the earlier returns could not be compared")?;
    let mut lines = Vec::new();
    if e.entries > 0 {
        lines.push(format!(
            "table 3.1 has the change from {} corrections of earlier returns (export gstr1-amendments lists them)",
            e.entries
        ));
    }
    if e.paid_there > 0 {
        lines.push(format!(
            "{} corrections of earlier returns are not added: the books had them when the GSTR-3B of their own month was recorded as filed",
            e.paid_there
        ));
    }
    if e.left_out > 0 {
        let why = e.first_left_out.unwrap_or_default().replace('\n', " ");
        lines.push(format!(
            "{} differences from earlier returns are not in these figures; the first: {why}",
            e.left_out
        ));
    }
    Ok(lines)
}

/// Runs `export gstr1a`.
pub(crate) fn export_gstr1a(args: &Gstr1aArgs) -> anyhow::Result<ExitCode> {
    let (gstin, period) = (args.company.gstin()?, args.period.parse()?);
    let api = open_company(&args.company.file)?;
    api.allow_report(ReportFacility::GstReports, Action::Print)?;
    let tables = api
        .gstr1a_tables(&gstin, period)
        .context("the GSTR-1A working failed")?;
    write_tables(&tables, args.out.as_ref())
}

/// Writes the amendment tables as text, or says why there are none.
fn write_tables(
    tables: &Outcome<ledgerly_api::AmendmentTables>,
    out: Option<&PathBuf>,
) -> anyhow::Result<ExitCode> {
    match tables {
        Outcome::Value(t) => {
            let text = ledgerly_api::gstr1_amendments_text(t)?;
            match out {
                Some(path) => write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(refuse(u)),
    }
}

/// Runs `export gstr1-amendments`.
pub(crate) fn export(args: &AmendmentsArgs) -> anyhow::Result<ExitCode> {
    let (gstin, period) = (args.company.gstin()?, args.period.parse()?);
    let on = parse_date("--on", &args.on)?;
    let api = open_company(&args.company.file)?;
    api.allow_report(ReportFacility::GstReports, Action::Print)?;
    let tables = api
        .gstr1_amendments(&gstin, period, on)
        .context("the amendment working failed")?;
    write_tables(&tables, args.out.as_ref())
}
