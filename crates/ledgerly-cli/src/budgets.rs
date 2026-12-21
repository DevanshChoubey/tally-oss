//! `ledgerly budget` and `ledgerly export budget-variance` (round s26): the company's budgets,
//! kept in the company file, and the Budget Variance written as CSV or XLSX. The variance is the
//! report engine's (`ledgerly_reports::budgets`), the same report the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{
    AnalysisKind, Api, Books, Budget, BudgetBasis, BudgetLine, BudgetTarget, CentreFigure,
    ExportFormat, ReportKind, default_report_params,
};
use ledgerly_core::{
    CostCentreId, Decimal, Outcome, Paise, Period, RoundingRule, SignedAmount,
    round_rupees_to_paise,
};

use crate::cost_centres::centre_named;
use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// What to do with budgets.
#[derive(Debug, Subcommand)]
pub(crate) enum BudgetCmd {
    /// List the budgets and their lines (tab-separated): a budget line is name, under, from, to;
    /// each of its lines follows, indented, as type, master, basis or figure, amount, Dr or Cr.
    List {
        /// The company file.
        file: PathBuf,
    },
    /// Create a budget with its Name, Under and Period of Budget, and no lines yet.
    Add {
        /// The company file.
        file: PathBuf,
        /// The budget's name.
        #[arg(long)]
        name: String,
        /// The budget it is under, by name; Primary when left out.
        #[arg(long)]
        under: Option<String>,
        /// First day of the Period of Budget (YYYY-MM-DD).
        #[arg(long)]
        from: String,
        /// Last day of the Period of Budget (YYYY-MM-DD).
        #[arg(long)]
        to: String,
    },
    /// Set the budget of one group, ledger or cost centre, replacing the one set before.
    Set(SetArgs),
    /// Remove a budget.
    Remove {
        /// The company file.
        file: PathBuf,
        /// The budget's name.
        #[arg(long)]
        name: String,
    },
}

/// The Type of Budget of a group or ledger.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum BasisArg {
    /// On Closing Balance.
    ClosingBalance,
    /// On Nett Transactions.
    NettTransactions,
}

/// The figure of a cost centre's budget.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FigureArg {
    /// Expenses.
    Expenses,
    /// Income.
    Income,
    /// Closing Balance.
    ClosingBalance,
}

/// Debit or credit.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SideArg {
    /// Debit.
    Dr,
    /// Credit.
    Cr,
}

/// Arguments of `budget set`.
#[derive(Debug, Args)]
pub(crate) struct SetArgs {
    /// The company file.
    file: PathBuf,
    /// The budget, by name.
    #[arg(long)]
    budget: String,
    /// The group budgeted, by name.
    #[arg(long, conflicts_with_all = ["ledger", "cost_centre"])]
    group: Option<String>,
    /// The ledger budgeted, by name.
    #[arg(long, conflicts_with_all = ["group", "cost_centre"])]
    ledger: Option<String>,
    /// The cost centre budgeted, by name.
    #[arg(long, conflicts_with_all = ["group", "ledger"])]
    cost_centre: Option<String>,
    /// The cost category of `--cost-centre`, by name. Needed when centres of that name are in more
    /// than one category (a centre's name is unique only within its category).
    #[arg(long, requires = "cost_centre")]
    category: Option<String>,
    /// The Type of Budget of a group or ledger.
    #[arg(long = "type")]
    basis: Option<BasisArg>,
    /// The figure of a cost centre's budget.
    #[arg(long)]
    figure: Option<FigureArg>,
    /// The amount in rupees, at most two places (for example 25000.50).
    #[arg(long)]
    amount: String,
    /// Dr or Cr.
    #[arg(long)]
    side: SideArg,
}

/// Arguments of `export budget-variance`.
#[derive(Debug, Args)]
pub(crate) struct VarianceArgs {
    /// The company file.
    file: PathBuf,
    /// The budget, by name.
    #[arg(long)]
    budget: String,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); balances are as on this day.
    #[arg(long)]
    to: String,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
    /// Write the Trial Balance with the budget's Budget, Actuals and Budget Variance columns
    /// instead of the Budget Variance.
    #[arg(long, conflicts_with = "group")]
    trial_balance: bool,
    /// Write the Group Summary of this group (by name) with the budget's columns instead.
    #[arg(long)]
    group: Option<String>,
}

/// Rupees with at most two places, as paise; never negative.
fn parse_rupees(text: &str) -> anyhow::Result<Paise> {
    let value = Decimal::from_str(text.trim())
        .map_err(|e| anyhow!("--amount must be a number in rupees ({e})"))?;
    if value.is_sign_negative() {
        return Err(anyhow!(
            "--amount must not be negative; give the side with --side"
        ));
    }
    if value.round_dp(2) != value {
        return Err(anyhow!("--amount has more than two places"));
    }
    round_rupees_to_paise(value, RoundingRule::Truncate)
        .map_err(|_| anyhow!("--amount is too large"))
}

fn period_of(from: &str, to: &str) -> anyhow::Result<Period> {
    Period::new(parse_date("--from", from)?, parse_date("--to", to)?)
        .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))
}

fn books_of(api: &Api) -> anyhow::Result<Books> {
    match api.books().context("cannot read the books")? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(anyhow!("{}: {}", u.what, u.reason)),
    }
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

/// A cost centre's name, with its category when another category has a centre of that name.
fn centre_text(books: &Books, id: CostCentreId) -> String {
    let centres = &books.masters.cost_centres;
    let Some(centre) = centres.get(&id) else {
        return format!("cost centre {}", id.0);
    };
    let shared = centres
        .values()
        .any(|c| c.id != id && c.name.eq_ignore_ascii_case(&centre.name));
    match books.masters.cost_categories.get(&centre.category) {
        Some(category) if shared => format!("{} ({})", centre.name, category.name),
        Some(_) | None => centre.name.clone(),
    }
}

/// The line `budget set` asks for.
fn line_of(books: &Books, a: &SetArgs) -> anyhow::Result<BudgetLine> {
    let amount = parse_rupees(&a.amount)?;
    let amount = match a.side {
        SideArg::Dr => SignedAmount::dr(amount),
        SideArg::Cr => SignedAmount::cr(amount),
    };
    let basis = || match a.basis {
        Some(BasisArg::ClosingBalance) => Ok(BudgetBasis::ClosingBalance),
        Some(BasisArg::NettTransactions) => Ok(BudgetBasis::NettTransactions),
        None => Err(anyhow!("a group or ledger budget needs --type")),
    };
    let named = |what: &str, name: &str| anyhow!("there is no {what} named {name}");
    let target = if let Some(name) = &a.group {
        let group = books
            .masters
            .groups
            .values()
            .find(|g| g.name.eq_ignore_ascii_case(name))
            .map(|g| g.id)
            .ok_or_else(|| named("group", name))?;
        BudgetTarget::Group {
            group,
            basis: basis()?,
        }
    } else if let Some(name) = &a.ledger {
        let ledger = books
            .masters
            .ledgers
            .values()
            .find(|l| l.name.eq_ignore_ascii_case(name))
            .map(|l| l.id)
            .ok_or_else(|| named("ledger", name))?;
        BudgetTarget::Ledger {
            ledger,
            basis: basis()?,
        }
    } else if let Some(name) = &a.cost_centre {
        let centre = centre_named(books, name, a.category.as_deref())?;
        let figure = match a.figure {
            Some(FigureArg::Expenses) => CentreFigure::Expenses,
            Some(FigureArg::Income) => CentreFigure::Income,
            Some(FigureArg::ClosingBalance) => CentreFigure::ClosingBalance,
            None => return Err(anyhow!("a cost centre budget needs --figure")),
        };
        BudgetTarget::CostCentre { centre, figure }
    } else {
        return Err(anyhow!("give one of --group, --ledger or --cost-centre"));
    };
    Ok(BudgetLine { target, amount })
}

/// One budget and its lines, as `budget list` prints them.
fn print_budget(books: &Books, b: &Budget) {
    println!(
        "{}\t{}\t{}\t{}",
        b.name,
        b.under.as_deref().unwrap_or("Primary"),
        b.period.from(),
        b.period.to()
    );
    for line in &b.lines {
        let (what, master, how) = match line.target {
            BudgetTarget::Group { group, basis } => (
                "group",
                books
                    .masters
                    .groups
                    .get(&group)
                    .map_or_else(|| format!("group {}", group.0), |g| g.name.clone()),
                basis.label(),
            ),
            BudgetTarget::Ledger { ledger, basis } => (
                "ledger",
                books
                    .masters
                    .ledgers
                    .get(&ledger)
                    .map_or_else(|| format!("ledger {}", ledger.0), |l| l.name.clone()),
                basis.label(),
            ),
            BudgetTarget::CostCentre { centre, figure } => {
                ("cost centre", centre_text(books, centre), figure.label())
            }
        };
        println!(
            "\t{what}\t{master}\t{how}\t{}\t{:?}",
            line.amount.amount.to_rupees(),
            line.amount.side
        );
    }
}

/// Runs `budget`.
pub(crate) fn run(cmd: &BudgetCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        BudgetCmd::List { file } => {
            let api = open_company(file)?;
            let books = books_of(&api)?;
            for b in api.budgets().context("cannot read the budgets")? {
                print_budget(&books, &b);
            }
            Ok(ExitCode::SUCCESS)
        }
        BudgetCmd::Add {
            file,
            name,
            under,
            from,
            to,
        } => {
            let period = period_of(from, to)?;
            let mut api = open_company_for_changes(file)?;
            Ok(finish(
                api.add_budget(name, under.as_deref(), period)
                    .context("cannot create the budget")?,
            ))
        }
        BudgetCmd::Set(a) => {
            let mut api = open_company_for_changes(&a.file)?;
            let line = line_of(&books_of(&api)?, a)?;
            Ok(finish(
                api.set_budget_line(&a.budget, line)
                    .context("cannot set the budget")?,
            ))
        }
        BudgetCmd::Remove { file, name } => {
            let mut api = open_company_for_changes(file)?;
            Ok(finish(
                api.remove_budget(name)
                    .context("cannot remove the budget")?,
            ))
        }
    }
}

/// Runs `export budget-variance`.
pub(crate) fn run_variance(args: &VarianceArgs) -> anyhow::Result<ExitCode> {
    let period = period_of(&args.from, &args.to)?;
    let format = ExportFormat::from_path(&args.out)
        .ok_or_else(|| anyhow!("--out must name a .csv or .xlsx file"))?;
    let api = open_company(&args.file)?;
    let books = books_of(&api)?;
    let kind = if let Some(name) = &args.group {
        let group = books
            .masters
            .groups
            .values()
            .find(|g| g.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| anyhow!("there is no group named {name}"))?;
        AnalysisKind::GroupSummaryBudget(group.id, args.budget.clone())
    } else if args.trial_balance {
        AnalysisKind::TrialBalanceBudget(args.budget.clone())
    } else {
        AnalysisKind::BudgetVariance(args.budget.clone())
    };
    let kind = ReportKind::Analysis(kind);
    let mut params = default_report_params(kind, &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    Ok(finish(
        api.export_report(&params, format, &args.out)
            .context("the budget variance failed")?,
    ))
}
