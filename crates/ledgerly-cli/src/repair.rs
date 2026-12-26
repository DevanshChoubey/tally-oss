//! `ledgerly repair` (round s111): the stored tables of a company built again from its event log
//! (`ledgerly_api::repair_company`). Every difference is printed before anything is changed. When a
//! table may be newer than the log, nothing is done without `--trust-log`; when the log is damaged
//! itself, nothing is done at all.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::Args;
use ledgerly_api::{Listed, RepairOutcome, RepairRequest, VerifyReport, repair_company};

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
    /// Go by the event log also where a table may be newer than it. What the tables say there is
    /// then replaced. Run without it first, and compare what is listed with your papers and
    /// backups.
    #[arg(long)]
    trust_log: bool,
}

const LOOKS_THE_SAME: &str = "A log whose newest entries were cut off looks the same as a table \
     changed from outside: this file cannot tell which happened. Compare each entry listed with \
     your papers and your backups.";

/// Runs `repair`.
pub(crate) fn run(args: &RepairArgs) -> anyhow::Result<ExitCode> {
    ensure_company_file(&args.file)?;
    let creds = credentials();
    let request = RepairRequest {
        path: &args.file,
        secret: creds.vault.as_ref().map(crate::VaultKey::secret),
        user: creds.user.as_ref().map(|(name, pw)| (name.as_str(), pw)),
        folder: args.to.as_deref(),
        trust_log: args.trust_log,
    };
    let done = repair_company(&request, &mut print_differences).with_context(|| {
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
        RepairOutcome::ChoiceNeeded {
            report,
            maybe_newer,
        } => {
            print_problems(&report);
            let names: Vec<&str> = maybe_newer.iter().map(|l| l.what.as_str()).collect();
            eprintln!(
                "ledgerly: not repaired: the tables may be newer than the event log for: {}. The \
                 file was not changed. When you have compared them and the log is right, run the \
                 command again with --trust-log.",
                names.join("; ")
            );
            ExitCode::from(EXIT_CHECK_FAILED)
        }
        RepairOutcome::Repaired(done) => {
            print_problems(&done.found);
            println!("Copy of the file as it was before: {}", done.copy.display());
            println!("SHA-256 of the copy: {}", done.record.copy_sha256);
            println!(
                "That copy still has the fault. It is not a backup: keep it until you have looked \
                 at the repaired company."
            );
            println!(
                "Repaired: the stored tables were built again from the event log. One entry was \
                 added to the log that says so ({} events now), and the file passes its check.",
                done.after.events_checked
            );
            ExitCode::SUCCESS
        }
    })
}

/// Before anything is changed: what differs, and what cannot be told from it.
fn print_differences(differences: &[Listed]) {
    println!("Differences between the event log and the stored tables:");
    for d in differences {
        println!("- {}", d.what);
        println!("    the log says:   {}", d.log);
        println!("    the table says: {}", d.table);
    }
    println!("{LOOKS_THE_SAME}");
}

fn print_problems(report: &VerifyReport) {
    for problem in &report.problems {
        println!("Problem: {}", problem.describe());
    }
}
