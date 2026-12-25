//! Ratio Analysis (round s26): the principal groups and the principal ratios.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/`
//!   lists the principal groups and ratios, says Working Capital "is calculated by subtracting
//!   Current Liabilities from Current Assets", that Sundry Debtors and Sundry Creditors are what is
//!   due as of the date of the statement, that the Sales and Purchase Accounts are the trading of
//!   the period and the Stock-in-Hand is as on the date of the report, gives Wkg. Capital Turnover
//!   as Sales Accounts / Working Capital and Inventory Turnover as Sales Accounts / Closing Stock,
//!   drills the Current Ratio to the Balance Sheet and the Gross Profit % to the Profit & Loss A/c,
//!   and shows an explanation beside each line by default.
//! - `help.tallysolutions.com/article/te9rel54/Reports/MIS_Reports/Principal_Ratios.htm` gives the
//!   formulas: Current Ratio (Current Assets : Current Liabilities); Quick Ratio (Current Assets -
//!   Stock in Hand : Current Liabilities); Debt Equity Ratio (Loans (Liabilities) : Capital + Net
//!   Profit); Gross Profit % (Gross Profit / total Turnover); Net Profit % (Net Profit / Total
//!   Turnover); Operating Cost % (as percentage of Sales Accounts); Return on Investment % (Nett
//!   Profit / Capital Account + Nett Profit).
//! - `help.tallysolutions.com/ratio-analysis-tally/`: Recv. Turnover in days "is the balance
//!   outstanding in relation to the total sales made, multiplied by the total number of days in the
//!   period"; Return on Wkg. Capital % is Nett Profit / Working Capital.
//!
//! Balances come from the Balance Sheet as of `params.as_of` and flows from the Profit & Loss A/c
//! for `params.period`, both computed by their own engines and passed in, so every figure here is
//! one those statements show. Total turnover is the Sales Accounts. Capital is the Capital Account
//! group and Loans (Liability) the group of that name (Bank OD A/c sits under it in the reserved
//! chart). The days of the period count both its ends.
//!
//! Not computed: the Operating Cost % (`Unsupported`: no page defines operating cost) and the
//! Recv. Turnover drill to the payment performance of debtors (read again 2026-12-25: the page
//! gives an "average performance" without saying how it is averaged). Show Vertical Analysis puts
//! the principal ratios under the principal groups in place of beside them (same page, read
//! 2026-12-25), which is how this report is always laid out. A quotient with a zero divisor is `Unsupported`, never zero. A figure
//! that rests on a provisional stock value says so after its value and in the notes.

use ledgerly_core::{Outcome, SignedAmount, Unsupported};
use ledgerly_model::{Books, ReservedGroup};
use rust_decimal::Decimal;

use crate::analysis::{AnalysisDrill, quotient, two_places};
use crate::figures::{Got, Statement, joined, reserved};
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportParams,
    ReportRow, RowKind,
};

/// The report's title.
pub const TITLE: &str = "Ratio Analysis";

/// Label of the closing stock row of the Balance Sheet (`balance_sheet::STOCK_LABEL`).
const STOCK_LABEL: &str = "Closing stock";

/// How a quotient is written.
#[derive(Clone, Copy)]
enum Form {
    /// "5.40 : 1".
    ToOne,
    /// "70.00 %" (the quotient times 100).
    Percent,
    /// "7.50".
    Plain,
}

/// The figures the report divides.
struct Inputs {
    current_assets: Got,
    current_liabilities: Got,
    stock: Got,
    loans: Got,
    capital: Got,
    debtors: Got,
    sales: Got,
    gross_profit: Got,
    net_profit: Got,
}

/// Ratio Analysis for `params`, from the Balance Sheet as of `params.as_of` (run `Detailed`) and
/// the Profit & Loss A/c for `params.period`. A refused statement leaves only its own figures
/// `Unsupported`.
///
/// # Errors
/// [`ReportError::Money`] on overflow.
pub fn ratio_analysis(
    books: &Books,
    params: &ReportParams,
    balance_sheet: &Outcome<Report>,
    profit_loss: &Outcome<Report>,
) -> Result<Outcome<Report>, ReportError> {
    if let Some(refused) = refused(params) {
        return Ok(refused);
    }
    let bs = Statement::new(balance_sheet);
    let pl = Statement::new(profit_loss);
    let group = |which| reserved(books, which);
    let inputs = Inputs {
        current_assets: bs.group(group(ReservedGroup::CurrentAssets))?,
        current_liabilities: bs.group(group(ReservedGroup::CurrentLiabilities))?,
        stock: bs.labelled(STOCK_LABEL)?,
        loans: bs.group(group(ReservedGroup::Loans))?,
        capital: bs.group(group(ReservedGroup::CapitalAccount))?,
        debtors: bs.group(group(ReservedGroup::SundryDebtors))?,
        sales: pl.group(group(ReservedGroup::SalesAccounts))?,
        gross_profit: pl.labelled("Gross profit")?,
        net_profit: pl.labelled("Net profit")?,
    };
    let mut rows = vec![heading("Principal Groups")];
    principal_groups(books, &bs, &pl, &inputs, &mut rows)?;
    rows.push(heading("Principal Ratios"));
    principal_ratios(params, &inputs, &mut rows)?;
    let notes = notes(&rows);
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: vec![
            ColumnHeader {
                label: format!("{} to {}", params.period.from(), params.period.to()),
                period: Some(params.period),
            },
            ColumnHeader {
                label: "Explanation".to_owned(),
                period: None,
            },
        ],
        rows,
        totals: vec![],
        notes,
    }))
}

/// The refusal of parameters the report does not take (more than one column, a filter, or
/// exceptions only); `None` when it takes them. A caller that computes the statements first can
/// ask this before running them.
#[must_use]
pub fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "ratio analysis: comparative or monthly columns",
                "the ratios are computed for one period; run the report once per period",
            ));
        }
    }
    if params.filter != ReportFilter::default() || params.exceptions_only {
        return Some(Outcome::unsupported(
            "ratio analysis: filters or exceptions",
            "ratios of a filtered set of ledgers are not defined; clear the filter",
        ));
    }
    None
}

fn heading(label: &str) -> ReportRow {
    ReportRow {
        key: None,
        label: label.to_owned(),
        depth: 0,
        kind: RowKind::Text,
        cells: vec![Cell::Empty, Cell::Empty],
    }
}

fn line(label: &str, key: Option<DrillKey>, value: Cell, explanation: &str) -> ReportRow {
    ReportRow {
        key,
        label: label.to_owned(),
        depth: 1,
        kind: RowKind::Item,
        cells: vec![value, Cell::Text(explanation.to_owned())],
    }
}

/// An amount cell for a figure.
fn amount(got: &Got) -> Result<Cell, ReportError> {
    Ok(match got {
        Err(u) => Cell::Unsupported(u.clone()),
        Ok(fig) => {
            let amount = SignedAmount::from_signed(fig.value)?;
            match &fig.provisional {
                None => Cell::Amount(amount),
                Some(reason) => Cell::Provisional {
                    amount,
                    reason: reason.clone(),
                },
            }
        }
    })
}

fn sum(a: &Got, b: &Got) -> Result<Got, ReportError> {
    Ok(match (a, b) {
        (Ok(x), Ok(y)) => Ok(x.plus(y)?),
        (Err(u), _) | (_, Err(u)) => Err(u.clone()),
    })
}

fn difference(a: &Got, b: &Got) -> Result<Got, ReportError> {
    Ok(match (a, b) {
        (Ok(x), Ok(y)) => Ok(x.minus(y)?),
        (Err(u), _) | (_, Err(u)) => Err(u.clone()),
    })
}

fn negated(a: &Got) -> Result<Got, ReportError> {
    Ok(match a {
        Ok(x) => Ok(x.negated()?),
        Err(u) => Err(u.clone()),
    })
}

/// `numerator / denominator × scale`, written in `form`; `Unsupported` for a zero divisor.
fn ratio(what: &str, numerator: &Got, denominator: &Got, scale: Decimal, form: Form) -> Cell {
    let (n, d) = match (numerator, denominator) {
        (Ok(n), Ok(d)) => (n, d),
        (Err(u), _) | (_, Err(u)) => return Cell::Unsupported(u.clone()),
    };
    let Some(q) = quotient(n.value, d.value, scale) else {
        return Cell::Unsupported(Unsupported {
            what: format!("ratio analysis: {what}"),
            reason: "its divisor is zero for this period".to_owned(),
        });
    };
    let shown = match form {
        Form::ToOne => format!("{} : 1", two_places(q)),
        Form::Percent => format!("{} %", two_places(q)),
        Form::Plain => two_places(q),
    };
    let provisional = joined(n.provisional.as_deref(), d.provisional.as_deref());
    Cell::Text(match provisional {
        None => shown,
        Some(_) => format!("{shown} (provisional)"),
    })
}

fn principal_groups(
    books: &Books,
    bs: &Statement<'_>,
    pl: &Statement<'_>,
    i: &Inputs,
    rows: &mut Vec<ReportRow>,
) -> Result<(), ReportError> {
    let group = |which| reserved(books, which);
    let key = |which| group(which).map(DrillKey::Group);
    let working = sum(&i.current_assets, &i.current_liabilities)?;
    rows.push(line(
        "Working Capital",
        None,
        amount(&working)?,
        "(Current Assets - Current Liabilities)",
    ));
    for (label, which) in [
        ("Cash-in-Hand", ReservedGroup::CashInHand),
        ("Bank Accounts", ReservedGroup::BankAccounts),
        ("Bank OD A/c", ReservedGroup::BankOd),
    ] {
        rows.push(line(
            label,
            key(which),
            amount(&bs.group(group(which))?)?,
            "(balance as on the report date)",
        ));
    }
    rows.push(line(
        "Sundry Debtors (due till today)",
        key(ReservedGroup::SundryDebtors),
        amount(&i.debtors)?,
        "(balance as on the report date)",
    ));
    rows.push(line(
        "Sundry Creditors (due till today)",
        key(ReservedGroup::SundryCreditors),
        amount(&bs.group(group(ReservedGroup::SundryCreditors))?)?,
        "(balance as on the report date)",
    ));
    rows.push(line(
        "Sales Accounts",
        key(ReservedGroup::SalesAccounts),
        amount(&i.sales)?,
        "(for the period)",
    ));
    rows.push(line(
        "Purchase Accounts",
        key(ReservedGroup::PurchaseAccounts),
        amount(&pl.group(group(ReservedGroup::PurchaseAccounts))?)?,
        "(for the period)",
    ));
    rows.push(line(
        "Stock-in-Hand",
        None,
        amount(&i.stock)?,
        "(as on the report date)",
    ));
    rows.push(line(
        "Nett Profit",
        Some(DrillKey::Analysis(AnalysisDrill::ProfitAndLoss)),
        amount(&i.net_profit)?,
        "(from the Profit & Loss A/c)",
    ));
    turnovers(i, rows)
}

/// The two turnover lines that close the principal groups.
fn turnovers(i: &Inputs, rows: &mut Vec<ReportRow>) -> Result<(), ReportError> {
    let working = sum(&i.current_assets, &i.current_liabilities)?;
    let sales = negated(&i.sales)?;
    rows.push(line(
        "Wkg. Capital Turnover",
        None,
        ratio(
            "Wkg. Capital Turnover",
            &sales,
            &working,
            Decimal::ONE,
            Form::Plain,
        ),
        "(Sales Accounts / Working Capital)",
    ));
    rows.push(line(
        "Inventory Turnover",
        None,
        ratio(
            "Inventory Turnover",
            &sales,
            &i.stock,
            Decimal::ONE,
            Form::Plain,
        ),
        "(Sales Accounts / Closing Stock)",
    ));
    Ok(())
}

fn principal_ratios(
    params: &ReportParams,
    i: &Inputs,
    rows: &mut Vec<ReportRow>,
) -> Result<(), ReportError> {
    let liabilities = negated(&i.current_liabilities)?;
    let profit = negated(&i.net_profit)?;
    // Capital Account + Nett Profit, as a credit-positive amount.
    let equity = sum(&negated(&i.capital)?, &profit)?;
    let to_bs = Some(DrillKey::Analysis(AnalysisDrill::BalanceSheet));
    rows.push(line(
        "Current Ratio",
        to_bs.clone(),
        ratio(
            "Current Ratio",
            &i.current_assets,
            &liabilities,
            Decimal::ONE,
            Form::ToOne,
        ),
        "(Current Assets : Current Liabilities)",
    ));
    let quick = difference(&i.current_assets, &i.stock)?;
    rows.push(line(
        "Quick Ratio",
        to_bs.clone(),
        ratio(
            "Quick Ratio",
            &quick,
            &liabilities,
            Decimal::ONE,
            Form::ToOne,
        ),
        "(Current Assets - Stock-in-Hand : Current Liabilities)",
    ));
    rows.push(line(
        "Debt/Equity Ratio",
        to_bs,
        ratio(
            "Debt/Equity Ratio",
            &negated(&i.loans)?,
            &equity,
            Decimal::ONE,
            Form::ToOne,
        ),
        "(Loans (Liability) : Capital Account + Nett Profit)",
    ));
    income_ratios(params, i, rows)
}

/// The principal ratios worked from the period's income: margins, receivables and returns.
fn income_ratios(
    params: &ReportParams,
    i: &Inputs,
    rows: &mut Vec<ReportRow>,
) -> Result<(), ReportError> {
    let hundred = Decimal::ONE_HUNDRED;
    let sales = negated(&i.sales)?;
    let profit = negated(&i.net_profit)?;
    let gross = negated(&i.gross_profit)?;
    let working = sum(&i.current_assets, &i.current_liabilities)?;
    let equity = sum(&negated(&i.capital)?, &profit)?;
    let to_pl = Some(DrillKey::Analysis(AnalysisDrill::ProfitAndLoss));
    rows.push(line(
        "Gross Profit %",
        to_pl.clone(),
        ratio("Gross Profit %", &gross, &sales, hundred, Form::Percent),
        "(Gross Profit / Sales Accounts)",
    ));
    rows.push(line(
        "Nett Profit %",
        to_pl.clone(),
        ratio("Nett Profit %", &profit, &sales, hundred, Form::Percent),
        "(Nett Profit / Sales Accounts)",
    ));
    rows.push(line(
        "Operating Cost %",
        None,
        Cell::Unsupported(Unsupported {
            what: "ratio analysis: Operating Cost %".to_owned(),
            reason: "the help pages give it as a percentage of the Sales Accounts but do not define operating cost".to_owned(),
        }),
        "(as a percentage of Sales Accounts)",
    ));
    let days = days_in(params)?;
    rows.push(line(
        "Recv. Turnover in days",
        None,
        ratio(
            "Recv. Turnover in days",
            &i.debtors,
            &sales,
            days,
            Form::Plain,
        ),
        "(Sundry Debtors / Sales Accounts x days in the period)",
    ));
    rows.push(line(
        "Return on Investment %",
        to_pl,
        ratio(
            "Return on Investment %",
            &profit,
            &equity,
            hundred,
            Form::Percent,
        ),
        "(Nett Profit / Capital Account + Nett Profit)",
    ));
    rows.push(line(
        "Return on Wkg. Capital %",
        None,
        ratio(
            "Return on Wkg. Capital %",
            &profit,
            &working,
            hundred,
            Form::Percent,
        ),
        "(Nett Profit / Working Capital)",
    ));
    Ok(())
}

/// The days of the period, both ends counted.
fn days_in(params: &ReportParams) -> Result<Decimal, ReportError> {
    let span = (params.period.to() - params.period.from()).whole_days();
    let days = span.checked_add(1).ok_or_else(|| ReportError::Invalid {
        field: "period".to_owned(),
        reason: "the period is too long".to_owned(),
    })?;
    Ok(Decimal::from(days))
}

/// The provisional reasons of the figures shown.
fn notes(rows: &[ReportRow]) -> Vec<String> {
    let mut reasons: Vec<String> = rows
        .iter()
        .flat_map(|r| r.cells.iter())
        .filter_map(|c| match c {
            Cell::Provisional { reason, .. } => Some(reason.clone()),
            Cell::Amount(_)
            | Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Empty
            | Cell::Unsupported(_) => None,
        })
        .collect();
    reasons.sort();
    reasons.dedup();
    let mut notes = vec![
        "Balances are as on the report date; sales, purchases and profit are for the period."
            .to_owned(),
    ];
    notes.extend(
        reasons.into_iter().map(|r| {
            format!("Figures marked provisional rest on a provisional stock value ({r}).")
        }),
    );
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figures::Fig;
    use ledgerly_core::Paise;

    #[test]
    fn a_quotient_rounds_half_away_from_zero() {
        // provenance: derived: 1 / 8 = 0.125 -> 0.13; -1 / 8 -> -0.13.
        assert_eq!(
            quotient(Paise::new(1), Paise::new(8), Decimal::ONE).map(two_places),
            Some("0.13".to_owned())
        );
        assert_eq!(
            quotient(Paise::new(-1), Paise::new(8), Decimal::ONE).map(two_places),
            Some("-0.13".to_owned())
        );
        assert_eq!(quotient(Paise::new(1), Paise::ZERO, Decimal::ONE), None);
    }

    #[test]
    fn a_provisional_input_marks_the_quotient() {
        let n: Got = Ok(Fig {
            value: Paise::new(300),
            provisional: Some("negative stock".to_owned()),
        });
        let d: Got = Ok(Fig::of(Paise::new(100)));
        assert_eq!(
            ratio("x", &n, &d, Decimal::ONE, Form::ToOne),
            Cell::Text("3.00 : 1 (provisional)".to_owned())
        );
    }
}
