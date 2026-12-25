//! `ledgerly export analysis` (round s26): the analysis reports written as CSV or XLSX. The figures
//! are the report engine's (`ledgerly_reports::analysis`), the same reports the screen shows.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, ValueEnum};
use ledgerly_api::{
    AnalysisKind, Books, CurrencyStatement, ExportFormat, ReportKind, default_report_params,
};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Period, Rate};

use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date};

/// Which analysis report to write.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum AnalysisReport {
    /// Ratio Analysis: the principal groups and the principal ratios for the period, balances as
    /// on its last day.
    RatioAnalysis,
    /// Cash Flow: the inflow, outflow and nett flow of cash and bank for each month.
    CashFlow,
    /// Cash Flow Summary: the period's cash in and out by group.
    CashFlowSummary,
    /// Cash Flow Projection: the bank balance expected for each month from `--to` to the end of its
    /// financial year, from the bills falling due.
    CashFlowProjection,
    /// Cash Flow Projection with the cash account and the overdue bills in it.
    CashFlowProjectionAll,
    /// Funds Flow: the working capital before and after each month and its movement.
    FundsFlow,
    /// Funds Flow Summary: the period's sources and applications of funds.
    FundsFlowSummary,
    /// MSME Supplier Dues: the bills of micro and small suppliers with the last day to pay under
    /// MSMED Act s.15, when they were paid, the days late, and what is unpaid on the last day.
    MsmeDues,
    /// MSME Year-end Disallowance: what a closed financial year may not deduct because it was not
    /// paid to a micro or small supplier in time. The period must be the whole year.
    MsmeYearEnd,
    /// MSME Interest on Late Payment: the compound interest of MSMED Act s.16 for the whole months
    /// a micro or small supplier was paid late, at three times the bank rates entered with
    /// `ledgerly msme bank-rate`.
    MsmeInterest,
    /// MSME Deductions on Payment: what an earlier year could not deduct and this financial year
    /// can, because it was paid in it. The period must be the whole year.
    MsmePaidLater,
    /// Parties Over Credit Limit: the parties past their credit limit, or with overdue bills
    /// where that is checked, on the last day.
    CreditLimits,
    /// Interest Receivable and Payable: every ledger with interest settings (`ledgerly interest
    /// set`), its closing balance and the interest it bears for the period.
    Interest,
    /// Ledger Interest: the workings of the interest of the ledger `--ledger` names.
    LedgerInterest,
    /// The Trial Balance in the currency `--currency` names, at `--rate` rupees for one.
    TrialBalanceInCurrency,
    /// The Balance Sheet in the currency `--currency` names, at `--rate` rupees for one.
    BalanceSheetInCurrency,
    /// The Profit & Loss A/c in the currency `--currency` names, at `--rate` rupees for one.
    ProfitAndLossInCurrency,
    /// Cash/Bank Summary: every cash, bank and bank overdraft ledger with its opening balance,
    /// debits, credits and closing balance.
    CashBankBook,
}

impl AnalysisReport {
    /// The report's kind; `ledger` is the one `--ledger` names, which only Ledger Interest takes.
    ///
    /// # Errors
    /// When an argument the report needs is missing, or one is given that it does not take.
    fn kind(
        self,
        ledger: Option<LedgerId>,
        currency: Option<(CurrencyId, Rate)>,
    ) -> anyhow::Result<AnalysisKind> {
        let in_currency = |statement| match currency {
            Some((id, rate)) => Ok(AnalysisKind::InCurrency(statement, id, rate)),
            None => Err(anyhow!("the report needs --currency and --rate")),
        };
        let takes_currency = matches!(
            self,
            AnalysisReport::TrialBalanceInCurrency
                | AnalysisReport::BalanceSheetInCurrency
                | AnalysisReport::ProfitAndLossInCurrency
        );
        if currency.is_some() && !takes_currency {
            return Err(anyhow!(
                "--currency and --rate go with the statements in a currency only"
            ));
        }
        if ledger.is_some() && !matches!(self, AnalysisReport::LedgerInterest) {
            return Err(anyhow!("--ledger goes with ledger-interest only"));
        }
        Ok(match self {
            AnalysisReport::RatioAnalysis => AnalysisKind::RatioAnalysis,
            AnalysisReport::CashFlow => AnalysisKind::CashFlow,
            AnalysisReport::CashFlowSummary => AnalysisKind::CashFlowSummary,
            AnalysisReport::CashFlowProjection => AnalysisKind::CashFlowProjection {
                cash: false,
                overdue: false,
            },
            AnalysisReport::CashFlowProjectionAll => AnalysisKind::CashFlowProjection {
                cash: true,
                overdue: true,
            },
            AnalysisReport::FundsFlow => AnalysisKind::FundsFlow,
            AnalysisReport::FundsFlowSummary => AnalysisKind::FundsFlowSummary,
            AnalysisReport::MsmeDues => AnalysisKind::MsmeDues,
            AnalysisReport::MsmeYearEnd => AnalysisKind::MsmeYearEnd,
            AnalysisReport::MsmeInterest => AnalysisKind::MsmeInterest,
            AnalysisReport::MsmePaidLater => AnalysisKind::MsmePaidLater,
            AnalysisReport::CreditLimits => AnalysisKind::CreditLimits,
            AnalysisReport::CashBankBook => AnalysisKind::CashBankBook,
            AnalysisReport::Interest => AnalysisKind::Interest,
            AnalysisReport::LedgerInterest => AnalysisKind::LedgerInterest(
                ledger.ok_or_else(|| anyhow!("ledger-interest needs --ledger"))?,
            ),
            AnalysisReport::TrialBalanceInCurrency => in_currency(CurrencyStatement::TrialBalance)?,
            AnalysisReport::BalanceSheetInCurrency => in_currency(CurrencyStatement::BalanceSheet)?,
            AnalysisReport::ProfitAndLossInCurrency => {
                in_currency(CurrencyStatement::ProfitAndLoss)?
            }
        })
    }
}

/// Arguments of `export analysis`.
#[derive(Debug, Args)]
pub(crate) struct AnalysisArgs {
    /// The report.
    report: AnalysisReport,
    /// The company file.
    file: PathBuf,
    /// First day of the period (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the period (YYYY-MM-DD); balances are as on this day.
    #[arg(long)]
    to: String,
    /// The ledger, for ledger-interest.
    #[arg(long)]
    ledger: Option<String>,
    /// The currency's ISO code or symbol, for a statement in a currency.
    #[arg(long, requires = "rate")]
    currency: Option<String>,
    /// The rate of exchange: rupees for one unit of the currency.
    #[arg(long, requires = "currency")]
    rate: Option<Decimal>,
    /// The file to write; `.csv` or `.xlsx`. Written whole or not at all.
    #[arg(long)]
    out: PathBuf,
}

/// The currency whose ISO code, name or symbol is `name`.
fn currency_named(books: &Books, name: &str) -> anyhow::Result<CurrencyId> {
    let name = name.trim();
    books
        .masters
        .currencies
        .values()
        .find(|c| {
            c.symbol == name
                || c.iso_code.eq_ignore_ascii_case(name)
                || c.formal_name.eq_ignore_ascii_case(name)
        })
        .map(|c| c.id)
        .ok_or_else(|| anyhow!("there is no currency {name}; create it first"))
}

/// Runs `export analysis`.
pub(crate) fn run(args: &AnalysisArgs) -> anyhow::Result<ExitCode> {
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
    let ledger = args
        .ledger
        .as_deref()
        .map(|name| crate::msme::ledger_named(&books, name))
        .transpose()?;
    let currency = match (&args.currency, args.rate) {
        (Some(name), Some(rate)) => Some((currency_named(&books, name)?, Rate(rate))),
        (None, _) | (Some(_), None) => None,
    };
    let kind = args.report.kind(ledger, currency)?;
    let mut params = default_report_params(ReportKind::Analysis(kind), &books)
        .map_err(|e| anyhow!("cannot work out the report period ({e})"))?;
    params.period = period;
    params.as_of = period.to();
    match api
        .export_report(&params, format, &args.out)
        .context("the analysis report failed")?
    {
        Outcome::Value(()) => Ok(ExitCode::SUCCESS),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}
