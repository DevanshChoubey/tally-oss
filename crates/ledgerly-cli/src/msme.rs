//! `ledgerly msme` (round s110): the dated facts of a supplier under the MSMED Act, 2006, and the
//! day a bill was accepted, and the bank rates for the interest on a late payment, kept in the
//! company file. The reports worked out from them are `ledgerly export analysis msme-dues`,
//! `msme-year-end`, `msme-interest` and `msme-paid-later`.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{Api, Books};
use ledgerly_core::{Decimal, LedgerId, Outcome};
use ledgerly_model::{BankRate, BankRates, EnterpriseClass, MsmeFact, MsmeHistory};

use crate::vouchers::{Which, find};
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with the MSME facts.
#[derive(Debug, Subcommand)]
pub(crate) enum MsmeCmd {
    /// List every supplier's entries (tab-separated): supplier, from, class, Udyam number, trader,
    /// agreed days. What is not recorded is a hyphen.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Record what is true of a supplier from a date, replacing its entry of that date.
    Set(SetArgs),
    /// Remove a supplier's entry of one date.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The supplier's ledger.
        #[arg(long)]
        supplier: String,
        /// The day the entry starts (YYYY-MM-DD).
        #[arg(long)]
        from: String,
    },
    /// Record the bank rate notified by the Reserve Bank from a date, replacing the rate of that
    /// date; it is what the interest on a late payment is worked out from (MSMED Act s.16).
    BankRate {
        /// The company file.
        file: PathBuf,
        /// The first day the rate applies (YYYY-MM-DD).
        #[arg(long)]
        from: String,
        /// The rate, percent a year (for example 6.75); left out, the rate of that date is taken
        /// away.
        #[arg(long)]
        percent: Option<Decimal>,
    },
    /// List the bank rates recorded (tab-separated): from, percent a year.
    BankRates {
        /// The company file.
        file: PathBuf,
    },
    /// Record the day the goods or services of a purchase bill were accepted.
    Accepted {
        /// The bill.
        #[command(flatten)]
        which: Which,
        /// The day of acceptance (YYYY-MM-DD); left out, they were accepted on the invoice date.
        #[arg(long)]
        on: Option<String>,
    },
}

/// Arguments of `msme set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    /// The supplier's ledger.
    #[arg(long)]
    supplier: String,
    /// The first day this is true for (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// The class on the Udyam certificate, or none.
    #[arg(long, value_enum)]
    class: ClassArg,
    /// The Udyam registration number.
    #[arg(long)]
    udyam: Option<String>,
    /// Whether the supplier is a retail or wholesale trader; left out, it is not answered.
    #[arg(long, value_enum)]
    trader: Option<YesNo>,
    /// The days to pay in agreed in writing, counted from acceptance; left out, none are agreed.
    #[arg(long)]
    agreed_days: Option<u32>,
}

/// An enterprise class.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ClassArg {
    /// Micro.
    Micro,
    /// Small.
    Small,
    /// Medium.
    Medium,
    /// Not registered as a micro, small or medium enterprise.
    None,
}

/// Yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum YesNo {
    /// Yes.
    Yes,
    /// No.
    No,
}

/// Runs `msme`.
pub(crate) fn run(cmd: &MsmeCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        MsmeCmd::List { file } => list(&open_company(file)?),
        MsmeCmd::Set(args) => set(args),
        MsmeCmd::Remove {
            file,
            supplier,
            from,
        } => {
            let from = parse_date("--from", from)?;
            let mut api = open_company_for_changes(file)?;
            let ledger = ledger_named(&books_of(&api)?, supplier)?;
            let mut facts = facts_of(&api, ledger)?;
            let before = facts.len();
            facts.retain(|f| f.from != from);
            if facts.len() == before {
                return Err(anyhow!("{supplier} has no entry that starts on {from}"));
            }
            store(&mut api, ledger, facts)
        }
        MsmeCmd::BankRate {
            file,
            from,
            percent,
        } => bank_rate(file, from, *percent),
        MsmeCmd::BankRates { file } => bank_rates(&open_company(file)?),
        MsmeCmd::Accepted { which, on } => {
            let on = on.as_deref().map(|d| parse_date("--on", d)).transpose()?;
            let mut api = open_company_for_changes(&which.file)?;
            let id = find(&api, which)?;
            let done = api
                .set_bill_acceptance(id, on)
                .context("cannot save the day of acceptance")?;
            Ok(finish(done.map(|_| ())))
        }
    }
}

fn bank_rate(
    file: &std::path::Path,
    from: &str,
    percent: Option<Decimal>,
) -> anyhow::Result<ExitCode> {
    let from = parse_date("--from", from)?;
    let mut api = open_company_for_changes(file)?;
    let mut rates = api
        .msme_bank_rates()
        .context("cannot read the bank rates")?
        .rates()
        .to_vec();
    let before = rates.len();
    rates.retain(|r| r.from != from);
    match percent {
        Some(percent) => rates.push(BankRate { from, percent }),
        None if rates.len() == before => {
            return Err(anyhow!("there is no bank rate that starts on {from}"));
        }
        None => {}
    }
    let rates = BankRates::new(rates).map_err(|why| anyhow!(why))?;
    api.set_msme_bank_rates(&rates)
        .context("cannot save the bank rates")?;
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::print_stdout, reason = "the list is this command's output")]
fn bank_rates(api: &Api) -> anyhow::Result<ExitCode> {
    let rates = api
        .msme_bank_rates()
        .context("cannot read the bank rates")?;
    for r in rates.rates() {
        println!("{}\t{}", r.from, r.percent);
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::print_stdout, reason = "the list is this command's output")]
fn list(api: &Api) -> anyhow::Result<ExitCode> {
    let books = books_of(api)?;
    let suppliers = api
        .msme_suppliers()
        .context("cannot read the MSME details")?;
    for (id, history) in &suppliers {
        let name = books
            .masters
            .ledgers
            .get(id)
            .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone());
        for f in history.facts() {
            let trader = match f.trader {
                Some(true) => "yes",
                Some(false) => "no",
                None => "-",
            };
            println!(
                "{name}\t{}\t{}\t{}\t{trader}\t{}",
                f.from,
                f.class.word(),
                f.udyam.as_deref().unwrap_or("-"),
                f.agreed_days
                    .map_or_else(|| "-".to_owned(), |n| n.to_string()),
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn set(args: &SetArgs) -> anyhow::Result<ExitCode> {
    let from = parse_date("--from", &args.from)?;
    let mut api = open_company_for_changes(&args.file)?;
    let ledger = ledger_named(&books_of(&api)?, &args.supplier)?;
    let mut facts = facts_of(&api, ledger)?;
    facts.retain(|f| f.from != from);
    facts.push(MsmeFact {
        from,
        class: match args.class {
            ClassArg::Micro => EnterpriseClass::Micro,
            ClassArg::Small => EnterpriseClass::Small,
            ClassArg::Medium => EnterpriseClass::Medium,
            ClassArg::None => EnterpriseClass::None,
        },
        udyam: args.udyam.as_ref().map(|u| u.trim().to_ascii_uppercase()),
        trader: args.trader.map(|t| match t {
            YesNo::Yes => true,
            YesNo::No => false,
        }),
        agreed_days: args.agreed_days,
    });
    store(&mut api, ledger, facts)
}

fn facts_of(api: &Api, ledger: LedgerId) -> anyhow::Result<Vec<MsmeFact>> {
    let all = api
        .msme_suppliers()
        .context("cannot read the MSME details")?;
    Ok(all
        .get(&ledger)
        .map_or_else(Vec::new, |h| h.facts().to_vec()))
}

fn store(api: &mut Api, ledger: LedgerId, facts: Vec<MsmeFact>) -> anyhow::Result<ExitCode> {
    let history = MsmeHistory::new(facts).map_err(|why| anyhow!(why))?;
    let done = api
        .set_msme_supplier(ledger, &history)
        .context("cannot save the MSME details")?;
    Ok(finish(done))
}

pub(crate) fn finish(out: Outcome<()>) -> ExitCode {
    match out {
        Outcome::Value(()) => ExitCode::SUCCESS,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            ExitCode::from(EXIT_COULD_NOT_RUN)
        }
    }
}

pub(crate) fn books_of(api: &Api) -> anyhow::Result<Books> {
    match api.books().context("cannot read the books")? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(anyhow!("{}: {}", u.what, u.reason)),
    }
}

pub(crate) fn ledger_named(books: &Books, name: &str) -> anyhow::Result<LedgerId> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.eq_ignore_ascii_case(name.trim()))
        .map(|l| l.id)
        .ok_or_else(|| anyhow!("there is no ledger named {name}"))
}
