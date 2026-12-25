//! `ledgerly cost-class` (round s111): the cost centre classes of a company, and the parts of an
//! amount by one of them.

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::Subcommand;
use ledgerly_api::{Api, Books, CostClass, CostClassPart, split_by_cost_class};
use ledgerly_core::{Decimal, Outcome, RoundingRule, round_rupees_to_paise};

use crate::statements::one_named;
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes};

/// What to do with the cost centre classes.
#[derive(Debug, Subcommand)]
pub(crate) enum CostClassCmd {
    /// List the classes (tab-separated): class, cost centre, percentage.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Save a class, in place of the class of that name if there is one.
    Set {
        /// The company file.
        file: PathBuf,
        /// The class name.
        #[arg(long)]
        name: String,
        /// A cost centre and its percentage of the line, as `Marketing=50`; once for each centre.
        /// The percentages of each cost category must come to 100.
        #[arg(long = "part", required = true)]
        parts: Vec<String>,
    },
    /// Remove a class. The vouchers it was used on keep their cost centres.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The class name.
        #[arg(long)]
        name: String,
    },
    /// Print the part of an amount each cost centre of a class takes. A part that is not a whole
    /// number of paise is refused.
    Split {
        /// The company file.
        file: PathBuf,
        /// The class name.
        #[arg(long)]
        name: String,
        /// The amount in rupees.
        #[arg(long)]
        amount: String,
    },
}

/// Runs `cost-class`.
pub(crate) fn run(cmd: &CostClassCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        CostClassCmd::List { file } => list(&open_company(file)?),
        CostClassCmd::Set { file, name, parts } => {
            let mut api = open_company_for_changes(file)?;
            let books = books_of(&api)?;
            let parts = parts.iter().map(|p| part_of(&books, p));
            let class = CostClass {
                name: name.clone(),
                parts: parts.collect::<anyhow::Result<_>>()?,
            };
            let old = found(&api, name)?.map(|c| c.name);
            Ok(finish(
                api.set_cost_class(old.as_deref(), class)
                    .context("cannot save the class")?,
            ))
        }
        CostClassCmd::Remove { file, name } => {
            let mut api = open_company_for_changes(file)?;
            Ok(finish(
                api.remove_cost_class(name)
                    .context("cannot remove the class")?,
            ))
        }
        CostClassCmd::Split { file, name, amount } => split(&open_company(file)?, name, amount),
    }
}

#[allow(clippy::print_stdout, reason = "the list is this command's output")]
fn list(api: &Api) -> anyhow::Result<ExitCode> {
    for class in api.cost_classes().context("cannot read the classes")? {
        for part in &class.parts {
            println!(
                "{}\t{}\t{}",
                class.name,
                part.name,
                part.percent.normalize()
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::print_stdout, reason = "the parts are this command's output")]
fn split(api: &Api, name: &str, amount: &str) -> anyhow::Result<ExitCode> {
    let class = found(api, name)?.ok_or_else(|| anyhow!("there is no class named {name}"))?;
    let bad = || anyhow!("--amount {amount} is not an amount in rupees with at most two places");
    let rupees = Decimal::from_str(&amount.trim().replace(',', "")).map_err(|_| bad())?;
    if rupees.is_sign_negative() || rupees.round_dp(2) != rupees {
        return Err(bad());
    }
    let whole = round_rupees_to_paise(rupees, RoundingRule::Truncate).map_err(|_| bad())?;
    let books = books_of(api)?;
    match split_by_cost_class(&books.masters, &class, whole) {
        Outcome::Value(parts) => {
            for (part, given) in class.parts.iter().zip(parts) {
                println!("{}\t{}", part.name, given.amount.to_rupees());
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => Ok(finish(Outcome::Unsupported(u))),
    }
}

fn found(api: &Api, name: &str) -> anyhow::Result<Option<CostClass>> {
    let mut classes = api
        .cost_classes()
        .context("cannot read the classes")?
        .into_iter();
    Ok(classes.find(|c| c.name.eq_ignore_ascii_case(name.trim())))
}

/// `Marketing=50` as a part of a class.
fn part_of(books: &Books, text: &str) -> anyhow::Result<CostClassPart> {
    let bad = || anyhow!("--part {text} is not a cost centre and its percentage, as Marketing=50");
    let (name, percent) = text.rsplit_once('=').ok_or_else(bad)?;
    let centres = books.masters.cost_centres.values();
    let centre = one_named(
        "cost centre",
        name.trim(),
        centres.map(|c| (c.id, c.name.as_str())),
    )?;
    let stored = books.masters.cost_centres.get(&centre);
    Ok(CostClassPart {
        centre,
        name: stored.map_or_else(String::new, |c| c.name.clone()),
        percent: Decimal::from_str(percent.trim().trim_end_matches('%')).map_err(|_| bad())?,
    })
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

fn books_of(api: &Api) -> anyhow::Result<Books> {
    match api.books().context("cannot read the books")? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(anyhow!("{}: {}", u.what, u.reason)),
    }
}
