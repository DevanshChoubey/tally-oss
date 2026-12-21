//! `ledgerly voucher` (round s29, UX review F-08, F-10 and F-23): what the screens show around a
//! save, from the command line.
//!
//! * `voucher show`: the voucher's type, number and day book amount, and whether Cancel and
//!   Delete are open (`Api::saved_voucher`).
//! * `voucher cancel` and `voucher delete`: Tally's two routes for a voucher saved by mistake.
//!   Cancel keeps the number ("the voucher number gets retained",
//!   <https://help.tallysolutions.com/tally-prime/accounting-financial-reports/day-book-tally/>,
//!   read 2026-12-01); there is no undo.
//! * `voucher check`: a voucher written as JSON, totalled and checked as a save would check it
//!   (`Api::save_check`), with nothing written. Exit 0 when it can be saved, 1 when it is refused.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::{Api, Command, SaveVerdict, VoucherAction};
use ledgerly_core::{DrCr, Outcome, Paise, VoucherId};
use ledgerly_model::Voucher;

use crate::{EXIT_CHECK_FAILED, EXIT_COULD_NOT_RUN, open_company, open_company_for_changes};

/// What to do with a voucher.
#[derive(Debug, Subcommand)]
pub(crate) enum VoucherCmd {
    /// Print the voucher's type, number and amount, and whether it can be cancelled or deleted
    /// (tab-separated, one fact per line).
    Show(Which),
    /// Cancel the voucher: it keeps its number and loses its amounts.
    Cancel(Which),
    /// Delete the voucher. Sales-side vouchers are never deleted; cancel them. When a later
    /// voucher cannot change number, the deletion is refused unless `--keep-numbers` is given.
    Delete {
        /// The voucher.
        #[command(flatten)]
        which: Which,
        /// Leave the later vouchers' numbers as they are; the deleted number stays unused.
        #[arg(long)]
        keep_numbers: bool,
    },
    /// Total a voucher written as JSON and say whether it could be saved now. Nothing is written.
    Check {
        /// The company file.
        file: PathBuf,
        /// The voucher, as JSON.
        #[arg(long)]
        json: PathBuf,
    },
}

/// One voucher of a company file, by id or by type and number.
#[derive(Debug, Args)]
pub(crate) struct Which {
    /// The company file.
    pub(crate) file: PathBuf,
    /// The voucher's id.
    #[arg(long, conflicts_with_all = ["voucher_type", "number"])]
    id: Option<u64>,
    /// The voucher type's name, with `--number`.
    #[arg(long = "type", requires = "number")]
    voucher_type: Option<String>,
    /// The voucher number, with `--type`.
    #[arg(long, requires = "voucher_type")]
    number: Option<String>,
}

/// Runs `voucher`.
pub(crate) fn run(cmd: &VoucherCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        VoucherCmd::Show(which) => {
            let api = open_company(&which.file)?;
            let id = find(&api, which)?;
            show(&api, id)
        }
        VoucherCmd::Cancel(which) => change(which, Command::CancelVoucher, "cancelled"),
        VoucherCmd::Delete {
            which,
            keep_numbers: true,
        } => change(which, Command::DeleteVoucherKeepingNumbers, "deleted"),
        VoucherCmd::Delete {
            which,
            keep_numbers: false,
        } => change(which, Command::DeleteVoucher, "deleted"),
        VoucherCmd::Check { file, json } => {
            let api = open_company(file)?;
            let text = std::fs::read_to_string(json)
                .with_context(|| format!("cannot read {}", json.display()))?;
            let voucher: Voucher = serde_json::from_str(&text)
                .with_context(|| format!("{} is not a voucher", json.display()))?;
            check(&api, &voucher)
        }
    }
}

/// The id of the voucher `which` names.
pub(crate) fn find(api: &Api, which: &Which) -> anyhow::Result<VoucherId> {
    let books = match api.books().context("cannot read the books")? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(anyhow!("{}: {}", u.what, u.reason)),
    };
    match (which.id, &which.voucher_type, &which.number) {
        (Some(id), _, _) => {
            let id = VoucherId(id);
            if books.vouchers.contains_key(&id) {
                Ok(id)
            } else {
                Err(anyhow!("there is no voucher {}", id.0))
            }
        }
        (None, Some(type_name), Some(number)) => {
            let type_id = books
                .masters
                .voucher_types
                .values()
                .find(|t| t.name.eq_ignore_ascii_case(type_name.trim()))
                .map(|t| t.id)
                .ok_or_else(|| anyhow!("there is no voucher type named {type_name}"))?;
            let mut found = books
                .vouchers
                .values()
                .filter(|v| v.type_id == type_id && v.number.as_deref() == Some(number.trim()));
            match (found.next(), found.next()) {
                (Some(v), None) => Ok(v.id),
                (None, _) => Err(anyhow!("there is no {type_name} voucher numbered {number}")),
                (Some(_), Some(_)) => Err(anyhow!(
                    "more than one {type_name} voucher is numbered {number} (one per numbering period); give --id"
                )),
            }
        }
        (None, None | Some(_), None) | (None, None, Some(_)) => {
            Err(anyhow!("give --id, or --type with --number"))
        }
    }
}

/// Prints what the notice after a save shows.
fn show(api: &Api, id: VoucherId) -> anyhow::Result<ExitCode> {
    let saved = match api.saved_voucher(id).context("cannot read the voucher")? {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    println!("id\t{}", saved.id.0);
    println!("type\t{}", saved.type_name);
    println!("number\t{}", saved.number.as_deref().unwrap_or("none"));
    match &saved.amount {
        Outcome::Value(p) => println!("amount\t{}", rupees(*p)),
        Outcome::Unsupported(u) => println!("amount\tnot computed: {}", u.reason),
    }
    println!("cancel\t{}", action(&saved.cancel));
    println!("delete\t{}", action(&saved.delete));
    Ok(ExitCode::SUCCESS)
}

/// Runs a cancel or a delete of the voucher `which` names.
fn change(
    which: &Which,
    command: fn(VoucherId) -> Command,
    done: &str,
) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&which.file)?;
    let id = find(&api, which)?;
    let saved = match api.saved_voucher(id).context("cannot read the voucher")? {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    match api.execute(command(id)).context("the engine refused")? {
        Outcome::Value(_) => {
            println!(
                "{} {} {}",
                done,
                saved.type_name,
                saved.number.as_deref().unwrap_or("(no number)")
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// Prints the totals and the verdict of `voucher`.
fn check(api: &Api, voucher: &Voucher) -> anyhow::Result<ExitCode> {
    let check = api
        .save_check(voucher)
        .context("cannot check the voucher")?;
    println!("debit\t{}", rupees(check.totals.debit));
    println!("credit\t{}", rupees(check.totals.credit));
    match check.totals.difference {
        None => println!("difference\t0.00"),
        Some(d) => {
            let side = match d.side {
                DrCr::Dr => "Dr",
                DrCr::Cr => "Cr",
            };
            println!("difference\t{} {side}", rupees(d.amount));
        }
    }
    Ok(match check.verdict {
        SaveVerdict::Saveable => {
            println!("saveable");
            ExitCode::SUCCESS
        }
        SaveVerdict::Refused(reason) => {
            println!("refused\t{reason}");
            ExitCode::from(EXIT_CHECK_FAILED)
        }
        SaveVerdict::Unsupported(u) => {
            println!("unsupported\t{}: {}", u.what, u.reason);
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    })
}

fn action(a: &VoucherAction) -> String {
    match a {
        VoucherAction::Allowed => "open".to_owned(),
        VoucherAction::Refused(reason) => format!("refused: {reason}"),
    }
}

fn rupees(p: Paise) -> String {
    format!("{:.2}", p.to_rupees())
}
