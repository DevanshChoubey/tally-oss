//! `ledgerly cancellation ...`: the cancellations of a GST registration and the orders that
//! revoked them (s166), and the time limit of input credit they give under CGST Act s.16(6).

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, Subcommand};
use ledgerly_api::{Api, RegistrationCancellation};
use ledgerly_core::{Gstin, Outcome, Unsupported};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// The `cancellation` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum CancellationCmd {
    /// List the cancellations recorded for a GSTIN.
    List(Target),
    /// Record a cancellation, or replace the one ordered on the same day (to add its revocation).
    Record(RecordArgs),
    /// Remove a cancellation recorded by mistake.
    Remove(RemoveArgs),
    /// The last day the input credit of a document can be taken (CGST Act s.16(4) to (6)).
    CreditLimit(CreditLimitArgs),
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

/// Arguments of `cancellation record`.
#[derive(Debug, Args)]
pub(crate) struct RecordArgs {
    #[command(flatten)]
    target: Target,
    /// The date of the cancellation order (YYYY-MM-DD).
    #[arg(long)]
    ordered_on: String,
    /// The day the cancellation takes effect, as the order states it (YYYY-MM-DD).
    #[arg(long)]
    effective_from: String,
    /// The date of the order revoking the cancellation (YYYY-MM-DD), if there is one.
    #[arg(long)]
    revoked_on: Option<String>,
}

/// Arguments of `cancellation remove`.
#[derive(Debug, Args)]
pub(crate) struct RemoveArgs {
    #[command(flatten)]
    target: Target,
    /// The date of the cancellation order (YYYY-MM-DD).
    #[arg(long)]
    ordered_on: String,
}

/// Arguments of `cancellation credit-limit`.
#[derive(Debug, Args)]
pub(crate) struct CreditLimitArgs {
    #[command(flatten)]
    target: Target,
    /// The date of the invoice or debit note (YYYY-MM-DD); for a debit note before 1 January 2021,
    /// the date of its invoice.
    #[arg(long)]
    document: String,
    /// The day the annual return of the document's financial year was furnished (YYYY-MM-DD);
    /// without it, the day recorded in the company file is used.
    #[arg(long)]
    annual_return: Option<String>,
}

fn gstin(target: &Target) -> anyhow::Result<Gstin> {
    Gstin::parse(&target.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))
}

fn refused(u: &Unsupported) -> ExitCode {
    eprintln!("unsupported: {}: {}", u.what, u.reason);
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

/// Runs one `cancellation` subcommand.
pub(crate) fn run(cmd: &CancellationCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        CancellationCmd::List(target) => {
            let api = open_company(&target.file)?;
            let history = api.registration_cancellations(&gstin(target)?)?;
            if history.is_empty() {
                println!("No cancellation is recorded.");
            }
            for c in history {
                let revoked = c
                    .revoked_on
                    .map_or_else(|| "not revoked".to_owned(), |d| format!("revoked {d}"));
                println!(
                    "ordered {}\teffective {}\t{revoked}",
                    c.ordered_on, c.effective_from
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        CancellationCmd::Record(args) => {
            let new = RegistrationCancellation {
                ordered_on: parse_date("--ordered-on", &args.ordered_on)?,
                effective_from: parse_date("--effective-from", &args.effective_from)?,
                revoked_on: args
                    .revoked_on
                    .as_deref()
                    .map(|d| parse_date("--revoked-on", d))
                    .transpose()?,
            };
            let gstin = gstin(&args.target)?;
            let mut api = open_company_for_changes(&args.target.file)?;
            let mut history = api.registration_cancellations(&gstin)?;
            history.retain(|c| c.ordered_on != new.ordered_on);
            history.push(new);
            save(&mut api, &gstin, &history, "Recorded.")
        }
        CancellationCmd::Remove(args) => {
            let day = parse_date("--ordered-on", &args.ordered_on)?;
            let gstin = gstin(&args.target)?;
            let mut api = open_company_for_changes(&args.target.file)?;
            let mut history = api.registration_cancellations(&gstin)?;
            let before = history.len();
            history.retain(|c| c.ordered_on != day);
            if history.len() == before {
                bail!("no cancellation ordered on {day} is recorded");
            }
            save(&mut api, &gstin, &history, "Removed.")
        }
        CancellationCmd::CreditLimit(args) => credit_limit(args),
    }
}

fn save(
    api: &mut Api,
    gstin: &Gstin,
    history: &[RegistrationCancellation],
    done: &str,
) -> anyhow::Result<ExitCode> {
    match api
        .set_registration_cancellations(gstin, history)
        .context("the cancellations were not saved")?
    {
        Outcome::Value(()) => {
            println!("{done}");
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(refused(&u)),
    }
}

fn credit_limit(args: &CreditLimitArgs) -> anyhow::Result<ExitCode> {
    let document = parse_date("--document", &args.document)?;
    let annual_return = args
        .annual_return
        .as_deref()
        .map(|d| parse_date("--annual-return", d))
        .transpose()?;
    let api = open_company(&args.target.file)?;
    let limit = match api.input_credit_limit(&gstin(&args.target)?, document, annual_return)? {
        Outcome::Value(limit) => limit,
        Outcome::Unsupported(u) => return Ok(refused(&u)),
    };
    println!("In any return, until\t{}", limit.ordinary);
    if annual_return.is_none() {
        println!(
            "(an annual return recorded for the year is counted; one furnished and not recorded can end the time earlier)"
        );
    }
    match limit.after_revocation {
        Outcome::Value(None) => Ok(ExitCode::SUCCESS),
        Outcome::Value(Some(more)) => {
            println!(
                "In a return for the period {} to {}, until\t{}",
                more.period_from, more.period_to, more.until
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(refused(&u)),
    }
}
