//! `ledgerly gst-type ...`: the type of a GST registration (regular or composition) and its
//! changes from a day (round s110). `show` only reads; `change` and `remove` write one audited
//! change of the company's record. What the engine refuses is an error line with its reason.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{registration_change_duty, registration_type_word as word};
use ledgerly_core::{Gstin, Outcome};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// The `gst-type` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum GstTypeCmd {
    /// Show each registration's type, one line per GSTIN and first day: GSTIN, day, type.
    Show {
        /// The company file.
        file: PathBuf,
    },
    /// Record that a registration is of another type from a day. A change to composition is on
    /// 1 April. Record it before entering the vouchers of that day and after.
    Change(ChangeArgs),
    /// Remove the last change recorded, while no sale, purchase or note rests on it.
    Remove(RemoveArgs),
}

/// A registration type, as `--to` names it.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum TypeFlag {
    /// Regular.
    Regular,
    /// Composition (CGST Act s.10).
    Composition,
}

/// Arguments of `gst-type change`.
#[derive(Debug, Args)]
pub(crate) struct ChangeArgs {
    /// The company file.
    file: PathBuf,
    /// The GSTIN of the registration.
    #[arg(long)]
    gstin: String,
    /// The first day of the new type (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// The new type.
    #[arg(long, value_enum)]
    to: TypeFlag,
}

/// Arguments of `gst-type remove`.
#[derive(Debug, Args)]
pub(crate) struct RemoveArgs {
    /// The company file.
    file: PathBuf,
    /// The GSTIN of the registration.
    #[arg(long)]
    gstin: String,
    /// The first day of the change to remove (YYYY-MM-DD).
    #[arg(long)]
    from: String,
}

fn gstin(text: &str) -> anyhow::Result<Gstin> {
    Gstin::parse(text)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))
}

/// Runs a `gst-type` command.
pub(crate) fn run(cmd: &GstTypeCmd) -> anyhow::Result<ExitCode> {
    let done = match cmd {
        GstTypeCmd::Show { file } => open_company(file)?
            .books()
            .context("the books could not be read")?
            .map(|books| {
                for r in &books.company.registrations {
                    println!("{}\t{}\t{}", r.gstin, r.effective_from, word(r.composition));
                    for c in &r.type_changes {
                        println!("{}\t{}\t{}", r.gstin, c.from, word(c.composition));
                    }
                }
            }),
        GstTypeCmd::Change(args) => {
            let composition = match args.to {
                TypeFlag::Regular => false,
                TypeFlag::Composition => true,
            };
            let from = parse_date("--from", &args.from)?;
            let gstin = gstin(&args.gstin)?;
            open_company_for_changes(&args.file)?
                .record_registration_change(&gstin, from, composition)
                .context("the change could not be saved")?
                .map(|()| {
                    println!("{gstin}\t{from}\t{}", word(composition));
                    eprintln!("{}", registration_change_duty(composition));
                })
        }
        GstTypeCmd::Remove(args) => {
            let from = parse_date("--from", &args.from)?;
            open_company_for_changes(&args.file)?
                .remove_registration_change(&gstin(&args.gstin)?, from)
                .context("the change could not be removed")?
        }
    };
    match done {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
