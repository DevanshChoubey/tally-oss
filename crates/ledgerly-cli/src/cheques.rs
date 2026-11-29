//! `ledgerly cheque-range` and `ledgerly export cheque-register` (round s25): the cheque ranges of
//! the bank accounts, kept in the company file, and the Cheque Register written as CSV or XLSX.
//! The register's counts are the report engine's (`ledgerly_reports::cheque_register`), the same
//! report the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::{Api, ChequeRange, ExportFormat, ReportKind, default_report_params};
use ledgerly_core::{LedgerId, Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with cheque ranges.
#[derive(Debug, Subcommand)]
pub(crate) enum ChequeRangeCmd {
    /// List the cheque ranges of every bank account: bank, from, to, name (tab-separated).
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Set a cheque range on a bank account (From Number, To Number, Name of Cheque Book).
    Add {
        /// The company file.
        file: PathBuf,
        /// The bank ledger, by name.
        #[arg(long)]
        bank: String,
        /// The first leaf number.
        #[arg(long)]
        from: u64,
        /// The last leaf number (inclusive).
        #[arg(long)]
        to: u64,
        /// The name of the cheque book.
        #[arg(long, default_value = "")]
        name: String,
    },
    /// Remove the cheque range of a bank account that starts at `--from`.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The bank ledger, by name.
        #[arg(long)]
        bank: String,
        /// The first leaf number of the range.
        #[arg(long)]
        from: u64,
    },
}

/// Arguments of `export cheque-register`.
#[derive(Debug, Args)]
pub(crate) struct ChequeRegisterArgs {
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// The ledger named `name` (case does not matter).
fn ledger_named(api: &Api, name: &str) -> anyhow::Result<(LedgerId, String)> {
    let books = match api.books().context("cannot read the books")? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(anyhow!("{}: {}", u.what, u.reason)),
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.eq_ignore_ascii_case(name))
        .map(|l| (l.id, l.name.clone()))
        .ok_or_else(|| anyhow!("there is no ledger named {name}"))
}

fn finish(out: Outcome<()>) -> ExitCode {
    match out {
        Outcome::Value(()) => ExitCode::SUCCESS,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

/// Runs `cheque-range`.
pub(crate) fn run_range(cmd: &ChequeRangeCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        ChequeRangeCmd::List { file } => {
            let api = open_company(file)?;
            let books = match api.books().context("cannot read the books")? {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => {
                    eprintln!("unsupported: {}: {}", u.what, u.reason);
                    return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
                }
            };
            for r in api
                .cheque_ranges()
                .context("cannot read the cheque ranges")?
            {
                let bank = books
                    .masters
                    .ledgers
                    .get(&r.bank)
                    .map_or_else(|| format!("ledger {}", r.bank.0), |l| l.name.clone());
                println!("{bank}\t{}\t{}\t{}", r.from, r.to, r.name);
            }
            Ok(ExitCode::SUCCESS)
        }
        ChequeRangeCmd::Add {
            file,
            bank,
            from,
            to,
            name,
        } => {
            let mut api = open_company_for_changes(file)?;
            let (id, _) = ledger_named(&api, bank)?;
            let range = ChequeRange::new(id, *from, *to, name).map_err(|e| anyhow!("{e}"))?;
            Ok(finish(
                api.add_cheque_range(range)
                    .context("cannot set the cheque range")?,
            ))
        }
        ChequeRangeCmd::Remove { file, bank, from } => {
            let mut api = open_company_for_changes(file)?;
            let (id, _) = ledger_named(&api, bank)?;
            Ok(finish(
                api.remove_cheque_range(id, *from)
                    .context("cannot remove the cheque range")?,
            ))
        }
    }
}

/// Runs `export cheque-register`.
pub(crate) fn run_register(args: &ChequeRegisterArgs) -> anyhow::Result<ExitCode> {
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
    let mut params = default_report_params(ReportKind::ChequeRegister, &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    Ok(finish(
        api.export_report(&params, format, &args.out)
            .context("the cheque register failed")?,
    ))
}

/// What to do with a bank account's cheque layout.
#[derive(Debug, Subcommand)]
pub(crate) enum ChequeLayoutCmd {
    /// Store a cheque layout (a TOML file of millimetre positions) for a bank account.
    Set {
        /// The company file.
        file: PathBuf,
        /// The bank ledger, by name.
        #[arg(long)]
        bank: String,
        /// The layout file.
        #[arg(long)]
        layout: PathBuf,
    },
    /// Clear the cheque layout of a bank account.
    Clear {
        /// The company file.
        file: PathBuf,
        /// The bank ledger, by name.
        #[arg(long)]
        bank: String,
    },
}

/// Arguments of `print-cheque`.
#[derive(Debug, Args)]
pub(crate) struct PrintChequeArgs {
    /// The company file.
    file: PathBuf,
    /// The voucher that pays the cheque, by its number.
    #[arg(long)]
    voucher: String,
    /// A layout file to print on instead of the one stored for the bank account.
    #[arg(long)]
    layout: Option<PathBuf>,
    /// The PDF to write. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// Runs `cheque-layout`.
pub(crate) fn run_layout(cmd: &ChequeLayoutCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        ChequeLayoutCmd::Set { file, bank, layout } => {
            let text = std::fs::read_to_string(layout)
                .with_context(|| format!("cannot read the layout {}", layout.display()))?;
            let mut api = open_company_for_changes(file)?;
            let (id, _) = ledger_named(&api, bank)?;
            Ok(finish(
                api.set_cheque_layout(id, Some(&text))
                    .context("cannot store the cheque layout")?,
            ))
        }
        ChequeLayoutCmd::Clear { file, bank } => {
            let mut api = open_company_for_changes(file)?;
            let (id, _) = ledger_named(&api, bank)?;
            Ok(finish(
                api.set_cheque_layout(id, None)
                    .context("cannot clear the cheque layout")?,
            ))
        }
    }
}

/// Runs `print-cheque`.
pub(crate) fn run_print(args: &PrintChequeArgs) -> anyhow::Result<ExitCode> {
    let layout = match &args.layout {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("cannot read the layout {}", path.display()))?;
            Some(ledgerly_api::ChequeLayout::from_toml(&text).map_err(|e| anyhow!("{e}"))?)
        }
        None => None,
    };
    let api = open_company(&args.file)?;
    let books = match api.books().context("cannot read the books")? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let named: Vec<_> = books
        .vouchers
        .values()
        .filter(|v| v.number.as_deref() == Some(args.voucher.as_str()))
        .collect();
    let id = match named.as_slice() {
        [v] => v.id,
        [] => return Err(anyhow!("there is no voucher numbered {}", args.voucher)),
        [_, _, ..] => {
            return Err(anyhow!(
                "{} vouchers are numbered {}; the number does not name one",
                named.len(),
                args.voucher
            ));
        }
    };
    match api
        .print_cheque(id, layout.as_ref())
        .context("cannot print the cheque")?
    {
        Outcome::Value(doc) => {
            crate::write_atomic(&args.out, &doc.pdf)?;
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
