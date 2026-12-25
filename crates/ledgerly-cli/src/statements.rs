//! `ledgerly export trial-balance`, `balance-sheet`, `profit-and-loss`, `day-book`,
//! `ledger-vouchers` and `outstandings` (round s110): the main statements written as CSV or XLSX.
//! The figures are the report engine's, the same reports the screens show; this module only picks
//! the report, the period and the ledger.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::Args;
use ledgerly_api::{
    Api, Books, ColumnSpec, Detail, ExportFormat, ReportKind, ReportLayout, default_report_params,
};
use ledgerly_core::{LedgerId, Outcome, Period};

use crate::{EXIT_COULD_NOT_RUN, finish_working, open_company, parse_date};

/// The company, the period and the file every statement needs.
#[derive(Debug, Args)]
pub(crate) struct ListArgs {
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); balances are as on this day.
    #[arg(long)]
    to: String,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// Arguments of the statements that list groups.
#[derive(Debug, Args)]
pub(crate) struct StatementArgs {
    #[command(flatten)]
    pub(crate) list: ListArgs,
    /// The primary groups alone, without the groups and ledgers under them.
    #[arg(long)]
    condensed: bool,
}

impl StatementArgs {
    pub(crate) fn detail(&self) -> Detail {
        if self.condensed {
            Detail::Condensed
        } else {
            Detail::Detailed
        }
    }
}

/// Arguments of `export ledger-vouchers`.
#[derive(Debug, Args)]
pub(crate) struct LedgerArgs {
    #[command(flatten)]
    list: ListArgs,
    /// The ledger, by name.
    #[arg(long)]
    ledger: String,
}

/// Arguments of `export outstandings`.
#[derive(Debug, Args)]
pub(crate) struct OutstandingArgs {
    #[command(flatten)]
    list: ListArgs,
    /// The bills payable to suppliers, in place of the bills receivable from customers.
    #[arg(long)]
    payables: bool,
    /// One line for each party, without its bills.
    #[arg(long)]
    condensed: bool,
    /// Age the bills from their bill date, in place of the due date.
    #[arg(long)]
    by_bill_date: bool,
}

/// The one of `all` named `name`: the exact name first, then a name that differs only in case.
///
/// # Errors
/// When there is none, or when several differ from `name` only in case; `what` is what they are.
pub(crate) fn one_named<'a, Id: Copy>(
    what: &str,
    name: &str,
    all: impl Iterator<Item = (Id, &'a str)>,
) -> anyhow::Result<Id> {
    let alike: Vec<(Id, &str)> = all.filter(|(_, n)| n.eq_ignore_ascii_case(name)).collect();
    if let Some((id, _)) = alike.iter().find(|(_, n)| *n == name) {
        return Ok(*id);
    }
    match alike.as_slice() {
        [(id, _)] => Ok(*id),
        [] => bail!("there is no {what} named {name}"),
        [(_, a), (_, b), ..] => bail!(
            "{name} could be the {what} {a} or {b}; give the name with its capital and small letters"
        ),
    }
}

/// The ledger named `name`.
///
/// # Errors
/// As [`one_named`].
pub(crate) fn ledger_named(books: &Books, name: &str) -> anyhow::Result<LedgerId> {
    let ledgers = books.masters.ledgers.values();
    one_named("ledger", name, ledgers.map(|l| (l.id, l.name.as_str())))
}

/// Runs the export of the statement `kind`.
pub(crate) fn run(args: &ListArgs, kind: ReportKind, detail: Detail) -> anyhow::Result<ExitCode> {
    write(args, detail, ColumnSpec::Single, |_| Ok(kind))
}

/// Runs `export ledger-vouchers`.
pub(crate) fn run_ledger(args: &LedgerArgs) -> anyhow::Result<ExitCode> {
    write(&args.list, Detail::Detailed, ColumnSpec::Single, |books| {
        Ok(ReportKind::LedgerVouchers(ledger_named(
            books,
            &args.ledger,
        )?))
    })
}

/// Runs `export outstandings`.
pub(crate) fn run_outstandings(args: &OutstandingArgs) -> anyhow::Result<ExitCode> {
    let detail = if args.condensed {
        Detail::Condensed
    } else {
        Detail::Detailed
    };
    let receivable = !args.payables;
    let columns = if args.by_bill_date {
        ColumnSpec::Layout(ReportLayout::AgeByBillDate)
    } else {
        ColumnSpec::Single
    };
    write(&args.list, detail, columns, |_| {
        Ok(ReportKind::Outstanding { receivable })
    })
}

fn write(
    args: &ListArgs,
    detail: Detail,
    columns: ColumnSpec,
    kind: impl FnOnce(&Books) -> anyhow::Result<ReportKind>,
) -> anyhow::Result<ExitCode> {
    let period = Period::new(
        parse_date("--from", &args.from)?,
        parse_date("--to", &args.to)?,
    )
    .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
    let format = ExportFormat::from_path(&args.out)
        .filter(|f| matches!(f, ExportFormat::Csv | ExportFormat::Xlsx))
        .ok_or_else(|| anyhow!("--out must name a .csv or .xlsx file"))?;
    let api: Api = open_company(&args.file)?;
    let books = match api.books().context("cannot read the books")? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    let mut params = default_report_params(kind(&books)?, &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    params.detail = detail;
    params.columns = columns;
    match api
        .export_report_naming_gaps(&params, format, &args.out)
        .context("the statement failed")?
    {
        Outcome::Value(gaps) => {
            let gaps: Vec<String> = gaps
                .iter()
                .map(|u| format!("unsupported: {}: {}", u.what, u.reason))
                .collect();
            Ok(finish_working(&gaps))
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
