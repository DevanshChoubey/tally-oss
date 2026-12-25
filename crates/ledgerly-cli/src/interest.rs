//! `ledgerly interest` (round s111): the interest settings of a ledger, kept in the company file.
//! The reports worked out from them are `ledgerly export analysis interest` and `ledgerly export
//! analysis ledger-interest`.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::Api;
use ledgerly_core::{
    Decimal, Outcome, Paise, Rate, RoundingRule, format::format_inr, round_rupees_to_paise,
};
use ledgerly_model::{
    InterestBalances, InterestBasis, InterestRate, InterestRounding, InterestRoundingMethod,
    InterestStyle, InterestTerms, RateStart,
};

use crate::msme::{books_of, finish, ledger_named};
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with the interest settings.
#[derive(Debug, Subcommand)]
pub(crate) enum InterestCmd {
    /// List the ledgers with interest settings (tab-separated): ledger, basis, balances, whether an
    /// amount added and one deducted count on their own day, the rates, the rounding, and the
    /// bills without interest.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Set a ledger's interest, replacing its settings.
    Set(SetArgs),
    /// Remove a ledger's interest settings.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The ledger.
        #[arg(long)]
        ledger: String,
    },
}

/// Arguments of `interest set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    /// The ledger.
    #[arg(long)]
    ledger: String,
    /// Work out interest on each bill instead of on the ledger's balance.
    #[arg(long)]
    bill_by_bill: bool,
    /// Which balances bear interest.
    #[arg(long, value_enum, default_value = "all")]
    balances: BalancesArg,
    /// Count an amount added (an invoice) on its own day.
    #[arg(long)]
    count_day_added: bool,
    /// Count an amount deducted (a receipt) on its own day.
    #[arg(long)]
    count_day_deducted: bool,
    /// A rate: PERCENT:STYLE, where STYLE is 30-day-month, calendar-month, 365-day-year or
    /// calendar-year, such as 18:365-day-year. Add :from=YYYY-MM-DD for a rate that starts on a
    /// date, or :past-due=N for one that starts N days after a bill's due date (1 is the day
    /// after it). Repeat for several rates.
    #[arg(long = "rate", required = true)]
    rates: Vec<String>,
    /// How each line's interest is rounded; left out, interest that is not whole paise is refused.
    #[arg(long, value_enum, requires = "round_to")]
    round: Option<RoundArg>,
    /// The amount in rupees to round to, such as 1 or 0.01.
    #[arg(long, requires = "round")]
    round_to: Option<Decimal>,
    /// A bill that bears no interest, such as one for interest charged earlier. Repeat for more.
    #[arg(long = "no-interest-on")]
    free_bills: Vec<String>,
}

/// Which balances bear interest.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum BalancesArg {
    /// Debit and credit balances.
    All,
    /// Debit balances only.
    Debit,
    /// Credit balances only.
    Credit,
}

/// How interest is rounded.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum RoundArg {
    /// To the nearest, a half upward.
    Normal,
    /// Upward.
    Upward,
    /// Downward.
    Downward,
}

/// The word of a style in `--rate`.
fn style_word(style: InterestStyle) -> &'static str {
    match style {
        InterestStyle::ThirtyDayMonth => "30-day-month",
        InterestStyle::CalendarMonth => "calendar-month",
        InterestStyle::Year365 => "365-day-year",
        InterestStyle::CalendarYear => "calendar-year",
    }
}

/// A rate as `--rate` writes it.
fn rate_text(rate: &InterestRate) -> String {
    let start = match rate.start {
        RateStart::Always => String::new(),
        RateStart::On(day) => format!(":from={day}"),
        RateStart::PastDue(days) => format!(":past-due={days}"),
    };
    format!(
        "{}:{}{start}",
        rate.percent.0.normalize(),
        style_word(rate.style)
    )
}

fn parse_rate(text: &str) -> anyhow::Result<InterestRate> {
    let bad = |why: &str| anyhow!("--rate {text}: {why}");
    let mut parts = text.splitn(3, ':');
    let percent = parts
        .next()
        .and_then(|p| p.trim().parse::<Decimal>().ok())
        .ok_or_else(|| bad("it starts with the percentage, such as 18"))?;
    let word = parts.next().map_or("", str::trim);
    let style = InterestStyle::ALL
        .into_iter()
        .find(|s| style_word(*s).eq_ignore_ascii_case(word))
        .ok_or_else(|| {
            bad(
                "after the percentage and a colon comes 30-day-month, calendar-month, \
                 365-day-year or calendar-year",
            )
        })?;
    let start = match parts.next().map(str::trim) {
        None => RateStart::Always,
        Some(start) => {
            if let Some(day) = start.strip_prefix("from=") {
                RateStart::On(parse_date("--rate", day)?)
            } else if let Some(days) = start.strip_prefix("past-due=") {
                RateStart::PastDue(
                    days.parse()
                        .map_err(|_| bad("the days are a whole number"))?,
                )
            } else {
                return Err(bad("it ends with from=YYYY-MM-DD or past-due=DAYS"));
            }
        }
    };
    Ok(InterestRate {
        start,
        percent: Rate(percent),
        style,
    })
}

/// `rupees` as paise; an amount with parts of a paisa is refused.
fn whole_paise(rupees: Decimal) -> anyhow::Result<Paise> {
    let paise = round_rupees_to_paise(rupees, RoundingRule::Truncate)
        .map_err(|e| anyhow!("--round-to: {e}"))?;
    if paise.to_rupees() == rupees {
        Ok(paise)
    } else {
        Err(anyhow!("--round-to {rupees}: give at most two decimals"))
    }
}

fn terms_of(args: &SetArgs) -> anyhow::Result<InterestTerms> {
    let rounding = match (args.round, args.round_to) {
        (Some(method), Some(limit)) => Some(InterestRounding {
            method: match method {
                RoundArg::Normal => InterestRoundingMethod::Normal,
                RoundArg::Upward => InterestRoundingMethod::Upward,
                RoundArg::Downward => InterestRoundingMethod::Downward,
            },
            limit: whole_paise(limit)?,
        }),
        (None, _) | (Some(_), None) => None,
    };
    Ok(InterestTerms {
        basis: if args.bill_by_bill {
            InterestBasis::Bills
        } else {
            InterestBasis::Balance
        },
        count_day_added: args.count_day_added,
        count_day_deducted: args.count_day_deducted,
        balances: match args.balances {
            BalancesArg::All => InterestBalances::All,
            BalancesArg::Debit => InterestBalances::Debit,
            BalancesArg::Credit => InterestBalances::Credit,
        },
        rates: args
            .rates
            .iter()
            .map(|r| parse_rate(r))
            .collect::<anyhow::Result<_>>()?,
        rounding,
        free_bills: args.free_bills.clone(),
    })
}

/// Runs `interest`.
pub(crate) fn run(cmd: &InterestCmd) -> anyhow::Result<ExitCode> {
    let (file, ledger, terms) = match cmd {
        InterestCmd::List { file } => return list(&open_company(file)?),
        InterestCmd::Set(args) => (&args.file, &args.ledger, Some(terms_of(args)?)),
        InterestCmd::Remove { file, ledger } => (file, ledger, None),
    };
    let mut api = open_company_for_changes(file)?;
    let id = ledger_named(&books_of(&api)?, ledger)?;
    let done = api
        .set_interest_terms(id, terms.as_ref())
        .context("cannot save the interest settings")?;
    Ok(finish(done))
}

/// The settings of a ledger, tab-separated.
fn settings_text(terms: &InterestTerms) -> String {
    let yes_no = |on: bool| if on { "yes" } else { "no" };
    let basis = match terms.basis {
        InterestBasis::Balance => "balance",
        InterestBasis::Bills => "bill by bill",
    };
    let balances = match terms.balances {
        InterestBalances::All => "all",
        InterestBalances::Debit => "debit",
        InterestBalances::Credit => "credit",
    };
    let rates: Vec<String> = terms.rates.iter().map(rate_text).collect();
    let rounding = terms.rounding.map_or_else(
        || "-".to_owned(),
        |r| {
            let method = match r.method {
                InterestRoundingMethod::Normal => "normal",
                InterestRoundingMethod::Upward => "upward",
                InterestRoundingMethod::Downward => "downward",
            };
            format!("{method} to {}", format_inr(r.limit))
        },
    );
    let free = if terms.free_bills.is_empty() {
        "-".to_owned()
    } else {
        // A name with a comma in it stands in quotes, so that it reads as one bill.
        let names = terms.free_bills.iter().map(|name| {
            if name.contains(',') {
                format!("\"{name}\"")
            } else {
                name.clone()
            }
        });
        names.collect::<Vec<_>>().join(", ")
    };
    [
        basis,
        balances,
        yes_no(terms.count_day_added),
        yes_no(terms.count_day_deducted),
        &rates.join(" "),
        &rounding,
        &free,
    ]
    .join("\t")
}

#[allow(clippy::print_stdout, reason = "the list is this command's output")]
fn list(api: &Api) -> anyhow::Result<ExitCode> {
    let ledgers = match api
        .interest_ledgers()
        .context("cannot read the interest settings")?
    {
        Outcome::Value(ledgers) => ledgers,
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            return Ok(ExitCode::from(EXIT_COULD_NOT_RUN));
        }
    };
    for ledger in ledgers {
        if let Some(terms) = &ledger.terms {
            println!("{}\t{}", ledger.name, settings_text(terms));
        }
    }
    Ok(ExitCode::SUCCESS)
}
