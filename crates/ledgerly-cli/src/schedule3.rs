//! `ledgerly schedule3` (round s111): the Schedule III head of each group, ledger and stock group,
//! and the part of a balance under another head on a date, kept in the company file. The
//! statements made from them are `ledgerly export schedule3-balance-sheet` and
//! `ledgerly export schedule3-profit-and-loss`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand};
use ledgerly_api::schedule3_form::{Head, Part, Target};
use ledgerly_api::{Api, Books};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};

use crate::statements::{ledger_named, one_named};
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with the Schedule III heads.
#[derive(Debug, Subcommand)]
pub(crate) enum Schedule3Cmd {
    /// List the words `--head` takes, each with its line of the Schedule.
    Heads,
    /// List every choice made (tab-separated): kind, name, date of a part, head, amount of a part.
    /// What is not listed is unmapped.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Choose the head of a group, a ledger, a stock group or the stock in no stock group.
    Set(SetArgs),
    /// State the part of a ledger's balance on a date that stands under another head, such as
    /// the part of a loan due within twelve months.
    Part(PartArgs),
}

/// What a head is chosen for.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub(crate) struct Whose {
    /// A group: every ledger in it and under it without a nearer choice.
    #[arg(long)]
    group: Option<String>,
    /// One ledger.
    #[arg(long)]
    ledger: Option<String>,
    /// A stock group, for its opening and closing stock in the Statement of Profit and Loss.
    #[arg(long)]
    stock_group: Option<String>,
    /// The stock no stock group's choice covers, and stock kept on ledgers.
    #[arg(long)]
    other_stock: bool,
}

/// Arguments of `schedule3 set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    #[command(flatten)]
    whose: Whose,
    /// The head, a word of `ledgerly schedule3 heads`; left out, the choice is taken back.
    #[arg(long)]
    head: Option<String>,
}

/// Arguments of `schedule3 part`.
#[derive(Debug, Args)]
pub(crate) struct PartArgs {
    /// The company file.
    file: PathBuf,
    /// The ledger.
    #[arg(long)]
    ledger: String,
    /// The balance sheet date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
    /// The head the part stands under; left out, what was stated is taken back.
    #[arg(long, requires = "amount")]
    head: Option<String>,
    /// The part, in rupees; 0 says there is none.
    #[arg(long, requires = "head")]
    amount: Option<String>,
}

/// Runs `schedule3`.
#[allow(clippy::print_stdout, reason = "the lists are this command's output")]
pub(crate) fn run(cmd: &Schedule3Cmd) -> anyhow::Result<ExitCode> {
    match cmd {
        Schedule3Cmd::Heads => {
            for head in Head::ALL {
                println!("{}\t{}", head.code(), head.label());
            }
            Ok(ExitCode::SUCCESS)
        }
        Schedule3Cmd::List { file } => list(&open_company(file)?),
        Schedule3Cmd::Set(args) => {
            let head = args.head.as_deref().map(head_named).transpose()?;
            let mut api = open_company_for_changes(&args.file)?;
            let target = target_of(&books_of(&api)?, &args.whose)?;
            let done = api
                .set_schedule3_head(target, head)
                .context("cannot save the Schedule III head")?;
            Ok(finish(done))
        }
        Schedule3Cmd::Part(args) => {
            let on = parse_date("--on", &args.on)?;
            let part = match (&args.head, &args.amount) {
                (Some(head), Some(amount)) => Some(Part {
                    head: head_named(head)?,
                    amount: rupees(amount)?,
                }),
                (None, _) | (_, None) => None,
            };
            let mut api = open_company_for_changes(&args.file)?;
            let ledger = ledger_named(&books_of(&api)?, &args.ledger)?;
            let done = api
                .set_schedule3_part(ledger, on, part)
                .context("cannot save the part of the balance")?;
            Ok(finish(done))
        }
    }
}

#[allow(clippy::print_stdout, reason = "the list is this command's output")]
fn list(api: &Api) -> anyhow::Result<ExitCode> {
    let books = books_of(api)?;
    let mapping = match api
        .schedule3_heads()
        .context("cannot read the Schedule III heads")?
    {
        Outcome::Value(mapping) => mapping,
        Outcome::Unsupported(u) => return Err(anyhow!("{}: {}", u.what, u.reason)),
    };
    let m = &books.masters;
    let ledger = |id| m.ledgers.get(id).map_or("", |l| l.name.as_str());
    for (target, head) in &mapping.heads {
        let (kind, name) = match target {
            Target::Group(id) => ("group", m.groups.get(id).map_or("", |g| g.name.as_str())),
            Target::Ledger(id) => ("ledger", ledger(id)),
            Target::StockGroup(id) => (
                "stock group",
                m.stock_groups.get(id).map_or("", |g| g.name.as_str()),
            ),
            Target::AllStock => ("other stock", "-"),
        };
        println!("{kind}\t{name}\t-\t{}\t-", head.code());
    }
    for ((id, on), part) in &mapping.parts {
        let amount = format_inr(part.amount);
        println!("part\t{}\t{on}\t{}\t{amount}", ledger(id), part.head.code());
    }
    Ok(ExitCode::SUCCESS)
}

fn head_named(word: &str) -> anyhow::Result<Head> {
    Head::from_code(word.trim())
        .ok_or_else(|| anyhow!("{word} is not a head; `ledgerly schedule3 heads` lists them"))
}

fn target_of(books: &Books, whose: &Whose) -> anyhow::Result<Target> {
    let m = &books.masters;
    if let Some(name) = &whose.group {
        let groups = m.groups.values().map(|g| (g.id, g.name.as_str()));
        return Ok(Target::Group(one_named("group", name, groups)?));
    }
    if let Some(name) = &whose.ledger {
        return Ok(Target::Ledger(ledger_named(books, name)?));
    }
    if let Some(name) = &whose.stock_group {
        let groups = m.stock_groups.values().map(|g| (g.id, g.name.as_str()));
        return Ok(Target::StockGroup(one_named("stock group", name, groups)?));
    }
    Ok(Target::AllStock)
}

/// Rupees with at most two places, as paise.
fn rupees(text: &str) -> anyhow::Result<Paise> {
    let bad = || anyhow!("--amount {text} is not an amount in rupees with at most two places");
    let value = Decimal::from_str(&text.trim().replace(',', "")).map_err(|_| bad())?;
    if value.is_sign_negative() || value.round_dp(2) != value {
        return Err(bad());
    }
    round_rupees_to_paise(value, RoundingRule::Truncate).map_err(|_| bad())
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
