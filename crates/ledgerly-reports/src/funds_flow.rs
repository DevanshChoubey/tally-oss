//! Funds Flow (round s26): the movement of working capital in each month, and the Funds Flow
//! Summary of one month, its sources and applications.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/funds-flow-report-tally/`:
//!   the report "displays the movement of working capital for each month", with the Opening
//!   Balance and Closing Balance of each month and a Funds Flow column; "the Funds Flow column is
//!   blank which indicates that there was no movement"; "a fund flow becomes negative when the
//!   application of funds is more than the source"; a month drills to the Funds Flow Summary,
//!   whose Sources and Applications columns show the Nett Profit or Nett Loss and the other
//!   aspects (assets and liabilities) that moved the funds; the Nett Profit drills to the
//!   transactions.
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/`:
//!   working capital is "calculated by subtracting Current Liabilities from Current Assets".
//!
//! Working capital on a date is the Current Assets group plus the Current Liabilities group of the
//! Balance Sheet on that date (debit positive), so it is exactly what that statement shows. The
//! day before the books begin has no balance sheet; working capital then is the opening balances
//! of the ledgers under those two groups (a Stock-in-Hand ledger's opening balance is the opening
//! stock) and the opening stock of the stock items where the Stock-in-Hand group stands.
//!
//! The pages do not list the summary's lines, so they are derived from the balance sheet
//! equation: every balance sheet group other than the two working capital groups moves funds. A
//! decrease of such a group's debit balance (an asset sold, a loan taken) is a source, an increase
//! an application; the Nett Profit of the month is a source and a Nett Loss an application. The
//! sources less the applications must equal the change in working capital; when they do not (an
//! adjustment posted straight to the Profit & Loss A/c ledger, unequal opening balances in the
//! first month) the summary is `Unsupported`, never balanced by a made-up line.

use std::collections::BTreeMap;

use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, GroupId, Outcome, Paise, Period, SignedAmount, Unsupported};
use ledgerly_model::{Books, Nature, ReservedGroup};

use crate::analysis::{AnalysisDrill, AnalysisKind};
use crate::figures::{Fig, Got, Statement, reserved};
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The monthly report's title.
pub const TITLE: &str = "Funds Flow";
/// The summary's title.
pub const SUMMARY_TITLE: &str = "Funds Flow Summary";

/// The reason a funds flow report cannot be drawn for `params`, if any. A caller that computes
/// the balance sheets first can ask this before running them.
#[must_use]
pub fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "funds flow: comparative or monthly columns",
                "the report lays out its own months; run it once per period",
            ));
        }
    }
    if params.filter != ReportFilter::default() || params.exceptions_only {
        return Some(Outcome::unsupported(
            "funds flow: filters or exceptions",
            "the working capital of a filtered set of ledgers is not defined; clear the filter",
        ));
    }
    None
}

/// The day whose balance sheet gives the working capital before `day`: the day before, or `None`
/// when that is before the books begin (the opening balances stand for it).
fn day_before(books: &Books, day: Date) -> Option<Date> {
    day.previous_day()
        .filter(|d| *d >= books.company.books_begin)
}

/// The months of `params.period`, each clipped to it, with their labels; a month that ends before
/// the books begin has no balance sheet and is left out, unless every month does.
///
/// # Errors
/// [`ReportError::Invalid`] when the period is not inside one financial year.
pub fn months(books: &Books, params: &ReportParams) -> Result<Vec<(String, Period)>, ReportError> {
    let fy = ledgerly_core::FinancialYear::containing(params.period.from())?;
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..params.clone()
    };
    let all = crate::params::expand_columns(&monthly, fy)?;
    let begun = |c: &ColumnHeader| c.period.is_none_or(|p| p.to() >= books.company.books_begin);
    let any = all.iter().any(begun);
    all.into_iter()
        .filter(|c| !any || begun(c))
        .map(|c| {
            c.period
                .map(|p| (c.label, p))
                .ok_or_else(|| ReportError::Invalid {
                    field: "columns".to_owned(),
                    reason: "a monthly column without its period".to_owned(),
                })
        })
        .collect()
}

/// The dates whose balance sheets [`funds_flow`] reads: each month's end, and the day before
/// each month that is on or after the books' beginning.
///
/// # Errors
/// As [`months`].
pub fn sheet_dates(books: &Books, params: &ReportParams) -> Result<Vec<Date>, ReportError> {
    let mut dates = Vec::new();
    for (_, month) in months(books, params)? {
        if let Some(d) = day_before(books, month.from()) {
            dates.push(d);
        }
        dates.push(month.to());
    }
    dates.sort();
    dates.dedup();
    Ok(dates)
}

/// Whether `group` is `target` or sits under it.
fn under(books: &Books, group: Option<GroupId>, target: GroupId) -> bool {
    let mut next = group;
    for _ in 0..=books.masters.groups.len() {
        let Some(id) = next else {
            return false;
        };
        if id == target {
            return true;
        }
        next = books.masters.groups.get(&id).and_then(|g| g.parent);
    }
    false
}

/// The opening balances of the ledgers under `group` (debit positive), with the items' opening
/// stock when the Stock-in-Hand group is under it.
fn opening_of(books: &Books, group: Option<GroupId>) -> Result<Got, ReportError> {
    let Some(group) = group else {
        return Ok(Ok(Fig::of(Paise::ZERO)));
    };
    let mut total = Paise::ZERO;
    for ledger in books.masters.ledgers.values() {
        if under(books, ledger.group, group) {
            total = total.checked_add(ledger.opening.to_signed()?)?;
        }
    }
    let holds_stock = reserved(books, ReservedGroup::StockInHand)
        .is_some_and(|stock| under(books, Some(stock), group));
    if holds_stock {
        match crate::opening_stock::items(books)? {
            Outcome::Value(items) => total = total.checked_add(items)?,
            Outcome::Unsupported(u) => return Ok(Err(u)),
        }
    }
    Ok(Ok(Fig::of(total)))
}

/// A group's figure on the day before `day`: the balance sheet's, or the opening balances.
fn group_before(
    books: &Books,
    sheets: &BTreeMap<Date, Outcome<Report>>,
    day: Date,
    group: Option<GroupId>,
) -> Result<Got, ReportError> {
    match day_before(books, day) {
        None => opening_of(books, group),
        Some(d) => Statement::new(sheet(sheets, d)?).group(group),
    }
}

fn sheet(
    sheets: &BTreeMap<Date, Outcome<Report>>,
    on: Date,
) -> Result<&Outcome<Report>, ReportError> {
    sheets.get(&on).ok_or_else(|| ReportError::Invalid {
        field: "balance sheets".to_owned(),
        reason: format!("no balance sheet as of {on} was passed"),
    })
}

fn add(a: &Got, b: &Got) -> Result<Got, ReportError> {
    Ok(match (a, b) {
        (Ok(x), Ok(y)) => Ok(x.plus(y)?),
        (Err(u), _) | (_, Err(u)) => Err(u.clone()),
    })
}

fn sub(a: &Got, b: &Got) -> Result<Got, ReportError> {
    Ok(match (a, b) {
        (Ok(x), Ok(y)) => Ok(x.minus(y)?),
        (Err(u), _) | (_, Err(u)) => Err(u.clone()),
    })
}

/// An amount cell with its side.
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

/// The funds flow cell: blank for no movement (the help's rule), a signed figure otherwise.
fn flow_cell(got: &Got) -> Result<Cell, ReportError> {
    Ok(match got {
        Err(u) => Cell::Unsupported(u.clone()),
        Ok(fig) if fig.value.is_zero() && fig.provisional.is_none() => Cell::Empty,
        Ok(fig) => match &fig.provisional {
            None => Cell::Signed(fig.value),
            Some(reason) => Cell::Provisional {
                amount: SignedAmount::from_signed(fig.value)?,
                reason: reason.clone(),
            },
        },
    })
}

/// Working capital before `day` and at `on`.
fn working_capital(
    books: &Books,
    sheets: &BTreeMap<Date, Outcome<Report>>,
    day: Date,
    on: Date,
) -> Result<(Got, Got), ReportError> {
    let ca = reserved(books, ReservedGroup::CurrentAssets);
    let cl = reserved(books, ReservedGroup::CurrentLiabilities);
    let opening = add(
        &group_before(books, sheets, day, ca)?,
        &group_before(books, sheets, day, cl)?,
    )?;
    let closing_sheet = Statement::new(sheet(sheets, on)?);
    let closing = add(&closing_sheet.group(ca)?, &closing_sheet.group(cl)?)?;
    Ok((opening, closing))
}

fn columns(labels: &[&str]) -> Vec<ColumnHeader> {
    labels
        .iter()
        .map(|l| ColumnHeader {
            label: (*l).to_owned(),
            period: None,
        })
        .collect()
}

fn check(params: &ReportParams, kind: &AnalysisKind) -> Result<(), ReportError> {
    if params.kind == ReportKind::Analysis(kind.clone()) {
        Ok(())
    } else {
        Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: format!("the {} engine only runs that report", kind.title()),
        })
    }
}

/// The Funds Flow: one row per month of `params.period` (clipped to it) with the working capital
/// before it, at its end, and the funds flow (the change; positive when the sources were more).
/// `sheets` holds the balance sheet of every date [`sheet_dates`] names. Enter on a month opens
/// its Funds Flow Summary.
///
/// # Errors
/// [`ReportError::Invalid`] when the kind is not the funds flow, the period is not inside one
/// financial year or a needed balance sheet is missing; [`ReportError::Money`] on overflow.
pub fn funds_flow(
    books: &Books,
    params: &ReportParams,
    sheets: &BTreeMap<Date, Outcome<Report>>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::FundsFlow)?;
    if let Some(r) = refused(params) {
        return Ok(r);
    }
    let mut rows = Vec::new();
    for (label, month) in months(books, params)? {
        let (opening, closing) = working_capital(books, sheets, month.from(), month.to())?;
        rows.push(ReportRow {
            key: Some(DrillKey::Analysis(AnalysisDrill::FundsFlowSummary(month))),
            label,
            depth: 0,
            kind: RowKind::Item,
            cells: vec![
                amount(&opening)?,
                amount(&closing)?,
                flow_cell(&sub(&closing, &opening)?)?,
            ],
        });
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&["Opening Balance", "Closing Balance", "Funds Flow"]),
        rows,
        totals: vec![],
        notes: vec![NOTE.to_owned()],
    }))
}

/// The note under both reports.
const NOTE: &str = "Working capital is Current Assets less Current Liabilities. A positive funds flow means the sources were more than the applications.";

/// The balance sheet groups other than the working capital ones, by name.
fn moving_groups(books: &Books) -> Vec<(String, GroupId)> {
    let ca = reserved(books, ReservedGroup::CurrentAssets);
    let cl = reserved(books, ReservedGroup::CurrentLiabilities);
    let mut out: Vec<(String, GroupId)> = books
        .masters
        .groups
        .values()
        .filter(|g| g.parent.is_none())
        .filter(|g| Some(g.id) != ca && Some(g.id) != cl)
        .filter(|g| match g.nature {
            Some(Nature::Income | Nature::Expense) => false,
            Some(Nature::Asset | Nature::Liability) | None => true,
        })
        .map(|g| (g.name.clone(), g.id))
        .collect();
    out.sort();
    out
}

/// One line of the summary: the figure goes to Sources when `source`, else to Applications.
fn line(
    label: String,
    key: Option<DrillKey>,
    kind: RowKind,
    value: Paise,
    source: bool,
) -> ReportRow {
    let cell = Cell::Signed(value);
    ReportRow {
        key,
        label,
        depth: 0,
        kind,
        cells: if source {
            vec![cell, Cell::Empty]
        } else {
            vec![Cell::Empty, cell]
        },
    }
}

/// What the summary is made of, or why it cannot be had.
struct Moves {
    rows: Vec<ReportRow>,
    sources: Paise,
    applications: Paise,
}

/// The sources and applications of `params.period`.
fn moves(
    books: &Books,
    params: &ReportParams,
    sheets: &BTreeMap<Date, Outcome<Report>>,
    profit_loss: &Outcome<Report>,
) -> Result<Result<Moves, Unsupported>, ReportError> {
    let mut m = Moves {
        rows: Vec::new(),
        sources: Paise::ZERO,
        applications: Paise::ZERO,
    };
    // The net profit is debit positive here: a profit is a credit, so negative.
    let profit = match Statement::new(profit_loss).labelled("Net profit")? {
        Ok(f) if f.provisional.is_none() => f.value,
        Ok(f) => return Ok(Err(provisional(f.provisional))),
        Err(u) => return Ok(Err(u)),
    };
    let profit_key = Some(DrillKey::Analysis(AnalysisDrill::ProfitAndLoss));
    if profit.is_negative() {
        let v = profit.checked_neg()?;
        m.sources = m.sources.checked_add(v)?;
        m.rows.push(line(
            "Nett Profit".to_owned(),
            profit_key,
            RowKind::Text,
            v,
            true,
        ));
    } else if !profit.is_zero() {
        m.applications = m.applications.checked_add(profit)?;
        m.rows.push(line(
            "Nett Loss".to_owned(),
            profit_key,
            RowKind::Text,
            profit,
            false,
        ));
    }
    let closing = Statement::new(sheet(sheets, params.period.to())?);
    for (name, id) in moving_groups(books) {
        let before = group_before(books, sheets, params.period.from(), Some(id))?;
        let change = match sub(&closing.group(Some(id))?, &before)? {
            Ok(f) if f.provisional.is_none() => f.value,
            Ok(f) => return Ok(Err(provisional(f.provisional))),
            Err(u) => return Ok(Err(u)),
        };
        if change.is_zero() {
            continue;
        }
        let key = Some(DrillKey::Group(id));
        if change.is_negative() {
            let v = change.checked_neg()?;
            m.sources = m.sources.checked_add(v)?;
            m.rows.push(line(name, key, RowKind::Group, v, true));
        } else {
            m.applications = m.applications.checked_add(change)?;
            m.rows.push(line(name, key, RowKind::Group, change, false));
        }
    }
    Ok(Ok(m))
}

fn provisional(reason: Option<String>) -> Unsupported {
    Unsupported {
        what: "funds flow summary".to_owned(),
        reason: format!(
            "a figure rests on a provisional stock value ({}); sources and applications are shown only from final figures",
            reason.unwrap_or_default()
        ),
    }
}

/// The Funds Flow Summary of `params.period`: the Nett Profit or Nett Loss and the change of every
/// other balance sheet group, under Sources or Applications, and the funds flow (sources less
/// applications), which equals the change in working capital. `sheets` holds the balance sheets
/// of the period's end and of the day before it (unless that is before the books begin);
/// `profit_loss` is the Profit & Loss A/c of the period.
///
/// # Errors
/// As [`funds_flow`].
pub fn funds_flow_summary(
    books: &Books,
    params: &ReportParams,
    sheets: &BTreeMap<Date, Outcome<Report>>,
    profit_loss: &Outcome<Report>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::FundsFlowSummary)?;
    if let Some(r) = refused(params) {
        return Ok(r);
    }
    let m = match moves(books, params, sheets, profit_loss)? {
        Ok(m) => m,
        Err(u) => return Ok(Outcome::Unsupported(u)),
    };
    let flow = m.sources.checked_sub(m.applications)?;
    let (opening, closing) =
        working_capital(books, sheets, params.period.from(), params.period.to())?;
    let change = match sub(&closing, &opening)? {
        Ok(f) => f.value,
        Err(u) => return Ok(Outcome::Unsupported(u)),
    };
    if change != flow {
        return Ok(Outcome::unsupported(
            "funds flow summary",
            format!(
                "the sources less the applications ({}) differ from the change in working capital ({}); an entry posted straight to the Profit & Loss A/c ledger or unequal opening balances would do this",
                format_inr(flow),
                format_inr(change)
            ),
        ));
    }
    let mut rows = m.rows;
    rows.push(ReportRow {
        key: None,
        label: "Funds Flow".to_owned(),
        depth: 0,
        kind: RowKind::Subtotal,
        cells: vec![Cell::Signed(flow), Cell::Empty],
    });
    Ok(Outcome::Value(Report {
        title: SUMMARY_TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&["Sources", "Applications"]),
        rows,
        totals: vec![Cell::Signed(m.sources), Cell::Signed(m.applications)],
        notes: vec![NOTE.to_owned()],
    }))
}
