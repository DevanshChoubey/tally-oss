//! `ledgerly` command line (card W2): import from TallyPrime, check against its masters file,
//! verify the audit chain, back up and restore (S23), export a GST return, rebuild check, and the
//! golden conformance cases with the ratchet.
//!
//! Exit codes: `0` when the command ran and its check passed; `1` when a check failed (a broken
//! audit chain, projections that differ from the rebuild, a ratchet violation); `2` when the
//! command could not run (bad arguments, a missing file, a store or import error, or input this
//! build does not compute yet). A figure is printed only when the engine computed it.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line prints its results and its errors"
)]

mod analysis;
mod budgets;
mod cancellation;
mod cheques;
mod cmp08;
mod cost_centres;
mod cost_class;
mod create_company;
mod edoc;
mod forex;
mod godowns;
mod gst_facts;
mod gst_type;
mod gstins;
mod gstr1_filing;
mod interest;
mod msme;
mod paid_from;
mod party_docs;
mod payroll;
mod post;
mod printing;
mod rcm;
mod repair;
mod rule42;
mod schedule3;
mod statements;
mod stock;
mod stock_note;
mod stock_reports;
mod tds;
mod vouchers;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use ledgerly_api::security::{Action, ReportFacility};
use ledgerly_api::{
    AnalysisKind, Api, ApiError, BackupKind, Detail, RebuildOutcome, ReportKind,
    print_integrity_certificate, restore_backup, verify_file,
};
use ledgerly_conformance::runner::{CaseStatus, check_ratchet, run_all};
use ledgerly_core::{Date, Gstin, Outcome, Period};
use ledgerly_store::StoreError;

/// Exit code of a check that ran and failed.
const EXIT_CHECK_FAILED: u8 = 1;
/// Exit code of a command that could not run.
const EXIT_COULD_NOT_RUN: u8 = 2;
/// Exit code of an export that was written with parts of it not worked out, or an import that left
/// vouchers out.
const EXIT_PARTLY_DONE: u8 = 3;

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "ledgerly",
    version,
    about = "Ledgerly command line: import, verify, export, conformance.",
    after_help = "Exit codes: 0 passed, 1 a check failed, 2 the command could not run, 3 export gstr3b, export cmp08, export gstr9 or the export of a statement (trial-balance, balance-sheet, profit-and-loss, day-book, ledger-vouchers, outstandings, and the schedule3 statements) wrote the file but parts of it are not worked out (each is a # line of it and is repeated on standard error; for gstr9, only the parts this year's books hold back, not the rows no books can give)."
)]
struct Cli {
    /// Sign in to a company with security control as this user; the password is read from
    /// standard input (`--password-stdin`), never from the command line.
    #[arg(long, global = true, value_name = "NAME")]
    user: Option<String>,
    /// Read the user's password (for `--user`) as one line of standard input.
    #[arg(long, global = true)]
    password_stdin: bool,
    /// Read the vault password of an encrypted company file as one line of standard input; with
    /// `--password-stdin` too, it is the first line.
    #[arg(long, global = true)]
    vault_password_stdin: bool,
    /// Read the recovery key of an encrypted company file as one line of standard input, in place
    /// of the vault password (not both); with `--password-stdin` too, it is the first line.
    #[arg(long, global = true)]
    recovery_key_stdin: bool,
    /// The command to run.
    #[command(subcommand)]
    command: Cmd,
}

/// How a company file is opened: the vault password of an encrypted file, and the user to sign
/// in as with that user's password (round s32). Read once, before the command runs.
#[derive(Default)]
struct Credentials {
    vault: Option<VaultKey>,
    user: Option<(String, ledgerly_api::Password)>,
}

/// What opens an encrypted company file or backup: its vault password or its recovery key.
enum VaultKey {
    Password(String),
    RecoveryKey(String),
}

impl VaultKey {
    fn secret(&self) -> ledgerly_api::VaultSecret<'_> {
        match self {
            Self::Password(p) => ledgerly_api::VaultSecret::Password(p),
            Self::RecoveryKey(k) => ledgerly_api::VaultSecret::RecoveryKey(k),
        }
    }
}

/// The credentials read at start (an empty set when none were asked for).
static CREDENTIALS: std::sync::OnceLock<Credentials> = std::sync::OnceLock::new();

/// Reads the passwords the flags ask for from standard input, one line each, the vault password
/// first. A `--user` without `--password-stdin` (or the other way round) is refused: no password
/// is ever taken from the command line.
fn read_credentials(cli: &Cli) -> anyhow::Result<Credentials> {
    if cli.user.is_some() != cli.password_stdin {
        bail!(
            "--user and --password-stdin go together: the user's password is read from standard \
             input, never from the command line"
        );
    }
    let mut lines = std::io::stdin().lines();
    let mut next = |what: &str| -> anyhow::Result<String> {
        match lines.next() {
            Some(line) => Ok(line.with_context(|| format!("cannot read the {what}"))?),
            None => bail!("standard input ended before the {what}"),
        }
    };
    let vault = match (cli.vault_password_stdin, cli.recovery_key_stdin) {
        (true, true) => bail!(
            "give --vault-password-stdin or --recovery-key-stdin, not both: either opens an \
             encrypted file"
        ),
        (true, false) => Some(VaultKey::Password(next("vault password")?)),
        (false, true) => Some(VaultKey::RecoveryKey(next("recovery key")?)),
        (false, false) => None,
    };
    let user = match &cli.user {
        Some(name) => Some((
            name.clone(),
            ledgerly_api::Password::new(next("user's password")?),
        )),
        None => None,
    };
    Ok(Credentials { vault, user })
}

/// The credentials of this run.
fn credentials() -> &'static Credentials {
    CREDENTIALS.get_or_init(Credentials::default)
}

/// The subcommands.
#[derive(Debug, Subcommand)]
enum Cmd {
    /// Import a company from a running TallyPrime (HTTP XML port) into a company file.
    /// Exit 3 when vouchers were left out: they are listed with the reason, and the books are
    /// not complete without them.
    ImportTally(ImportTallyArgs),
    /// Check a company file's closing balances against a masters file the other program
    /// exported with "Export closing balance as opening balance". Exit 1 when a figure differs.
    CheckFile(CheckFileArgs),
    /// Check a company file: the audit chain and its checkpoints, the database, the company record
    /// and the tables kept beside the log. Exit 1 when anything does not fit.
    Verify {
        /// The company file.
        file: PathBuf,
        /// Also write the printable integrity certificate (A4 PDF) to this file, atomically.
        #[arg(long)]
        certificate: Option<PathBuf>,
    },
    /// Take a verified backup of a company file. By default into the backup folder stored for the
    /// company (else the Backups folder beside the file); a second backup in the same second gets
    /// its own name, and nothing is overwritten.
    Backup(BackupArgs),
    /// Restore a backup to a new company file and check it as `verify` does. Exit 1 when the
    /// restored file does not pass (nothing is left at the target). The target must not exist.
    Restore {
        /// The backup file.
        backup: PathBuf,
        /// The new company file to write.
        target: PathBuf,
    },
    /// Ask GitHub for the latest release of this project (the only network request the command
    /// line makes, and only when this command is run). Prints the release and the SHA-256 of
    /// each file once the release's two checksum records agree; never downloads an installer or
    /// installs anything. Exit 0 when up to date or a release is found, 1 when the checksums
    /// disagree or `--compare` does not match, 2 when the check could not run.
    CheckUpdate {
        /// A downloaded release file to compare with the release's SHA-256 for that file name.
        #[arg(long)]
        compare: Option<PathBuf>,
    },
    /// Export a return from a company file.
    Export {
        /// What to export.
        #[command(subcommand)]
        what: ExportCmd,
    },
    /// Replay the event log and compare it with the stored projection tables.
    RebuildCheck {
        /// The company file.
        file: PathBuf,
    },
    /// Repair a company whose stored tables (masters, vouchers, postings) or company record do not
    /// agree with its event log: they are built again from the log, after a checked copy of the
    /// file as it is, and one entry is added to the log that says so. Every difference is printed
    /// first. A sound file is left alone. A file whose log is damaged, cut or altered is refused
    /// and not changed, and so is one whose tables may be newer than its log, unless --trust-log
    /// is given. Exit 0 when sound or repaired, 1 when refused, 2 when the command could not run.
    Repair(repair::RepairArgs),
    /// Create a new company file, as the setup screen does.
    CreateCompany(create_company::CreateCompanyArgs),
    /// Create ledgers and groups and post vouchers written as JSON, all of them or none. The
    /// saved number of each voucher is printed. `ledgerly post --format` prints the input's form.
    Post(post::PostArgs),
    /// Run the golden conformance cases and check the pass-list ratchet (rule A6).
    Conformance(ConformanceArgs),
    /// E-invoice and e-way bill files and records (offline: upload on the portals, then record
    /// what they answered).
    Edoc {
        /// What to do.
        #[command(subcommand)]
        what: edoc::EdocCmd,
    },
    /// What the company records about its GST returns: the day the annual return was furnished, and
    /// whether it pays tax as an e-commerce operator.
    GstFacts {
        /// What to do.
        #[command(subcommand)]
        what: gst_facts::GstFactsCmd,
    },
    /// The recipient's invoice and the payment vouchers of a reverse-charge purchase: show, issue
    /// and withdraw them.
    Rcm {
        /// What to do.
        #[command(subcommand)]
        what: rcm::RcmCmd,
    },
    /// The record that a GSTR-1 was filed, with its documents and rows as filed: list, record and
    /// withdraw. The amendment tables of later returns are worked out from it.
    Gstr1Filed {
        /// What to do.
        #[command(subcommand)]
        what: gstr1_filing::FiledCmd,
    },
    /// The cancellations of a GST registration and the orders that revoked them, and the time
    /// limit of input credit they give.
    Cancellation {
        /// What to do.
        #[command(subcommand)]
        what: cancellation::CancellationCmd,
    },
    /// The type of a GST registration, regular or composition, and its changes from a day.
    GstType {
        /// What to do.
        #[command(subcommand)]
        what: gst_type::GstTypeCmd,
    },
    /// TDS and TCS: deductor details, ledger roles, the working of a voucher, stat payments with
    /// their challans, outstandings, the quarterly return data and its statement file.
    Tds {
        /// What to do.
        #[command(subcommand)]
        what: tds::TdsCmd,
    },
    /// Payroll: employee groups, employees, attendance and production types, pay heads, salary
    /// details and the company's payroll settings.
    Payroll {
        /// What to do.
        #[command(subcommand)]
        what: payroll::PayrollCmd,
    },
    /// The cheque ranges of the bank accounts (From Number, To Number, Name of Cheque Book), read
    /// by the Cheque Register.
    ChequeRange {
        /// What to do.
        #[command(subcommand)]
        what: cheques::ChequeRangeCmd,
    },
    /// The cheque layout of a bank account: where the date, payee and amount print, in
    /// millimetres (no bank format is built in).
    ChequeLayout {
        /// What to do.
        #[command(subcommand)]
        what: cheques::ChequeLayoutCmd,
    },
    /// The company's budgets (round s26): Name, Under and Period of Budget, and the budgets of
    /// groups, ledgers and cost centres, read by `export budget-variance`.
    Budget {
        /// What to do.
        #[command(subcommand)]
        what: budgets::BudgetCmd,
    },
    /// Micro and small suppliers (MSMED Act, 2006): each supplier's dated class, Udyam number, trade
    /// and agreed days, and the day a bill was accepted, read by `export analysis msme-dues` and
    /// `export analysis msme-year-end`.
    Msme {
        /// What to do.
        #[command(subcommand)]
        what: msme::MsmeCmd,
    },
    /// The interest settings of ledgers (round s111): the rates, the days counted and the rounding,
    /// read by `export analysis interest` and `export analysis ledger-interest`.
    Interest {
        /// What to do.
        #[command(subcommand)]
        what: interest::InterestCmd,
    },
    /// The cost centre classes: named percentages that give a voucher line to cost centres.
    CostClass {
        /// What to do.
        #[command(subcommand)]
        what: cost_class::CostClassCmd,
    },
    /// The Schedule III (Companies Act, 2013) head of each group, ledger and stock group, read by
    /// `export schedule3-balance-sheet` and `export schedule3-profit-and-loss`.
    #[command(name = "schedule3")]
    Schedule3 {
        /// What to do.
        #[command(subcommand)]
        what: schedule3::Schedule3Cmd,
    },
    /// Print the cheque a saved payment pays, as a PDF the size of the cheque, on the bank
    /// account's stored layout or on `--layout`.
    PrintCheque(cheques::PrintChequeArgs),
    /// Statements of account, payment reminders and balance confirmations for customers and
    /// suppliers, as PDFs in a folder. Nothing is sent.
    PartyDocs {
        /// What to make.
        #[command(subcommand)]
        what: party_docs::PartyDocsCmd,
    },
    /// Print a saved voucher as a PDF, the one the app's print preview saves.
    PrintVoucher(printing::PrintVoucherArgs),
    /// What the company prints on its invoices: its terms, the bank account to pay into, a
    /// signatory line and a logo.
    InvoicePrinting {
        /// What to do.
        #[command(subcommand)]
        what: printing::InvoicePrintingCmd,
    },
    /// Stock: the bills pending list of delivery and receipt notes not yet fully billed, and the
    /// stock held per godown and batch on a date (the book side of a physical count), and the
    /// sales and purchase orders outstanding.
    Stock {
        /// What to do.
        #[command(subcommand)]
        what: stock::StockCmd,
    },
    /// Serve the MCP server over stdio for an AI client (spec 6.8). Read queries and
    /// `propose_voucher` only; nothing is posted.
    Mcp(McpArgs),
    /// Post the journal that moves the forex gain or loss as on `--as-of` to the forex gain/loss
    /// ledger.
    ForexAdjust(forex::ForexAdjustArgs),
    /// A voucher: its type, number and amount, cancel or delete it, or check a voucher written as
    /// JSON as a save would check it.
    Voucher {
        /// What to do.
        #[command(subcommand)]
        what: vouchers::VoucherCmd,
    },
    /// The company's GSTINs: list them, add another, and record which one the vouchers entered
    /// before it belong to.
    Gstin {
        /// What to do.
        #[command(subcommand)]
        what: gstins::GstinCmd,
    },
    /// The company's godowns: list them, and record which GSTIN the stock in each is under.
    Godown {
        /// What to do.
        #[command(subcommand)]
        what: godowns::GodownCmd,
    },
}

/// Arguments of `backup`.
#[derive(Debug, Args)]
struct BackupArgs {
    /// The company file.
    file: PathBuf,
    /// Write the backup into this folder instead of the stored backup folder.
    #[arg(long, conflicts_with = "if_due")]
    to: Option<PathBuf>,
    /// Take the scheduled backup only when the company's schedule says one is due, and keep the
    /// number of scheduled backups set for it (for running from the system's task scheduler).
    #[arg(long)]
    if_due: bool,
    /// List the company's backups in its backup folder, newest first, and take none.
    #[arg(long, conflicts_with_all = ["to", "if_due"])]
    list: bool,
}

/// Arguments of `mcp`.
#[derive(Debug, Args)]
struct McpArgs {
    /// The company file to serve. It must exist; the command never creates one.
    #[arg(long)]
    company: PathBuf,
}

/// Arguments of `import-tally`.
#[derive(Debug, Args)]
struct ImportTallyArgs {
    /// The company file to import into.
    file: PathBuf,
    /// Company name as TallyPrime shows it.
    #[arg(long)]
    company: String,
    /// Host of the running TallyPrime.
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// HTTP XML port of the running TallyPrime.
    #[arg(long, default_value_t = 9000)]
    port: u16,
}

/// Arguments of `check-file`.
#[derive(Debug, Args)]
struct CheckFileArgs {
    /// The company file to check.
    file: PathBuf,
    /// The masters file (XML) exported with "Export closing balance as opening balance".
    #[arg(long)]
    masters: PathBuf,
    /// The day the file's closing balances are as on (YYYY-MM-DD). The file does not state it:
    /// give the last day of the period that was exported.
    #[arg(long)]
    as_of: String,
}

/// What `export` can write.
#[derive(Debug, Subcommand)]
enum ExportCmd {
    /// GSTR-1 for one period, as JSON. A voucher in it that should be checked before filing, such
    /// as one whose source gave another GSTIN than the customer's ledger, is named on standard
    /// error.
    Gstr1(Gstr1Args),
    /// The amendment tables of a GSTR-1 (9A, 9C, 10 and 11(II)), as tab-separated text: what the
    /// books now differ by from the earlier returns recorded with `gstr1-filed record`. Not a
    /// filing format.
    Gstr1Amendments(gstr1_filing::AmendmentsArgs),
    /// Write the GSTR-1A of a period as text: what the books now differ by from its GSTR-1 recorded
    /// as filed, before GSTR-3B is filed. The portal takes the form online only.
    Gstr1a(gstr1_filing::Gstr1aArgs),
    /// The GSTR-3B working for one period (tables 3.1, 3.2, 4 and 5), as
    /// tab-separated text: table, column, amount in rupees. Not a filing format. Exits 3 when a
    /// part is not worked out: the rest is written, and each such part is named on standard error.
    Gstr3b(Gstr1Args),
    /// The CMP-08 working of a composition taxpayer for one quarter (table 3), as
    /// tab-separated text: row, column, amount in rupees. Not a filing format. Uses the
    /// composition category stored in the company file. Exits 3 when a part is not worked out: the
    /// rest is written, and each such part is named on standard error.
    Cmp08(Cmp08Args),
    /// The Rule 42 working of input credit for exempt and shared inputs, for one tax period or
    /// with `--year` for the financial year, as tab-separated text: step, column, amount in
    /// rupees. Not a filing format. Uses the credit marks kept in the company file.
    Rule42(rule42::Rule42Args),
    /// Masters and vouchers in the XML import form (`masters.xml` and `vouchers.xml`).
    TallyXml(TallyXmlArgs),
    /// The GSTR-9 working of one financial year (tables 4, 5 and 17), as tab-separated text:
    /// row, column, amount in rupees. Not a filing format. Worked out only after the year ends.
    /// Exits 3 when 4G, 4G1, 5C1 or table 17 is not worked out, each named on standard error with
    /// what holds it back: a voucher or an item of the year, or for 4G1 whether the company pays
    /// tax as an e-commerce operator. The rows no books can give, such as the amendments, are only
    /// said in the text.
    Gstr9(Gstr9Args),
    /// The Trial Balance: every ledger under its group with its balance as on `--to`, as CSV or
    /// XLSX. This and the next five exit 3 when a figure in the file could not be worked out: the
    /// rest is written, and each reason is named on standard error.
    TrialBalance(statements::StatementArgs),
    /// The Balance Sheet as on `--to`, as CSV or XLSX.
    BalanceSheet(statements::StatementArgs),
    /// The Profit & Loss A/c of a period, as CSV or XLSX.
    ProfitAndLoss(statements::StatementArgs),
    /// The Balance Sheet in the form of Schedule III, Division I, as on `--to`, with the end of
    /// the previous year beside it, as CSV or XLSX. While a balance has no head (`ledgerly
    /// schedule3 set`) the file lists what has none and the command does not succeed.
    #[command(name = "schedule3-balance-sheet")]
    Schedule3BalanceSheet(statements::StatementArgs),
    /// The Statement of Profit and Loss in the form of Schedule III, Division I, for a period,
    /// with the previous year beside it, as `schedule3-balance-sheet`.
    #[command(name = "schedule3-profit-and-loss")]
    Schedule3ProfitAndLoss(statements::StatementArgs),
    /// The Day Book of a period, as CSV or XLSX.
    DayBook(statements::ListArgs),
    /// One ledger's vouchers in a period with its running balance, as CSV or XLSX.
    LedgerVouchers(statements::LedgerArgs),
    /// The bills receivable, or with `--payables` the bills payable, as on `--to`, aged by due
    /// date, as CSV or XLSX.
    Outstandings(statements::OutstandingArgs),
    /// The Cost Category Summary for a period, or with `--centre` one cost centre's break-up,
    /// or with `--ledger` one ledger's break-up by cost centre, as CSV or XLSX.
    CostCentres(cost_centres::CostCentresArgs),
    /// The Cheque Register for a period: each bank account's cheques by status (Available
    /// Cheques, Unreconciled, Reconciled, Cancelled, Out of Period), as CSV or XLSX.
    ChequeRegister(cheques::ChequeRegisterArgs),
    /// An analysis report (round s26) for a period, as CSV or XLSX: `ratio-analysis`, the
    /// principal groups and principal ratios.
    Analysis(analysis::AnalysisArgs),
    /// A stock report (round s27) for a period, as CSV or XLSX: `stock-summary`,
    /// `godown-summary` (each godown with its items) or `batch-summary` (each item kept in
    /// batches with its batches).
    Stock(stock_reports::StockReportArgs),
    /// The Unadjusted Forex Gain/Loss statement as on `--as-of`, or with `--ledger` one ledger's
    /// (with `--vouchers`, its vouchers with the foreign-currency amounts), or the receivables or
    /// payables in a foreign currency, as CSV or XLSX.
    Forex(forex::ForexArgs),
    /// The Budget Variance of one budget for a period (budget, actuals and variance of each
    /// group, ledger and cost centre budgeted), or with `--trial-balance` or `--group` the Trial
    /// Balance or a Group Summary with the budget's columns, as CSV or XLSX.
    BudgetVariance(budgets::VarianceArgs),
}

/// Arguments of `export gstr9`.
#[derive(Debug, Args)]
struct Gstr9Args {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
    /// The financial year, by the year it starts in (2025 for 2025-26).
    #[arg(long)]
    year: i32,
    /// The day the working is made on (YYYY-MM-DD); today when left out. The year must have
    /// ended by then.
    #[arg(long)]
    on: Option<String>,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Arguments of `export cmp08`.
#[derive(Debug, Args)]
struct Cmp08Args {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
    /// First day of the quarter (YYYY-MM-DD): 1 April, 1 July, 1 October or 1 January.
    #[arg(long)]
    quarter: String,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Arguments of `export tally-xml`.
#[derive(Debug, Args)]
struct TallyXmlArgs {
    /// The company file.
    file: PathBuf,
    /// The folder to write `masters.xml` and `vouchers.xml` into. It must exist.
    #[arg(long)]
    dir: PathBuf,
}

/// Arguments of `export gstr1`.
#[derive(Debug, Args)]
struct Gstr1Args {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// Write the JSON to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Arguments of `conformance`.
#[derive(Debug, Args)]
struct ConformanceArgs {
    /// Directory of case files (`*.toml`).
    #[arg(long, default_value = "crates/ledgerly-conformance/cases")]
    cases: PathBuf,
    /// The pass-list (one passing case id per line).
    #[arg(long, default_value = "crates/ledgerly-conformance/pass-list.txt")]
    pass_list: PathBuf,
}

fn main() -> ExitCode {
    init_tracing();
    let cli = Cli::parse();
    match read_credentials(&cli) {
        Ok(read) => {
            let _first = CREDENTIALS.set(read);
        }
        Err(e) => {
            eprintln!("ledgerly: {e:#}");
            return ExitCode::from(EXIT_COULD_NOT_RUN);
        }
    }
    match run(&cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ledgerly: {e:#}");
            let wants_sign_in = e
                .chain()
                .any(|c| matches!(c.downcast_ref::<ApiError>(), Some(ApiError::SignInRequired)));
            if wants_sign_in && cli.user.is_none() {
                eprintln!(
                    "ledgerly: this company uses security control: sign in with --user NAME \
                     --password-stdin"
                );
            }
            let encrypted = e.chain().any(|c| {
                matches!(
                    c.downcast_ref::<ApiError>(),
                    Some(ApiError::Store(StoreError::Encrypted(_)))
                ) || matches!(
                    c.downcast_ref::<StoreError>(),
                    Some(StoreError::Encrypted(_))
                )
            });
            if encrypted {
                eprintln!(
                    "ledgerly: give the vault password with --vault-password-stdin or the \
                     recovery key with --recovery-key-stdin"
                );
            }
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

/// Logs go to standard error, filtered by `RUST_LOG` (default: warnings only).
fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}

/// Runs one command and returns its exit code.
///
/// # Errors
/// Any failure that stops the command from running (reported by `main` with exit code 2).
fn run(cmd: &Cmd) -> anyhow::Result<ExitCode> {
    match cmd {
        Cmd::ImportTally(args) => in_span("import-tally", || import_tally(args)),
        Cmd::CheckFile(args) => in_span("check-file", || check_file(args)),
        Cmd::Verify { file, certificate } => {
            in_span("verify", || verify(file, certificate.as_deref()))
        }
        Cmd::Backup(args) => in_span("backup", || backup(args)),
        Cmd::Restore { backup, target } => in_span("restore", || restore(backup, target)),
        Cmd::CheckUpdate { compare } => in_span("check-update", || {
            check_update(
                &ledgerly_api::update_check::UpdateChecker::github(),
                compare.as_deref(),
            )
        }),
        Cmd::Export { what } => in_span("export", || export(what)),
        Cmd::RebuildCheck { file } => in_span("rebuild-check", || rebuild_check(file)),
        Cmd::Repair(args) => in_span("repair", || repair::run(args)),
        Cmd::CreateCompany(args) => in_span("create-company", || create_company::run(args)),
        Cmd::Post(args) => in_span("post", || post::run(args)),
        Cmd::Conformance(args) => in_span("conformance", || conformance(args)),
        Cmd::Edoc { what } => in_span("edoc", || edoc::run(what)),
        Cmd::GstFacts { what } => in_span("gst-facts", || gst_facts::run(what)),
        Cmd::Rcm { what } => in_span("rcm", || rcm::run(what)),
        Cmd::Gstr1Filed { what } => in_span("gstr1-filed", || gstr1_filing::run(what)),
        Cmd::Cancellation { what } => in_span("cancellation", || cancellation::run(what)),
        Cmd::GstType { what } => in_span("gst-type", || gst_type::run(what)),
        Cmd::Tds { what } => in_span("tds", || tds::run(what)),
        Cmd::Payroll { what } => payroll::run(what),
        Cmd::ChequeRange { what } => in_span("cheque-range", || cheques::run_range(what)),
        Cmd::ChequeLayout { what } => in_span("cheque-layout", || cheques::run_layout(what)),
        Cmd::PrintVoucher(args) => in_span("print-voucher", || printing::run_print(args)),
        Cmd::InvoicePrinting { what } => {
            in_span("invoice-printing", || printing::run_settings(what))
        }
        Cmd::PrintCheque(args) => in_span("print-cheque", || cheques::run_print(args)),
        Cmd::PartyDocs { what } => in_span("party-docs", || party_docs::run(what)),
        Cmd::Stock { what } => in_span("stock", || stock::run(what)),
        Cmd::Mcp(args) => in_span("mcp", || mcp(args)),
        Cmd::ForexAdjust(args) => forex::run_adjust(args),
        Cmd::Budget { what } => in_span("budget", || budgets::run(what)),
        Cmd::Gstin { what } => in_span("gstin", || gstins::run(what)),
        Cmd::Godown { what } => in_span("godown", || godowns::run(what)),
        Cmd::Msme { what } => in_span("msme", || msme::run(what)),
        Cmd::Interest { what } => in_span("interest", || interest::run(what)),
        Cmd::CostClass { what } => in_span("cost-class", || cost_class::run(what)),
        Cmd::Schedule3 { what } => in_span("schedule3", || schedule3::run(what)),
        Cmd::Voucher { what } => in_span("voucher", || vouchers::run(what)),
    }
}

/// Runs `work` inside the log span of the command `name`.
fn in_span<T>(name: &'static str, work: impl FnOnce() -> T) -> T {
    let _span = tracing::info_span!("command", name).entered();
    work()
}

/// Runs one `export`.
fn export(what: &ExportCmd) -> anyhow::Result<ExitCode> {
    match what {
        ExportCmd::Gstr1(args) => export_gstr1(args),
        ExportCmd::Gstr1Amendments(args) => gstr1_filing::export(args),
        ExportCmd::Gstr1a(args) => gstr1_filing::export_gstr1a(args),
        ExportCmd::Gstr3b(args) => export_gstr3b(args),
        ExportCmd::Cmp08(args) => export_cmp08(args),
        ExportCmd::Rule42(args) => rule42::run(args),
        ExportCmd::TallyXml(args) => export_tally_xml(args),
        ExportCmd::Gstr9(args) => export_gstr9(args),
        ExportCmd::TrialBalance(args) => {
            statements::run(&args.list, ReportKind::TrialBalance, args.detail())
        }
        ExportCmd::BalanceSheet(args) => {
            statements::run(&args.list, ReportKind::BalanceSheet, args.detail())
        }
        ExportCmd::ProfitAndLoss(args) => {
            statements::run(&args.list, ReportKind::ProfitAndLoss, args.detail())
        }
        ExportCmd::Schedule3BalanceSheet(args) => statements::run(
            &args.list,
            ReportKind::Analysis(AnalysisKind::Schedule3BalanceSheet),
            args.detail(),
        ),
        ExportCmd::Schedule3ProfitAndLoss(args) => statements::run(
            &args.list,
            ReportKind::Analysis(AnalysisKind::Schedule3ProfitAndLoss),
            args.detail(),
        ),
        ExportCmd::DayBook(args) => statements::run(args, ReportKind::DayBook, Detail::Detailed),
        ExportCmd::LedgerVouchers(args) => statements::run_ledger(args),
        ExportCmd::Outstandings(args) => statements::run_outstandings(args),
        ExportCmd::CostCentres(args) => cost_centres::run(args),
        ExportCmd::ChequeRegister(args) => cheques::run_register(args),
        ExportCmd::Analysis(args) => analysis::run(args),
        ExportCmd::Stock(args) => stock_reports::run(args),
        ExportCmd::Forex(args) => forex::run(args),
        ExportCmd::BudgetVariance(args) => budgets::run_variance(args),
    }
}

/// Opens an existing company file. A missing file is an error: opening would create one.
fn open_company(file: &Path) -> anyhow::Result<Api> {
    ensure_company_file(file)?;
    let creds = credentials();
    let mut api = match &creds.vault {
        Some(key) => ledgerly_api::open_vault(file, key.secret()),
        // Also a file that cannot be written: a report, a check or a backup needs no writing.
        None => Api::open_for_reading(file),
    }
    .with_context(|| format!("cannot open the company file {}", file.display()))?;
    if let Some((name, password)) = &creds.user {
        api.sign_in(name, password)
            .with_context(|| format!("cannot sign in to {} as {name}", file.display()))?;
    }
    // Nobody answers a question here. Under the company's warn choice a voucher past a credit
    // limit goes in and this line says so; under refuse the command fails with the figures.
    api.save_credit_unattended(|passed| eprintln!("warning: {passed}"));
    // The same for a voucher that takes stock below zero (`ledgerly stock policy`).
    api.save_stock_unattended(|short| eprintln!("warning: {short}"));
    Ok(api)
}

/// Opens an existing company file for a command that changes it: a file made by an older build
/// is backed up and upgraded first (`Api::open_and_upgrade`), and what was done is printed.
fn open_company_for_changes(file: &Path) -> anyhow::Result<Api> {
    ensure_company_file(file)?;
    let mut api = open_company(file)?;
    api.may_save()
        .with_context(|| format!("cannot change the company file {}", file.display()))?;
    let upgrade = match api.upgrade() {
        // The command goes on: whether this user may do what it does is asked of its own change.
        Err(ledgerly_api::ApiError::AccessDenied(why)) => {
            eprintln!("warning: this company file was not upgraded: {why}");
            None
        }
        done => done.with_context(|| format!("cannot open the company file {}", file.display()))?,
    };
    if let Some(report) = upgrade {
        eprintln!(
            "Upgraded the company file (written by {}); backup taken first: {}",
            report.from_version,
            report.backup.display()
        );
    }
    Ok(api)
}

/// Checks that `file` exists as a file, so that no command creates a company file by accident.
fn ensure_company_file(file: &Path) -> anyhow::Result<()> {
    if file.is_file() {
        Ok(())
    } else {
        bail!(
            "there is no company file at {}; check the path",
            file.display()
        )
    }
}

fn import_tally(args: &ImportTallyArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&args.file)?;
    let outcome = api
        .import_tally_http(&args.host, args.port, &args.company)
        .with_context(|| {
            format!(
                "the import from the other program at {}:{} failed; check that the other program is running with its HTTP XML port open",
                args.host, args.port
            )
        })?;
    match outcome {
        Outcome::Value(summary) => {
            println!("{summary}");
            if summary.left_out.is_empty() {
                Ok(ExitCode::SUCCESS)
            } else {
                eprintln!(
                    "not complete: {} voucher(s) were left out",
                    summary.left_out.len()
                );
                Ok(ExitCode::from(EXIT_PARTLY_DONE))
            }
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

fn check_file(args: &CheckFileArgs) -> anyhow::Result<ExitCode> {
    let as_of = parse_date("--as-of", &args.as_of)?;
    let mut api = open_company(&args.file)?;
    let outcome = api
        .check_masters_file(&args.masters, as_of)
        .context("the check against the masters file failed")?;
    match outcome {
        Outcome::Value(check) => {
            print!("{check}");
            Ok(if check.is_green() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(EXIT_CHECK_FAILED)
            })
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

fn verify(file: &Path, certificate: Option<&Path>) -> anyhow::Result<ExitCode> {
    ensure_company_file(file)?;
    let report = match &credentials().vault {
        Some(key) => ledgerly_api::verify_vault_file(file, key.secret()),
        None => verify_file(file),
    }
    .with_context(|| format!("cannot read the company file {}", file.display()))?;
    print!("{}", report.certificate());
    if let Some(out) = certificate {
        let label = file.file_name().map_or_else(
            || file.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let today = ledgerly_core::Clock::System.now().date();
        let doc = print_integrity_certificate(&report, &label, today)
            .context("the certificate could not be laid out")?;
        write_atomic(out, &doc.pdf)?;
        println!("Certificate written to {}", out.display());
    }
    Ok(if report.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_CHECK_FAILED)
    })
}

fn backup(args: &BackupArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&args.file)?;
    if args.list {
        let folder = api.backup_folder()?;
        let backups = api.backups().context("cannot list the backups")?;
        if backups.is_empty() {
            println!("No backups of this company in {}.", folder.display());
        }
        for b in backups {
            let kind = match b.kind {
                BackupKind::Manual => "manual",
                BackupKind::Scheduled => "scheduled",
                BackupKind::Changes => "scheduled, changes only",
            };
            println!("{}  {kind}  {}", b.taken_at, b.path.display());
        }
        return Ok(ExitCode::SUCCESS);
    }
    if args.if_due {
        match api
            .run_scheduled_backup()
            .context("the scheduled backup failed")?
        {
            Some(taken) => {
                println!("Backup written: {}", taken.path.display());
                for old in taken.removed {
                    println!("Older scheduled backup removed: {}", old.display());
                }
            }
            None => println!("No scheduled backup is due for this company."),
        }
        return Ok(ExitCode::SUCCESS);
    }
    let path = match &args.to {
        Some(folder) => api.back_up_into(folder),
        None => api.back_up_now(),
    }
    .context("the backup failed; nothing was written")?;
    println!("Backup written: {}", path.display());
    Ok(ExitCode::SUCCESS)
}

/// `ledgerly check-update`: see [`Cmd::CheckUpdate`].
fn check_update(
    checker: &ledgerly_api::update_check::UpdateChecker,
    compare: Option<&Path>,
) -> anyhow::Result<ExitCode> {
    use ledgerly_api::update_check::{UpdateCheck, sha256_of_file};
    let this = env!("CARGO_PKG_VERSION");
    match checker.check(this) {
        UpdateCheck::UpToDate { latest } => {
            println!("Ledgerly {this} is up to date (latest release: {latest}).");
            Ok(ExitCode::SUCCESS)
        }
        UpdateCheck::Available(release) => {
            println!(
                "Ledgerly {} is available (this is {this}): {}",
                release.version, release.page_url
            );
            println!("The release's checksums agree. SHA-256 of each file:");
            for asset in &release.assets {
                println!("  {}  {}", asset.sha256, asset.name);
            }
            println!("Nothing was downloaded or installed.");
            let Some(file) = compare else {
                return Ok(ExitCode::SUCCESS);
            };
            let name = file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let Some(asset) = release.assets.iter().find(|a| a.name == name) else {
                eprintln!("{name} is not a file of release {}.", release.tag);
                return Ok(ExitCode::from(1));
            };
            let actual =
                sha256_of_file(file).with_context(|| format!("reading {}", file.display()))?;
            if actual == asset.sha256 {
                println!("{} matches the release: {actual}", file.display());
                Ok(ExitCode::SUCCESS)
            } else {
                eprintln!(
                    "{} does NOT match the release: it is {actual}, the release says {}. Do not run it.",
                    file.display(),
                    asset.sha256
                );
                Ok(ExitCode::from(1))
            }
        }
        UpdateCheck::ChecksumsDisagree { reason } => {
            eprintln!("The latest release is not offered: its checksums disagree. {reason}");
            Ok(ExitCode::from(1))
        }
        UpdateCheck::CouldNotCheck { reason } => {
            eprintln!("Could not check for updates: {reason}");
            Ok(ExitCode::from(2))
        }
    }
}

fn restore(backup: &Path, target: &Path) -> anyhow::Result<ExitCode> {
    if !backup.is_file() {
        bail!(
            "there is no backup file at {}; check the path",
            backup.display()
        );
    }
    if target.exists() {
        bail!(
            "{} already exists; a restore never replaces a company file, so give a new file name",
            target.display()
        );
    }
    let encrypted = ledgerly_api::is_encrypted_backup(backup)
        .with_context(|| format!("cannot read the backup {}", backup.display()))?;
    let restored = if encrypted {
        let Some(key) = &credentials().vault else {
            bail!(
                "{} is encrypted, as its company is; give its vault password with \
                 --vault-password-stdin or the recovery key with --recovery-key-stdin",
                backup.display()
            );
        };
        ledgerly_api::restore_encrypted_backup(backup, target, key.secret())
    } else {
        restore_backup(backup, target)
    };
    match restored {
        Ok(restored) => {
            print!("{}", restored.verify.certificate());
            println!("Restored to {}", restored.path.display());
            Ok(ExitCode::SUCCESS)
        }
        Err(ApiError::Store(StoreError::ChainBroken(seq))) => {
            eprintln!(
                "ledgerly: the restored file's audit chain is broken at event {}; nothing was restored. Run `ledgerly verify` on the backup for the full report.",
                seq.0
            );
            Ok(ExitCode::from(EXIT_CHECK_FAILED))
        }
        Err(ApiError::Store(e @ StoreError::Damaged(_))) => {
            eprintln!("ledgerly: {e}; nothing was restored.");
            Ok(ExitCode::from(EXIT_CHECK_FAILED))
        }
        Err(e) => Err(e).with_context(|| format!("cannot restore {}", backup.display())),
    }
}

fn export_gstr1(args: &Gstr1Args) -> anyhow::Result<ExitCode> {
    // Arguments are checked before the company file is opened.
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let period = Period::new(
        parse_date("--from", &args.from)?,
        parse_date("--to", &args.to)?,
    )
    .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
    let api = open_company(&args.file)?;
    let outcome = api
        .gstr1_json(&gstin, period)
        .context("the GSTR-1 export failed")?;
    match outcome {
        Outcome::Value(json) => {
            match &args.out {
                Some(path) => write_atomic(path, json.as_bytes())?,
                None => println!("{json}"),
            }
            // The file is made; what its figures rest on and the books cannot settle is said.
            if let Outcome::Value(ret) = api.gstr1(&gstin, period)? {
                for line in api.gstr1_check_lines(&ret)? {
                    eprintln!("check: {line}");
                }
            }
            if let Some(line) = gstins::unchecked(&api, period)? {
                eprintln!("check: {line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// The exit code of a working that was written: success, or [`EXIT_PARTLY_DONE`] with each part
/// that is not worked out named on standard error. The figures are right as far as they go, but a
/// script must not take them as whole.
fn finish_working(not_done: &[String]) -> ExitCode {
    for part in not_done {
        eprintln!("{}", part.trim_start_matches("# "));
    }
    if not_done.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_PARTLY_DONE)
    }
}

fn export_gstr3b(args: &Gstr1Args) -> anyhow::Result<ExitCode> {
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let period = Period::new(
        parse_date("--from", &args.from)?,
        parse_date("--to", &args.to)?,
    )
    .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
    let api = open_company(&args.file)?;
    api.allow_report(ReportFacility::GstReports, Action::Print)?;
    let outcome = api
        .gstr3b(&gstin, period)
        .context("the GSTR-3B working failed")?;
    match outcome {
        Outcome::Value(w) => {
            let Gstr3bText { mut text, not_done } = gstr3b_text(&w);
            for line in gstr1_filing::earlier_lines(&api, &gstin, period)? {
                text.extend(["# ", line.as_str(), "\n"]);
                eprintln!("check: {line}");
            }
            if let Some(line) = gstins::unchecked(&api, period)? {
                text.extend(["# ", line.as_str(), "\n"]);
                eprintln!("check: {line}");
            }
            match &args.out {
                Some(path) => write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(finish_working(&not_done))
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

fn export_cmp08(args: &Cmp08Args) -> anyhow::Result<ExitCode> {
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let quarter = parse_date("--quarter", &args.quarter)?;
    let api = open_company(&args.file)?;
    api.allow_report(ReportFacility::GstReports, Action::Print)?;
    let outcome = api
        .cmp08(&gstin, quarter)
        .context("the CMP-08 working failed")?;
    match outcome {
        Outcome::Value(w) => {
            let text = cmp08::cmp08_text(&w);
            match &args.out {
                Some(path) => write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(finish_working(&cmp08::cmp08_not_worked_out(&w)))
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

fn export_gstr9(args: &Gstr9Args) -> anyhow::Result<ExitCode> {
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let year = ledgerly_core::FinancialYear::april(args.year)
        .map_err(|e| anyhow!("--year is not a financial year ({e})"))?;
    let today = match &args.on {
        Some(on) => parse_date("--on", on)?,
        None => time::OffsetDateTime::now_utc().date(),
    };
    let api = open_company(&args.file)?;
    api.allow_report(ReportFacility::GstReports, Action::Print)?;
    let outcome = api
        .gstr9(&gstin, year, today)
        .context("the GSTR-9 working failed")?;
    match outcome {
        Outcome::Value(w) => {
            let mut text = ledgerly_api::gstr9_text(&w);
            if let Some(line) = gstins::unchecked(&api, year.period()?)? {
                text.extend(["# ", line.as_str(), "\n"]);
                eprintln!("check: {line}");
            }
            match &args.out {
                Some(path) => write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(finish_working(&ledgerly_api::gstr9_to_put_right(&w)))
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// Table 3.2 as `(table, column, amount)` rows, one pair per recipient kind and place of supply,
/// or the `#` line saying why it was not worked out.
fn table_3_2(
    w: &ledgerly_api::Gstr3bWorking,
) -> (
    Vec<(String, &'static str, ledgerly_core::Paise)>,
    Option<String>,
) {
    match &w.inter_state_supplies {
        Outcome::Value(rows) => {
            let mut out = Vec::new();
            for r in rows {
                let to = match r.recipient {
                    ledgerly_api::InterStateRecipient::Unregistered => "unregistered",
                    ledgerly_api::InterStateRecipient::Composition => "composition",
                    ledgerly_api::InterStateRecipient::Uin => "UIN",
                };
                let table = format!("3.2 {to} {:02}", r.place_of_supply.get());
                out.push((table.clone(), "taxable value", r.taxable_value));
                out.push((table, "integrated tax", r.igst));
            }
            (out, None)
        }
        Outcome::Unsupported(u) => (
            Vec::new(),
            Some(format!("# 3.2 not worked out: {}: {}", u.what, u.reason)),
        ),
    }
}

/// Table 4 of the working as rows of `(table, amounts)` and the `#` lines about it.
struct Table4Text {
    /// The rows, in the order they are written.
    rows: Vec<(&'static str, ledgerly_api::Gstr3bTaxAmounts)>,
    /// The `#` lines: why 4(B)(2), 4(C) after it or the reclaim is not given.
    notes: Vec<String>,
}

/// Table 4 as CBIC Circular 170/02/2022-GST para 4.3 asks, with 4(B)(2) when it can be worked out
/// (round s73). The row `4(C)` is before 4(B)(2) and a note says so whenever 4(B)(2) is not taken
/// off; `4(C) after 4(B)(2)` is written only when it is.
fn table_4_text(t: &ledgerly_api::ItcTable4) -> Table4Text {
    let mut rows = vec![
        ("4(A)(3)", t.reverse_charge),
        ("4(A)(5)", t.all_other),
        ("4(B)(1)", t.reversed_permanently),
    ];
    let mut notes = Vec::new();
    // credit reclaimed by journals is in 4(A)(5) and again in 4(D)(1); journal reversals are in
    // 4(B)(2) (round s93); no row while there is none
    if t.reclaimed != ledgerly_api::Gstr3bTaxAmounts::default() {
        rows.push(("4(A)(5) reclaimed", t.reclaimed));
        rows.push(("4(D)(1)", t.reclaimed));
    }
    if t.reversed_other != ledgerly_api::Gstr3bTaxAmounts::default() {
        rows.push(("4(B)(2) journal reversal", t.reversed_other));
    }
    match &t.reversed_rule_37 {
        Outcome::Value(r) => {
            rows.push(("4(B)(2)", *r));
            match t.net() {
                Ok(Outcome::Value(net)) => rows.push(("4(C) after 4(B)(2)", net)),
                Ok(Outcome::Unsupported(u)) => {
                    rows.push(("4(C)", t.net_before_4b2));
                    notes.push(format!(
                        "# 4(C) is before 4(B)(2), which cannot be taken off: {}: {}",
                        u.what, u.reason
                    ));
                }
                Err(e) => {
                    rows.push(("4(C)", t.net_before_4b2));
                    notes.push(format!(
                        "# 4(C) is before 4(B)(2), which cannot be taken off: {e}"
                    ));
                }
            }
        }
        Outcome::Unsupported(u) => {
            rows.push(("4(C)", t.net_before_4b2));
            notes.push(format!(
                "# 4(B)(2) is not given and 4(C) is before it: {}: {}",
                u.what, u.reason
            ));
        }
    }
    // 4(D)(2) follows 4(C), and only when the books have such credit
    if t.ineligible_other != ledgerly_api::Gstr3bTaxAmounts::default() {
        rows.push(("4(D)(2)", t.ineligible_other));
    }
    match &t.reclaimable {
        Outcome::Value(r) => rows.push((
            "reclaimable from this return on, information (Rule 37(2))",
            *r,
        )),
        Outcome::Unsupported(u) => notes.push(format!(
            "# the credit reclaimable from this return on is not given: {}: {}",
            u.what, u.reason
        )),
    }
    Table4Text { rows, notes }
}

/// The figures of table 3.1.1(ii) when the books have a sale on which an e-commerce operator pays
/// the tax, and the line that says why it was not worked out.
fn table_3_1_1(
    w: &ledgerly_api::Gstr3bWorking,
) -> (
    Vec<(String, &'static str, ledgerly_core::Paise)>,
    Option<String>,
) {
    match &w.ecommerce_pays {
        Outcome::Value(p) if p.vouchers.is_empty() => (Vec::new(), None),
        Outcome::Value(p) => {
            let rows = [
                ("taxable value", p.taxable_value),
                ("integrated tax", p.tax.integrated),
                ("central tax", p.tax.central),
                ("state/UT tax", p.tax.state_ut),
                ("cess", p.tax.cess),
            ];
            let rows = rows.map(|(column, amount)| ("3.1.1(ii)".to_owned(), column, amount));
            (rows.into(), None)
        }
        Outcome::Unsupported(u) => (
            Vec::new(),
            Some(format!(
                "# 3.1.1(ii) not worked out: {}: {}",
                u.what, u.reason
            )),
        ),
    }
}

/// What the GSTR-3B working never holds: it stands in every one and makes none of them partial.
const NEVER_HELD: &str = "# interest under s.50 (table 5.1) is not in this working; the credit Rule 37(2) lets you reclaim is not placed in 4(A)(5) or 4(D)(1) because that rule names no return, but a reclaim entered by journal is";

/// The working as `table<TAB>column<TAB>rupees` lines. A table the engine did not work out is a
/// `#` line with the reason, never a figure.
struct Gstr3bText {
    /// The whole text.
    text: String,
    /// The `#` lines that name a part not worked out.
    not_done: Vec<String>,
}

/// See [`Gstr3bText`].
fn gstr3b_text(w: &ledgerly_api::Gstr3bWorking) -> Gstr3bText {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut line = |table: &str, column: &str, amount: ledgerly_core::Paise| {
        let _ = writeln!(out, "{table}\t{column}\t{}", amount.to_rupees());
    };
    let heads = |line: &mut dyn FnMut(&str, &str, ledgerly_core::Paise),
                 table: &str,
                 t: ledgerly_api::Gstr3bTaxAmounts| {
        line(table, "integrated tax", t.integrated);
        line(table, "central tax", t.central);
        line(table, "state/UT tax", t.state_ut);
        line(table, "cess", t.cess);
    };
    line("3.1(a)", "taxable value", w.outward_taxable_value);
    heads(&mut line, "3.1(a)", w.outward_tax);
    line("3.1(b)", "zero rated taxable value", w.zero_rated_value);
    heads(&mut line, "3.1(b)", w.zero_rated_tax);
    let t5 = w.inward_exempt;
    let exempt = "composition, exempt and nil rated value";
    line(
        "5(a) inter-State",
        exempt,
        t5.exempt_nil_composition.inter_state,
    );
    line(
        "5(a) intra-State",
        exempt,
        t5.exempt_nil_composition.intra_state,
    );
    line("5(b) inter-State", "non-GST value", t5.non_gst.inter_state);
    line("5(b) intra-State", "non-GST value", t5.non_gst.intra_state);
    line(
        "3.1(c)",
        "nil rated and exempted value",
        w.outward_nil_exempt_value,
    );
    line("3.1(e)", "non-GST value", w.outward_non_gst_value);
    let mut skipped = Vec::new();
    let (pays, skip_pays) = table_3_1_1(w);
    skipped.extend(skip_pays);
    let (rows_3_2, skip_3_2) = table_3_2(w);
    for (table, column, amount) in pays.into_iter().chain(rows_3_2) {
        line(&table, column, amount);
    }
    skipped.extend(skip_3_2);
    match &w.inward_reverse_charge {
        Outcome::Value(d) => {
            line("3.1(d)", "taxable value", d.taxable_value);
            heads(&mut line, "3.1(d)", d.tax);
        }
        Outcome::Unsupported(u) => {
            skipped.push(format!("# 3.1(d) not worked out: {}: {}", u.what, u.reason));
        }
    }
    // Table 4 as CBIC Circular 170/02/2022-GST para 4.3 asks; without it, the claimable credit.
    match &w.itc_table_4 {
        Outcome::Value(t) => {
            let text = table_4_text(t);
            for (table, amounts) in text.rows {
                heads(&mut line, table, amounts);
            }
            skipped.extend(text.notes);
        }
        Outcome::Unsupported(u) => {
            heads(&mut line, "claimable in the books", w.itc_all_other);
            heads(&mut line, "not claimable", w.itc_not_claimable);
            skipped.push(format!(
                "# table 4 not worked out: {}: {}",
                u.what, u.reason
            ));
        }
    }
    for note in skipped.iter().map(String::as_str).chain([NEVER_HELD]) {
        out.push_str(note);
        out.push('\n');
    }
    Gstr3bText {
        text: out,
        not_done: skipped,
    }
}

fn export_tally_xml(args: &TallyXmlArgs) -> anyhow::Result<ExitCode> {
    if !args.dir.is_dir() {
        bail!(
            "there is no folder at {}; create it first",
            args.dir.display()
        );
    }
    let api = open_company(&args.file)?;
    let outcome = match api.export_tally_xml(&args.dir) {
        Ok(outcome) => outcome,
        Err(e) if matches!(e, ApiError::SignInRequired | ApiError::AccessDenied(_)) => bail!(
            "{e}; this company uses security control: sign in with --user NAME --password-stdin"
        ),
        Err(e) => return Err(anyhow!(e).context("the XML export failed")),
    };
    match outcome {
        Outcome::Value(summary) => {
            println!(
                "Wrote {} masters to {} and {} vouchers to {}.",
                summary.masters,
                summary.masters_path.display(),
                summary.vouchers,
                summary.vouchers_path.display()
            );
            for l in &summary.left_out {
                println!("Left out: {}: {}", l.object, l.reason);
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// Parses `YYYY-MM-DD`. `flag` names the option in the error.
fn parse_date(flag: &str, input: &str) -> anyhow::Result<Date> {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(input, &format).map_err(|e| anyhow!("{flag} must be a date as YYYY-MM-DD ({e})"))
}

/// Writes `bytes` to `path` through a temporary file in the same directory, flushed to disk and
/// then renamed over `path`, so a reader never sees a half-written export (rule D3).
fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| anyhow!("{} is not a file name", path.display()))?;
    let temp = dir.join(format!(".{}.partial", name.to_string_lossy()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, path)
    })();
    if let Err(e) = result {
        if let Err(remove) = std::fs::remove_file(&temp) {
            tracing::debug!(error = %remove, "could not remove the temporary export");
        }
        return Err(e).with_context(|| format!("cannot write {}", path.display()));
    }
    Ok(())
}

fn rebuild_check(file: &Path) -> anyhow::Result<ExitCode> {
    let api = open_company(file)?;
    let report = api
        .rebuild_check()
        .context("the rebuild check could not read the company file")?;
    println!("Events replayed: {}", report.events_replayed);
    for skipped in &report.not_compared {
        println!("Not compared: {} ({})", skipped.table, skipped.reason);
    }
    match &report.outcome {
        RebuildOutcome::Match => {
            println!("Projections match the rebuild from the event log.");
            Ok(ExitCode::SUCCESS)
        }
        RebuildOutcome::NotMaintained => {
            println!(
                "Not checked: the projection tables are not maintained, so nothing was compared. This is not a match."
            );
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
        RebuildOutcome::Mismatch(differences) => {
            println!(
                "Projections differ from the rebuild: {} difference(s).",
                differences.len()
            );
            for d in differences {
                println!("{} {}: {}", d.table, d.key, d.detail);
            }
            Ok(ExitCode::from(EXIT_CHECK_FAILED))
        }
    }
}

/// Serves the MCP protocol over this process's standard input and output until the client closes
/// its input. Standard output carries protocol messages only; logs go to standard error.
fn mcp(args: &McpArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&args.company)?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    ledgerly_mcp::server::serve(&api, stdin.lock(), stdout.lock())
        .context("the MCP server stopped with an error")?;
    Ok(ExitCode::SUCCESS)
}

fn conformance(args: &ConformanceArgs) -> anyhow::Result<ExitCode> {
    let report = run_all(&args.cases)
        .with_context(|| format!("cannot run the cases in {}", args.cases.display()))?;
    let pass_list = std::fs::read_to_string(&args.pass_list)
        .with_context(|| format!("cannot read the pass-list {}", args.pass_list.display()))?;
    println!(
        "Passed {}, failed {}, pending {}.",
        report.passed_count(),
        report.failed_count(),
        report.pending_count()
    );
    for result in &report.results {
        if let CaseStatus::Failed { detail } = &result.status {
            println!("FAILED {}: {detail}", result.id);
        }
    }
    match check_ratchet(&report, &pass_list) {
        Ok(()) => {
            println!("Ratchet: every listed case still passes.");
            Ok(ExitCode::SUCCESS)
        }
        Err(violations) => {
            for violation in violations {
                eprintln!("ratchet: {violation}");
            }
            Ok(ExitCode::from(EXIT_CHECK_FAILED))
        }
    }
}
