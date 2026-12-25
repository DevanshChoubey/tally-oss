//! `ledgerly gstin` (round s110): the GSTINs of a company, a second one added, and the vouchers
//! entered before it recorded as belonging to one of them.
//!
//! Each registration is a distinct person (CGST Act s.25(4),
//! <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), so every GST
//! voucher of a company with several belongs to one. Which one a voucher saved earlier belongs to
//! is the user's to say: nothing here works it out.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::Api;
use ledgerly_core::{Gstin, Outcome, Period};
use ledgerly_model::Address;

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with the company's GSTINs.
#[derive(Debug, Subcommand)]
pub(crate) enum GstinCmd {
    /// Print each GSTIN of the company, tab-separated: GSTIN, State, in force from, and regular or
    /// composition; then its address when one was entered for it with `add` or `address`.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Add a GSTIN to the company. The first one is entered with the company's details.
    Add {
        /// The company file.
        file: PathBuf,
        /// The GSTIN; its first two digits are the State.
        #[arg(long)]
        gstin: String,
        /// The day it took effect (YYYY-MM-DD).
        #[arg(long)]
        from: String,
        /// A composition registration (CGST Act s.10).
        #[arg(long)]
        composition: bool,
        /// The address, which can also be entered later.
        #[command(flatten)]
        address: AddressArgs,
    },
    /// Keep the address of a GSTIN after the first, which its invoices, delivery challans,
    /// e-invoices and e-way bills show. The first GSTIN uses the company's own address.
    Address {
        /// The company file.
        file: PathBuf,
        /// The GSTIN.
        #[arg(long)]
        gstin: String,
        /// The address.
        #[command(flatten)]
        address: AddressArgs,
        /// Take away the address kept.
        #[arg(long, conflicts_with_all = ["address", "pincode"])]
        clear: bool,
    },
    /// Take a GSTIN added by mistake off the company. Refused for the first one, and when a
    /// voucher, a filed return, a GSTR-2B file or another record names it.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The GSTIN.
        #[arg(long)]
        gstin: String,
    },
    /// Print how many vouchers in a date range carry GST and do not say which GSTIN they belong
    /// to. The returns refuse a company with several GSTINs until none is left.
    Unrecorded(Range),
    /// Record a GSTIN on every voucher in a date range that carries GST and does not say which it
    /// belongs to. One that names another GSTIN is left as it is. All or nothing. Then prints each
    /// voucher of the dates under that GSTIN whose tax is not what its State gives.
    Record {
        /// The vouchers.
        #[command(flatten)]
        range: Range,
        /// The company's GSTIN they belong to.
        #[arg(long)]
        gstin: String,
    },
}

/// The address of a GSTIN's principal place of business.
#[derive(Debug, Args)]
pub(crate) struct AddressArgs {
    /// A line of the address; give it once for each line, the town last.
    #[arg(long)]
    address: Vec<String>,
    /// The PIN code.
    #[arg(long)]
    pincode: Option<String>,
}

impl AddressArgs {
    /// The address given; the engine checks it and gives it the GSTIN's State.
    fn read(&self) -> Address {
        Address {
            lines: self.address.clone(),
            pincode: self.pincode.clone(),
            ..Address::default()
        }
    }
}

/// The vouchers of a company file in a date range.
#[derive(Debug, Args)]
pub(crate) struct Range {
    /// The company file.
    file: PathBuf,
    /// The first day (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// The last day (YYYY-MM-DD).
    #[arg(long)]
    to: String,
}

/// Runs `gstin`.
pub(crate) fn run(cmd: &GstinCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        GstinCmd::List { file } => list(file),
        GstinCmd::Add {
            file,
            gstin,
            from,
            composition,
            address,
        } => {
            let gstin = parse_gstin(gstin)?;
            let from = parse_date("--from", from)?;
            let mut api = open_company_for_changes(file)?;
            let done = api.add_gst_registration_at(&gstin, from, *composition, &address.read())?;
            Ok(changed("added", &gstin, done))
        }
        GstinCmd::Address {
            file,
            gstin,
            address,
            clear,
        } => {
            let gstin = parse_gstin(gstin)?;
            if !clear && address.address.iter().all(|l| l.trim().is_empty()) {
                return Err(anyhow!("give each line with --address, or --clear"));
            }
            let mut api = open_company_for_changes(file)?;
            let done = api.set_registration_address(&gstin, &address.read())?;
            Ok(changed("address", &gstin, done))
        }
        GstinCmd::Remove { file, gstin } => {
            let gstin = parse_gstin(gstin)?;
            let mut api = open_company_for_changes(file)?;
            let done = api.remove_gst_registration(&gstin)?;
            Ok(changed("removed", &gstin, done))
        }
        GstinCmd::Unrecorded(range) => {
            let (from, to) = range.dates()?;
            let api = open_company(&range.file)?;
            Ok(counted(
                "unrecorded",
                api.vouchers_without_registration(from, to)?,
            ))
        }
        GstinCmd::Record { range, gstin } => {
            let (from, to) = range.dates()?;
            let gstin = parse_gstin(gstin)?;
            let mut api = open_company_for_changes(&range.file)?;
            let recorded = api.record_registration_between(&gstin, from, to)?;
            if matches!(recorded, Outcome::Unsupported(_)) {
                return Ok(counted("recorded", recorded));
            }
            let wrong = match api.vouchers_taxed_otherwise(&gstin, from, to)? {
                Outcome::Value(wrong) => wrong,
                Outcome::Unsupported(u) => vec![u.reason],
            };
            let done = counted("recorded", recorded);
            for line in wrong {
                println!("tax\t{line}");
            }
            Ok(done)
        }
    }
}

/// `gstin list`.
fn list(file: &Path) -> anyhow::Result<ExitCode> {
    let books = match open_company(file)?
        .books()
        .context("cannot read the books")?
    {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(refuse(&u.what, &u.reason)),
    };
    for r in &books.company.registrations {
        let address = r.address.as_ref().map_or_else(String::new, |a| {
            let parts: Vec<&str> = a
                .lines
                .iter()
                .chain(a.pincode.as_ref())
                .map(String::as_str)
                .collect();
            format!("\t{}", parts.join(", "))
        });
        println!(
            "{}\t{}\t{}\t{}{address}",
            r.gstin,
            r.state.name(),
            r.effective_from,
            if r.latest_composition() {
                "composition"
            } else {
                "regular"
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

impl Range {
    fn dates(&self) -> anyhow::Result<(ledgerly_core::Date, ledgerly_core::Date)> {
        let from = parse_date("--from", &self.from)?;
        let to = parse_date("--to", &self.to)?;
        if from > to {
            return Err(anyhow!("--from is after --to"));
        }
        Ok((from, to))
    }
}

/// The GSTIN `text`, as typed after `--gstin`.
pub(crate) fn parse_gstin(text: &str) -> anyhow::Result<Gstin> {
    Gstin::parse(text.trim()).with_context(|| format!("--gstin: '{text}' is not a GSTIN"))
}

/// Prints what was done with `gstin`, or why not.
fn changed(word: &str, gstin: &Gstin, done: Outcome<()>) -> ExitCode {
    match done {
        Outcome::Value(()) => {
            println!("{word}\t{gstin}");
            ExitCode::SUCCESS
        }
        Outcome::Unsupported(u) => refuse(&u.what, &u.reason),
    }
}

fn counted(word: &str, count: Outcome<usize>) -> ExitCode {
    match count {
        Outcome::Value(n) => {
            println!("{word}\t{n}");
            ExitCode::SUCCESS
        }
        Outcome::Unsupported(u) => refuse(&u.what, &u.reason),
    }
}

pub(crate) fn refuse(what: &str, reason: &str) -> ExitCode {
    eprintln!("unsupported: {what}: {reason}");
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

/// What the return for `period` says of the stock journals it does not check, or why that cannot
/// be said.
pub(crate) fn unchecked(api: &Api, period: Period) -> anyhow::Result<Option<String>> {
    Ok(match api.unchecked_stock_journals(period)? {
        Outcome::Value(line) => line,
        Outcome::Unsupported(u) => Some(u.reason),
    })
}
