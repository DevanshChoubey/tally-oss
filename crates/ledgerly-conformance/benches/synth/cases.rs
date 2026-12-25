//! The reports of round s111 over the [`super::rich`] books, each with the older report nearest to
//! it, as closures the benchmark times and a test can run.

use ledgerly_core::{Date, Outcome, Paise, Period, Rate};
use ledgerly_model::{Books, InterestBasis, Scenario};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::balance_sheet::balance_sheet;
use ledgerly_reports::cash_bank_book::cash_bank_book;
use ledgerly_reports::cash_flow_projection::cash_flow_projection;
use ledgerly_reports::credit_limits::credit_limits;
use ledgerly_reports::in_currency::{CurrencyStatement, base_params, in_currency};
use ledgerly_reports::interest::interest_receivable_payable;
use ledgerly_reports::layouts::{Columnar, ColumnarDetail, ReportLayout, RestColumns};
use ledgerly_reports::ledger::ledger_vouchers;
use ledgerly_reports::msme::dues::msme_dues;
use ledgerly_reports::msme::interest::msme_interest;
use ledgerly_reports::msme::paid_later::msme_paid_later;
use ledgerly_reports::msme::year_end::YearEndInput;
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::registers::register;
use ledgerly_reports::schedule3::{
    Account, EarlierSheet, Facts, Previous, schedule3_profit, schedule3_sheet,
};
use ledgerly_reports::trial_balance::trial_balance;
use ledgerly_reports::{ColumnSpec, Detail, Report, ReportError, ReportKind, ReportParams};
use ledgerly_stock::StockValuation;

use super::rich::{
    DOLLAR, TYPE_MEMO, bank_rates, december, interest_terms, msme_facts, schedule3_mapping,
};
use super::{
    BTreeMap, BTreeSet, BaseVoucherKind, FinancialYear, LEDGER_CASH, Shape, SynthError,
    TYPE_RECEIPT, Voucher, fy_end, report_params,
};

/// The answer of a report.
pub(crate) type Answer = Result<Outcome<Report>, ReportError>;
/// A report ready to run, with its name in the benchmark.
pub(crate) type Case<'a> = (&'static str, Box<dyn Fn() -> Answer + 'a>);

fn params(kind: ReportKind) -> Result<ReportParams, SynthError> {
    report_params(kind, Detail::Detailed)
}

fn analysis(kind: AnalysisKind) -> Result<ReportParams, SynthError> {
    params(ReportKind::Analysis(kind))
}

fn no_stock() -> Outcome<Vec<StockValuation>> {
    Outcome::Value(Vec::new())
}

/// The value inside; the statements read here are never refused.
fn value(answer: Answer) -> Result<Report, ReportError> {
    match answer? {
        Outcome::Value(report) => Ok(report),
        Outcome::Unsupported(u) => Err(ReportError::NotFound { what: u.reason }),
    }
}

fn outstandings<'a>(books: &'a Books, out: &mut Vec<Case<'a>>) -> Result<(), SynthError> {
    let layouts = [
        ("outstandings_by_due_date", ColumnSpec::Single),
        (
            "outstandings_by_bill_date",
            ColumnSpec::Layout(ReportLayout::AgeByBillDate),
        ),
    ];
    for (name, columns) in layouts {
        let p = ReportParams {
            columns,
            ..params(ReportKind::Outstanding { receivable: true })?
        };
        out.push((name, Box::new(move || outstanding(books, &p, true))));
    }
    let projection = AnalysisKind::CashFlowProjection {
        cash: true,
        overdue: true,
    };
    // A day inside the year, so that there are months left to project.
    let p = ReportParams {
        as_of: december()?.to(),
        ..analysis(projection)?
    };
    out.push((
        "cash_flow_projection",
        Box::new(move || cash_flow_projection(books, &p, true, true)),
    ));
    let p = analysis(AnalysisKind::CreditLimits)?;
    out.push((
        "credit_limits",
        Box::new(move || credit_limits(books, &p, &BTreeSet::new())),
    ));
    Ok(())
}

fn registers<'a>(books: &'a Books, out: &mut Vec<Case<'a>>) -> Result<(), SynthError> {
    let sales = BaseVoucherKind::Sales;
    let year = params(ReportKind::Register(sales))?.period;
    let columnar = ColumnSpec::Layout(ReportLayout::Columnar(Columnar {
        picked: Vec::new(),
        rest: RestColumns::Each,
        details: ColumnarDetail::ALL.to_vec(),
    }));
    let extract = ColumnSpec::Layout(ReportLayout::Extract);
    let names = [
        ("register_list_month", ColumnSpec::Single, december()?),
        ("register_columnar_month", columnar.clone(), december()?),
        ("register_extract_month", extract.clone(), december()?),
        ("register_list_year", ColumnSpec::Single, year),
        ("register_columnar_year", columnar, year),
        ("register_extract_year", extract, year),
    ];
    for (name, columns, period) in names {
        let p = ReportParams {
            columns,
            period,
            as_of: period.to(),
            ..params(ReportKind::Register(sales))?
        };
        out.push((name, Box::new(move || register(books, &p, sales))));
    }
    Ok(())
}

fn interest_and_msme<'a>(
    books: &'a Books,
    shape: Shape,
    out: &mut Vec<Case<'a>>,
) -> Result<(), SynthError> {
    for (name, basis) in [
        ("interest_on_balances", InterestBasis::Balance),
        ("interest_bill_by_bill", InterestBasis::Bills),
    ] {
        let p = analysis(AnalysisKind::Interest)?;
        let terms = interest_terms(books, basis);
        out.push((
            name,
            Box::new(move || interest_receivable_payable(books, &p, &terms)),
        ));
    }
    let p = analysis(AnalysisKind::MsmeDues)?;
    let facts = msme_facts(shape)?;
    out.push(("msme_dues", Box::new(move || msme_dues(books, &p, &facts))));
    let p = analysis(AnalysisKind::MsmeInterest)?;
    let (facts, rates) = (msme_facts(shape)?, bank_rates()?);
    out.push((
        "msme_interest",
        Box::new(move || msme_interest(books, &p, &facts, &rates)),
    ));
    let p = analysis(AnalysisKind::MsmePaidLater)?;
    let (facts, today) = (msme_facts(shape)?, fy_end()?);
    out.push((
        "msme_deductions_on_payment",
        Box::new(move || {
            let credit = |_: &Voucher| Outcome::Value(Paise::ZERO);
            let input = YearEndInput {
                facts: &facts,
                today,
                credit: &credit,
            };
            msme_paid_later(books, &p, &input)
        }),
    ));
    Ok(())
}

/// Both Schedule III statements with the previous year, from the statements the API reads.
fn schedule3<'a>(
    books: &'a Books,
    shape: Shape,
    out: &mut Vec<Case<'a>>,
) -> Result<(), SynthError> {
    let last_year = FinancialYear::april(2024)?.period()?;
    let (mapping, suppliers) = (schedule3_mapping(books), msme_facts(shape)?);
    let p = analysis(AnalysisKind::Schedule3BalanceSheet)?;
    out.push((
        "schedule3_balance_sheet",
        Box::new(move || {
            let sheet = |on: Date| {
                let of = ReportParams {
                    kind: ReportKind::BalanceSheet,
                    as_of: on,
                    ..p.clone()
                };
                value(balance_sheet(books, &of, &no_stock()))
            };
            let (now, then) = (sheet(p.as_of)?, sheet(last_year.to())?);
            let facts = Facts {
                mapping: &mapping,
                suppliers: &BTreeMap::new(),
            };
            let before = Previous::Given((last_year.to(), EarlierSheet::Sheet(&then)));
            schedule3_sheet(books, &p, &facts, &now, &before)
        }),
    ));
    let mapping = schedule3_mapping(books);
    let p = analysis(AnalysisKind::Schedule3ProfitAndLoss)?;
    out.push((
        "schedule3_profit_and_loss",
        Box::new(move || {
            let account = |period: Period| {
                let of = ReportParams {
                    kind: ReportKind::ProfitAndLoss,
                    period,
                    as_of: period.to(),
                    ..p.clone()
                };
                value(profit_loss(books, &of, &no_stock(), &no_stock()))
            };
            let (now, then) = (account(p.period)?, account(last_year)?);
            let of = |report| Account {
                report,
                opening: &[],
                closing: &[],
            };
            let facts = Facts {
                mapping: &mapping,
                suppliers: &suppliers,
            };
            let before = Previous::Given((last_year, of(&then)));
            schedule3_profit(books, &p, &facts, of(&now), &before)
        }),
    ));
    Ok(())
}

fn statements<'a>(books: &'a Books, out: &mut Vec<Case<'a>>) -> Result<(), SynthError> {
    let p = params(ReportKind::BalanceSheet)?;
    out.push((
        "balance_sheet",
        Box::new(move || balance_sheet(books, &p, &no_stock())),
    ));
    let scenario = Scenario::WithTypes(vec![TYPE_MEMO, TYPE_RECEIPT]);
    let tb = params(ReportKind::TrialBalance)?;
    let named = ReportParams {
        scenario,
        ..tb.clone()
    };
    out.push(("trial_balance", Box::new(move || trial_balance(books, &tb))));
    let p = named.clone();
    out.push((
        "trial_balance_scenario",
        Box::new(move || trial_balance(books, &p)),
    ));
    let p = ReportParams {
        kind: ReportKind::BalanceSheet,
        ..named
    };
    out.push((
        "balance_sheet_scenario",
        Box::new(move || balance_sheet(books, &p, &no_stock())),
    ));
    let sheet = CurrencyStatement::BalanceSheet;
    let p = analysis(AnalysisKind::InCurrency(
        sheet,
        DOLLAR,
        Rate(ledgerly_core::Decimal::new(8325, 2)),
    ))?;
    out.push((
        "balance_sheet_in_currency",
        Box::new(move || {
            let of = base_params(&p).ok_or_else(|| ReportError::NotFound {
                what: "the statement".to_owned(),
            })?;
            let base = value(balance_sheet(books, &of, &no_stock()))?;
            in_currency(books, &p, &base)
        }),
    ));
    let p = analysis(AnalysisKind::CashBankBook)?;
    out.push((
        "cash_bank_book",
        Box::new(move || cash_bank_book(books, &p)),
    ));
    let p = params(ReportKind::LedgerVouchers(LEDGER_CASH))?;
    out.push((
        "ledger_vouchers_cash",
        Box::new(move || ledger_vouchers(books, &p, LEDGER_CASH)),
    ));
    Ok(())
}

/// Every case, over the [`super::rich::rich_books`] of `shape`.
pub(crate) fn cases(books: &Books, shape: Shape) -> Result<Vec<Case<'_>>, SynthError> {
    let mut out = Vec::new();
    statements(books, &mut out)?;
    outstandings(books, &mut out)?;
    registers(books, &mut out)?;
    interest_and_msme(books, shape, &mut out)?;
    schedule3(books, shape, &mut out)?;
    Ok(out)
}
