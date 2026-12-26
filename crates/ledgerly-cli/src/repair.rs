//! `ledgerly repair` (round s111): the stored tables of a company built again from its event log
//! (`ledgerly_api::repair_company`). The log is the truth; when it is damaged itself, nothing is
//! done.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::Args;
use ledgerly_api::{RepairOutcome, VerifyReport, repair_company};

use crate::{EXIT_CHECK_FAILED, credentials, ensure_company_file};

/// Arguments of `repair`.
#[derive(Debug, Args)]
pub(crate) struct RepairArgs {
    /// The company file.
    file: PathBuf,
    /// Write the copy taken before the repair into this folder instead of the company's backup
    /// folder.
    #[arg(long)]
    to: Option<PathBuf>,
}

/// Runs `repair`.
pub(crate) fn run(args: &RepairArgs) -> anyhow::Result<ExitCode> {
    ensure_company_file(&args.file)?;
    let creds = credentials();
    let done = repair_company(
        &args.file,
        creds.vault.as_ref().map(crate::VaultKey::secret),
        creds.user.as_ref().map(|(name, pw)| (name.as_str(), pw)),
        args.to.as_deref(),
    )
    .with_context(|| {
        format!(
            "{} was not repaired and its contents are unchanged",
            args.file.display()
        )
    })?;
    Ok(match done {
        RepairOutcome::Sound(report) => {
            println!(
                "Nothing to repair: the stored tables agree with the event log ({} events). \
                 Nothing was changed.",
                report.events_checked
            );
            ExitCode::SUCCESS
        }
        RepairOutcome::Refused { report, reason } => {
            print_problems(&report);
            eprintln!(
                "ledgerly: not repaired: {reason}. The file was not changed. Keep it, and restore \
                 the newest backup that passes `ledgerly verify`."
            );
            ExitCode::from(EXIT_CHECK_FAILED)
        }
        RepairOutcome::Repaired(done) => {
            print_problems(&done.found);
            println!("Copy of the file as it was before: {}", done.copy.display());
            println!(
                "That copy still has the fault. It is not a backup: keep it until you have looked \
                 at the repaired company."
            );
            println!(
                "Repaired: the stored tables were built again from the event log ({} events), and \
                 the file passes its check.",
                done.after.events_checked
            );
            ExitCode::SUCCESS
        }
    })
}

fn print_problems(report: &VerifyReport) {
    for problem in &report.problems {
        println!("Problem: {}", problem.describe());
    }
}
