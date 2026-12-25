//! Group summaries and ledger vouchers. **Card RP5** implements this module.
//!
//! Frozen interface (plan card RP5):
//!
//! ```text
//! pub fn group_summary(books: &Books, params: &ReportParams, group: GroupId) -> Result<Outcome<Report>, ReportError>;
//! pub fn ledger_vouchers(books: &Books, params: &ReportParams, ledger: LedgerId) -> Result<Outcome<Report>, ReportError>;
//! ```
//!
//! # Ledger vouchers
//!
//! Columns: Date, Particulars, Voucher Type, Voucher No, Debit, Credit, Balance. Rows, in order:
//! an `Opening Balance` row (the balance the ledger starts the year with, see
//! [`crate::year_start`]: nil for an income or expense ledger after the first year; plus every included posting dated before
//! `params.period.from()`), one voucher row per included posting dated inside the period, sorted by
//! `(date, voucher id)`, and a `Closing Balance` row. Each voucher row carries the running balance
//! after that posting, as a side-tagged amount: the side switches when the balance crosses zero
//! (a zero balance is shown as a debit of nil). Particulars name the other ledgers of the same
//! voucher. The voucher number is empty when the voucher record is not in `books.vouchers` or has
//! no number yet. `params.as_of` and `params.detail` play no part: the period decides the rows.
//!
//! # Ledger Monthly Summary (round s44)
//!
//! `ColumnSpec::Monthly` on ledger vouchers: columns Debit, Credit, Closing Balance; an `Opening
//! Balance` row, then one row per month of the period with its postings' Debit and Credit sums and
//! the balance at its end (see `build_monthly_summary`).
//!
//! # Daily Breakup of Ledger (round s56)
//!
//! `ColumnSpec::Comparative` on ledger vouchers whose periods are exactly each day of the report
//! period, in order: the same layout with one row per day, titled `Daily Breakup of Ledger`. Any
//! other comparative list stays unsupported.
//!
//! # Group summary
//!
//! Columns: Debit, Credit. One row per direct sub-group (rolled up through its whole subtree) and
//! per ledger directly in the group, with the closing balance as of `params.as_of` (the balance at
//! the start of the year `params.period` starts in, [`crate::year_start`], plus the included
//! postings since then). Rows with a nil balance are left out; a final
//! `Subtotal` row shows the net balance of the group. The totals are the sums of the Debit and
//! Credit columns. `params.detail` plays no part: the summary is always one level down; drill
//! into a row for more.
//!
//! # Unsupported (never guessed)
//!
//! Comparative columns other than a daily breakup (and monthly columns on the group summary),
//! filters (except by voucher type on the ledger vouchers, which leaves rows out and keeps every
//! balance), `exceptions_only`, a scenario naming statuses over memorandum or reversing-journal
//! postings, and in a later year a group holding the reserved Profit and Loss ledger (it sits
//! under Primary, so only an imported chart has one).
//!
//! # The Profit & Loss A/c ledger (round s110)
//!
//! Its vouchers are listed as any ledger's. In a year after the first it opens with the earlier
//! years' profit or loss as well, the figure the trial balance shows on it, so its closing balance
//! is the trial balance's. Source, read 2026-12-21
//! (<https://help.tallysolutions.com/ledgers-and-groups-in-tallyprime/>): "You can use this account
//! to pass adjustment entries through journal vouchers"; "You can enter the opening balance as on
//! the books beginning day"; "The profit or loss from the previous year is carried forward as the
//! opening balance of the ledger". That profit needs the value of the stock at the year's start
//! ([`ledger_vouchers_with_stock`]); without a final value the report is `Unsupported`.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, GroupId, LedgerId, Outcome, Paise, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{Books, Ledger, Posting, ReservedLedger, Scenario, VoucherType};

use crate::row_filter;
use crate::scenario::Inclusion;
use crate::year_start::{StockOn, YearStart, no_values};
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// Report name used in `Unsupported` messages.
const LEDGER_NAME: &str = "ledger vouchers";

/// Report name used in `Unsupported` messages.
const GROUP_NAME: &str = "group summary";

/// Text of the particulars cell when the voucher touches no other ledger.
const NO_OTHER_LEDGER: &str = "(no other ledger)";

/// One posting that counts under the scenario, with its debit-positive value.
pub(crate) struct Included<'a> {
    posting: &'a Posting,
    signed: Paise,
}

/// Result of selecting postings.
pub(crate) enum Collected<'a> {
    Postings(Vec<Included<'a>>),
    Unsupported(&'static str),
}

/// Postings selected by `keep`, dated on or before `cut`, that count under `scenario` and are not
/// of a year closed to the Profit & Loss A/c.
pub(crate) fn collect<'a>(
    books: &'a Books,
    scenario: &Scenario,
    year: &YearStart<'_>,
    cut: Date,
    keep: impl Fn(&Posting) -> bool,
) -> Result<Collected<'a>, ReportError> {
    crate::scenario::check(books, scenario)?;
    let mut out = Vec::new();
    for posting in &books.postings {
        if posting.date > cut || !keep(posting) {
            continue;
        }
        match crate::scenario::posting(books, posting, scenario, cut)? {
            Inclusion::Exclude => continue,
            Inclusion::Unsupported(reason) => return Ok(Collected::Unsupported(reason)),
            Inclusion::Include => {}
        }
        if posting.date < books.company.books_begin {
            return Err(ReportError::Invalid {
                field: "postings".to_string(),
                reason: format!(
                    "voucher {} is dated {} before the books begin on {}",
                    posting.voucher.0, posting.date, books.company.books_begin
                ),
            });
        }
        let signed = signed_amount(posting.amount, "postings")?;
        if year.closed(posting.ledger, posting.date) {
            continue;
        }
        out.push(Included { posting, signed });
    }
    Ok(Collected::Postings(out))
}

fn voucher_type_of(books: &Books, id: VoucherTypeId) -> Result<&VoucherType, ReportError> {
    books
        .masters
        .voucher_types
        .get(&id)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("voucher type {}", id.0),
        })
}

/// Debit-positive value of a side-tagged amount, rejecting negative stored amounts.
fn signed_amount(amount: SignedAmount, field: &str) -> Result<Paise, ReportError> {
    if amount.amount.is_negative() {
        return Err(ReportError::Invalid {
            field: field.to_string(),
            reason: "a stored amount is negative".to_string(),
        });
    }
    Ok(amount.to_signed()?)
}

fn wrong_kind(engine: &str) -> ReportError {
    ReportError::Invalid {
        field: "kind".to_string(),
        reason: format!("{engine} needs a report kind naming the same object"),
    }
}

/// Parameters this card does not compute.
fn unsupported_params<T>(params: &ReportParams, report: &str) -> Option<Outcome<T>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                format!("{report}: comparative or monthly columns"),
                "only the single-column layout is computed; run one report per period",
            ));
        }
    }
    let ReportFilter {
        ledgers,
        groups,
        voucher_types,
        items,
    } = &params.filter;
    if !(ledgers.is_empty() && groups.is_empty() && voucher_types.is_empty() && items.is_empty()) {
        return Some(Outcome::unsupported(
            format!("{report}: filters"),
            "a filtered report would not add up to the balance; clear the filter",
        ));
    }
    if params.exceptions_only {
        return Some(Outcome::unsupported(
            format!("{report}: exceptions only"),
            "no exception rules are defined for this report",
        ));
    }
    None
}

fn unsupported_scenario<T>(report: &str, reason: &str) -> Outcome<T> {
    Outcome::unsupported(
        format!("{report}: memorandum or reversing journal vouchers in a named scenario"),
        reason,
    )
}

fn unsupported_profit_and_loss<T>() -> Outcome<T> {
    Outcome::unsupported(
        format!("{GROUP_NAME}: the Profit and Loss ledger"),
        "the earlier years' profit brought forward to it is not worked out for a group; the trial \
         balance and the ledger's own vouchers show it",
    )
}

/// `true` for the reserved Profit and Loss ledger.
fn is_profit_and_loss(ledger: &Ledger) -> bool {
    match ledger.reserved {
        Some(ReservedLedger::ProfitAndLoss) => true,
        Some(ReservedLedger::Cash | ReservedLedger::InvoiceRounding) | None => false,
    }
}

fn column(label: &str) -> ColumnHeader {
    ColumnHeader {
        label: label.to_string(),
        period: None,
    }
}

/// `[Debit, Credit]` cells for a debit-positive balance.
fn balance_cells(balance: Paise) -> Result<Vec<Cell>, ReportError> {
    if balance.is_zero() {
        Ok(vec![Cell::Empty, Cell::Empty])
    } else if balance.is_negative() {
        Ok(vec![
            Cell::Empty,
            Cell::Amount(SignedAmount::cr(balance.checked_neg()?)),
        ])
    } else {
        Ok(vec![Cell::Amount(SignedAmount::dr(balance)), Cell::Empty])
    }
}

// ---------------------------------------------------------------------------------------------
// Ledger vouchers
// ---------------------------------------------------------------------------------------------

/// [`ledger_vouchers_with_stock`] for a caller with no stock values to give: only the Profit &
/// Loss A/c in a year after the first of books with stock items needs them, and is then
/// `Unsupported`.
///
/// # Errors
/// As [`ledger_vouchers_with_stock`].
pub fn ledger_vouchers(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
) -> Result<Outcome<Report>, ReportError> {
    ledger_vouchers_with_stock(books, params, ledger, &mut no_values)
}

/// Vouchers of one ledger over `params.period`, with opening, running and closing balance. `stock`
/// values the stock items at the end of a day; it is asked only for the Profit & Loss A/c.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not `LedgerVouchers(ledger)`, the period ends
/// before the books begin, a stored amount is negative, or an included posting precedes
/// `books_begin`; [`ReportError::NotFound`] when the ledger, a counter ledger or a voucher type
/// does not exist; [`ReportError::Money`] on overflow.
pub fn ledger_vouchers_with_stock(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
    stock: StockOn<'_>,
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::LedgerVouchers(ledger) {
        return Err(wrong_kind("the ledger vouchers engine"));
    }
    let master = books
        .masters
        .ledgers
        .get(&ledger)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("ledger {}", ledger.0),
        })?;
    // Round s44: Monthly is the Ledger Monthly Summary; round s56: a comparative layout of each
    // day of the period, in order, is the Daily Breakup of Ledger. The other parameters are
    // checked as for the single column.
    let daily = is_daily_breakup(params)?;
    // Round s57: the period's own quarters, in order, are the summary's Auto Column (Quarterly).
    let quarterly = !daily && is_quarterly(params)?;
    let monthly = params.columns == ColumnSpec::Monthly || daily;
    let mut checked = params.clone();
    if monthly || quarterly {
        checked.columns = ColumnSpec::Single;
    } else {
        // A list of vouchers can leave some out and keep every balance true; sums per month cannot.
        row_filter::known(books, &params.filter)?;
        checked.filter.voucher_types.clear();
    }
    if row_filter::passes(books, master, &params.filter)? {
        // The filter of the report this one was drilled from: it selects the whole ledger.
        checked.filter.ledgers.clear();
        checked.filter.groups.clear();
    }
    if let Some(unsupported) = unsupported_params(&checked, LEDGER_NAME) {
        return Ok(unsupported);
    }
    if params.period.to() < books.company.books_begin {
        return Err(ReportError::Invalid {
            field: "period".to_string(),
            reason: format!(
                "the period ends {} before the books begin on {}",
                params.period.to(),
                books.company.books_begin
            ),
        });
    }
    // Every layout below starts from `master.opening`: the balance at the start of the year.
    let (year, opened) = match at_year_start(books, params, master, stock)? {
        Outcome::Value(at) => at,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let master = &opened;
    let mut included = match collect(books, &params.scenario, &year, params.period.to(), |p| {
        p.ledger == ledger
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported(reason) => {
            return Ok(unsupported_scenario(LEDGER_NAME, reason));
        }
    };
    // Stable sort: lines of one voucher keep their stored order. The vouchers of a date are in
    // the order every list shows them in (round s103); the closing balance is the same sum.
    let order = ledgerly_engine::day_order::DayOrder::of(books);
    included.sort_by_key(|i| order.key(i.posting.date, i.posting.voucher));
    if quarterly {
        return build_quarterly_summary(books, params, master, &included).map(Outcome::Value);
    }
    if monthly {
        return build_monthly_summary(books, params, master, &included, daily).map(Outcome::Value);
    }
    let whole = build_ledger_report(books, params, master, &included)?;
    if params.filter.voucher_types.is_empty() {
        return Ok(Outcome::Value(whole));
    }
    row_filter::selected_vouchers(
        whole,
        &params.filter.voucher_types,
        &included_types(&included),
    )
    .map(Outcome::Value)
}

/// The year the period of `params` starts in, and `ledger` with the balance it starts that year
/// with as its opening balance.
fn at_year_start<'a>(
    books: &'a Books,
    params: &ReportParams,
    ledger: &Ledger,
    stock: StockOn<'_>,
) -> Result<Outcome<(YearStart<'a>, Ledger)>, ReportError> {
    // The report runs to the end of the period, whatever `as_of` says.
    let year = YearStart::of(
        books,
        &ReportParams {
            as_of: params.period.to(),
            ..params.clone()
        },
    )?;
    let mut start = match year.opening(ledger)? {
        Outcome::Value(start) => start,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if is_profit_and_loss(ledger) {
        match brought_forward(books, params, &year, stock)? {
            Outcome::Value(profit) => start = start.checked_add(profit)?,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    let opened = Ledger {
        opening: SignedAmount::from_signed(start)?,
        ..ledger.clone()
    };
    Ok(Outcome::Value((year, opened)))
}

/// The earlier years' profit, debit positive, that `year` brings forward to the Profit & Loss A/c:
/// the figure of the trial balance ([`YearStart::carried`]), nil in the first year.
fn brought_forward(
    books: &Books,
    params: &ReportParams,
    year: &YearStart<'_>,
    stock: StockOn<'_>,
) -> Result<Outcome<Paise>, ReportError> {
    let to = params.period.to();
    let mut closed = Paise::ZERO;
    for posting in &books.postings {
        if posting.date > to || !year.closed(posting.ledger, posting.date) {
            continue;
        }
        match crate::scenario::posting(books, posting, &params.scenario, to)? {
            Inclusion::Exclude => {}
            Inclusion::Unsupported(reason) => {
                return Ok(unsupported_scenario(LEDGER_NAME, reason));
            }
            Inclusion::Include => {
                closed = closed.checked_add(signed_amount(posting.amount, "postings")?)?;
            }
        }
    }
    Ok(match year.carried(closed, &params.scenario, stock)? {
        None => Outcome::Value(Paise::ZERO),
        Some(Outcome::Unsupported(u)) => Outcome::Unsupported(u),
        Some(Outcome::Value(carried)) => match carried.profit.provisional {
            None => Outcome::Value(carried.profit.value),
            Some(reason) => Outcome::unsupported(
                format!("{LEDGER_NAME}: the profit brought forward"),
                format!("it is provisional: {reason}"),
            ),
        },
    })
}

/// The voucher type of every included voucher.
fn included_types(included: &[Included<'_>]) -> BTreeMap<VoucherId, VoucherTypeId> {
    included
        .iter()
        .map(|i| (i.posting.voucher, i.posting.type_id))
        .collect()
}

/// One end of a Daily Breakup's balances: the balance and every day that closed on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceExtreme {
    /// The day's closing balance.
    pub balance: SignedAmount,
    /// Every day of the breakup that closed on this balance, in date order.
    pub days: Vec<Date>,
}

/// The highest and lowest closing balance of a Daily Breakup of Ledger (round s57).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceExtremes {
    /// The highest day's closing balance (a debit ranks above a credit).
    pub highest: BalanceExtreme,
    /// The lowest day's closing balance.
    pub lowest: BalanceExtreme,
}

/// F12 "Show Highest Balance & Lowest Balance" on the Daily Breakup of Ledger (round s57): the
/// highest and the lowest of its days' closing balances, each with every day that closed on it.
///
/// Source, read 2026-12-08: the Cash/Bank Book page
/// (<https://help.tallysolutions.com/cash-bank-book-tally/>), "Daily Breakup of Ledgers": set
/// "Show Highest Balance & Lowest Balance to Yes, to see the highest or lowest cash balance
/// recorded in the month". The page does not say how balances rank or which day a tie names; ours:
/// balances rank by their signed value, a debit above a credit (a credit cash balance is a negative
/// one, shown in red), and every day of a tie is named. The opening balance is not a day of the
/// breakup and takes no part. The figures are read from `report`, the engine's own breakup, so they
/// can never belong to other days than the ones it shows.
///
/// # Errors
/// [`ReportError::Invalid`] when `report` does not hold one row per day of its period after the
/// opening balance, or a day's closing balance is not an amount; [`ReportError::Money`] on
/// overflow. Any report but a Daily Breakup of Ledger is `Unsupported`.
pub fn highest_and_lowest(report: &Report) -> Result<Outcome<BalanceExtremes>, ReportError> {
    let what = "highest and lowest balance";
    if !matches!(report.params.kind, ReportKind::LedgerVouchers(_))
        || !is_daily_breakup(&report.params)?
    {
        return Ok(Outcome::unsupported(
            what,
            "shown on the Daily Breakup of Ledger only",
        ));
    }
    let days = crate::params::day_periods(report.params.period)?;
    let invalid = |reason: &str| ReportError::Invalid {
        field: "report".to_string(),
        reason: reason.to_string(),
    };
    let day_rows = report
        .rows
        .get(1..)
        .filter(|rows| rows.len() == days.len())
        .ok_or_else(|| invalid("the breakup does not hold one row per day of its period"))?;
    let mut highest: Option<(Paise, Vec<Date>)> = None;
    let mut lowest: Option<(Paise, Vec<Date>)> = None;
    for (row, day) in day_rows.iter().zip(&days) {
        let Some(Cell::Amount(closing)) = row.cells.get(2) else {
            return Err(invalid("a day's closing balance is not an amount"));
        };
        let value = closing.to_signed()?;
        for (slot, better) in [
            (&mut highest, std::cmp::Ordering::Greater),
            (&mut lowest, std::cmp::Ordering::Less),
        ] {
            match slot {
                Some((best, named)) if value == *best => named.push(day.from()),
                Some((best, _)) if value.cmp(best) != better => {}
                Some(_) | None => *slot = Some((value, vec![day.from()])),
            }
        }
    }
    let extreme = |slot: Option<(Paise, Vec<Date>)>| -> Result<BalanceExtreme, ReportError> {
        let (value, days) = slot.ok_or_else(|| invalid("the breakup has no day"))?;
        Ok(BalanceExtreme {
            balance: SignedAmount::from_signed(value)?,
            days,
        })
    };
    Ok(Outcome::Value(BalanceExtremes {
        highest: extreme(highest)?,
        lowest: extreme(lowest)?,
    }))
}

/// Whether `params` asks for the Ledger Monthly Summary's Auto Column, Quarterly (round s57): a
/// comparative layout whose periods are exactly the quarters of the financial year that the period
/// touches, clipped to it, in order ([`crate::params::quarter_periods`]).
fn is_quarterly(params: &ReportParams) -> Result<bool, ReportError> {
    let ColumnSpec::Comparative(periods) = &params.columns else {
        return Ok(false);
    };
    let fy = ledgerly_core::FinancialYear::containing(params.period.from())?;
    Ok(*periods == crate::params::quarter_periods(params.period, fy)?)
}

/// The Ledger Monthly Summary with Auto Column, Quarterly (round s57): one column per quarter of
/// the period holding the ledger's closing balance at the quarter's end, side by side, then a
/// `Total` column, the total of those closing balances. One row, `Closing Balance`, which opens
/// the ledger's vouchers.
///
/// Source, read 2026-12-08: the Cash/Bank Book page
/// (<https://help.tallysolutions.com/cash-bank-book-tally/>), "Compare Data Using Cash/Bank
/// Book": in the Ledger Monthly Summary "Press Alt+N (Auto Column) and select Quarterly"; "Set the
/// Show Total Column to Yes if you want the total of Closing Balances to appear in the report";
/// the screen "displays the Closing Balance of both the quarters side-by-side". The page names no
/// other row; the total is the sum the page names, whatever a sum of balances means to the reader.
/// The screen shows the `Total` column only when Show Total Column is Yes.
fn build_quarterly_summary(
    books: &Books,
    params: &ReportParams,
    master: &Ledger,
    included: &[Included<'_>],
) -> Result<Report, ReportError> {
    let fy = ledgerly_core::FinancialYear::containing(params.period.from())?;
    let quarters = crate::params::expand_columns(params, fy)?;
    let mut balance = signed_amount(master.opening, "opening")?;
    let mut rest = included.iter().peekable();
    let mut cells = Vec::new();
    let mut total = Paise::ZERO;
    for quarter in &quarters {
        let Some(period) = quarter.period else {
            return Err(ReportError::Invalid {
                field: "columns".to_string(),
                reason: format!("quarter {} has no period", quarter.label),
            });
        };
        while let Some(item) = rest.next_if(|i| i.posting.date <= period.to()) {
            balance = balance.checked_add(item.signed)?;
        }
        total = total.checked_add(balance)?;
        cells.push(Cell::Amount(SignedAmount::from_signed(balance)?));
    }
    cells.push(Cell::Amount(SignedAmount::from_signed(total)?));
    let mut columns = quarters;
    columns.push(column("Total"));
    Ok(Report {
        title: format!("Ledger Monthly Summary: {}", master.name),
        params: params.clone(),
        columns,
        rows: vec![ReportRow {
            key: Some(DrillKey::Ledger(master.id)),
            label: "Closing Balance".to_string(),
            depth: 0,
            kind: RowKind::Ledger,
            cells,
        }],
        totals: Vec::new(),
        notes: ledger_notes(books, params),
    })
}

/// Whether `params` asks for the Daily Breakup of Ledger (round s56): a comparative layout whose
/// periods are exactly each day of the report period, in order. Any other comparative list (a
/// gap, another order, a longer column, days short of the period) is not one, and stays refused:
/// the rows are filled by sweeping the postings in date order, so a list out of step with the
/// period would put a posting on the wrong row.
fn is_daily_breakup(params: &ReportParams) -> Result<bool, ReportError> {
    let ColumnSpec::Comparative(periods) = &params.columns else {
        return Ok(false);
    };
    Ok(*periods == crate::params::day_periods(params.period)?)
}

/// The Ledger Monthly Summary (round s44): an `Opening Balance` row as in the ledger vouchers
/// report, then one row per month of the period (the first and last clipped to it), each with the
/// Debit and Credit sums of the month's postings and the balance at its end. Totals: the period's
/// Debit and Credit sums and the closing balance. A month row drills to the ledger.
///
/// Sources, read 2026-12-07: the Cash/Bank Book page
/// (<https://help.tallysolutions.com/cash-bank-book-tally/>): the summary shows the Debit and
/// Credit amounts of the vouchers and the closing balance for each month; the Accounting FAQ
/// (<https://help.tallysolutions.com/accounting-faq/>): F6 (Monthly) on a ledger's vouchers.
///
/// With `daily` (round s56) the rows are each day of the period instead: the Daily Breakup of
/// Ledger. The Cash/Bank Book page, "Daily Breakup of Ledgers" (read 2026-12-08): drill down to the
/// required month and "Press Ctrl+F6 (Daily) to view the Daily Breakup of the Ledger". The page
/// names no columns; the summary's Debit, Credit and Closing Balance are carried over.
fn build_monthly_summary(
    books: &Books,
    params: &ReportParams,
    master: &Ledger,
    included: &[Included<'_>],
    daily: bool,
) -> Result<Report, ReportError> {
    let fy = ledgerly_core::FinancialYear::containing(params.period.from())?;
    // A daily breakup's columns are its days (`is_daily_breakup`), labelled by date.
    let months = crate::params::expand_columns(params, fy)?;
    let from = params.period.from();
    let mut balance = signed_amount(master.opening, "opening")?;
    let mut rest = included.iter().peekable();
    while let Some(item) = rest.next_if(|i| i.posting.date < from) {
        balance = balance.checked_add(item.signed)?;
    }
    let side_cell = |amount: Paise, side: DrCr| {
        if amount == Paise::ZERO {
            Cell::Empty
        } else {
            Cell::Amount(SignedAmount { amount, side })
        }
    };
    let mut rows = vec![ReportRow {
        key: None,
        label: "Opening Balance".to_string(),
        depth: 0,
        kind: RowKind::Text,
        cells: vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Amount(SignedAmount::from_signed(balance)?),
        ],
    }];
    let mut dr_total = Paise::ZERO;
    let mut cr_total = Paise::ZERO;
    for month in months {
        let Some(period) = month.period else {
            return Err(ReportError::Invalid {
                field: "columns".to_string(),
                reason: format!("month {} has no period", month.label),
            });
        };
        let mut dr = Paise::ZERO;
        let mut cr = Paise::ZERO;
        while let Some(item) = rest.next_if(|i| i.posting.date <= period.to()) {
            balance = balance.checked_add(item.signed)?;
            match item.posting.amount.side {
                DrCr::Dr => dr = dr.checked_add(item.posting.amount.amount)?,
                DrCr::Cr => cr = cr.checked_add(item.posting.amount.amount)?,
            }
        }
        dr_total = dr_total.checked_add(dr)?;
        cr_total = cr_total.checked_add(cr)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(master.id)),
            label: month.label,
            depth: 0,
            kind: RowKind::Ledger,
            cells: vec![
                side_cell(dr, DrCr::Dr),
                side_cell(cr, DrCr::Cr),
                Cell::Amount(SignedAmount::from_signed(balance)?),
            ],
        });
    }
    Ok(Report {
        title: if daily {
            format!("Daily Breakup of Ledger: {}", master.name)
        } else {
            format!("Ledger Monthly Summary: {}", master.name)
        },
        params: params.clone(),
        columns: ["Debit", "Credit", "Closing Balance"]
            .into_iter()
            .map(column)
            .collect(),
        rows,
        totals: vec![
            Cell::Amount(SignedAmount::dr(dr_total)),
            Cell::Amount(SignedAmount::cr(cr_total)),
            Cell::Amount(SignedAmount::from_signed(balance)?),
        ],
        notes: ledger_notes(books, params),
    })
}

fn build_ledger_report(
    books: &Books,
    params: &ReportParams,
    master: &Ledger,
    included: &[Included<'_>],
) -> Result<Report, ReportError> {
    let from = params.period.from();
    let mut balance = signed_amount(master.opening, "opening")?;
    let mut in_period = Vec::new();
    for item in included {
        if item.posting.date < from {
            balance = balance.checked_add(item.signed)?;
        } else {
            in_period.push(item);
        }
    }
    let counters = counter_ledgers(books, master.id, &in_period)?;
    let mut rows = vec![balance_row("Opening Balance", RowKind::Text, balance)?];
    let mut dr_total = Paise::ZERO;
    let mut cr_total = Paise::ZERO;
    for item in in_period {
        balance = balance.checked_add(item.signed)?;
        match item.posting.amount.side {
            DrCr::Dr => dr_total = dr_total.checked_add(item.posting.amount.amount)?,
            DrCr::Cr => cr_total = cr_total.checked_add(item.posting.amount.amount)?,
        }
        let particulars = counters
            .get(&item.posting.voucher)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| NO_OTHER_LEDGER.to_string());
        rows.push(voucher_row(books, item.posting, particulars, balance)?);
    }
    rows.push(balance_row("Closing Balance", RowKind::Subtotal, balance)?);
    Ok(Report {
        title: format!("Ledger Vouchers: {}", master.name),
        params: params.clone(),
        columns: [
            "Date",
            "Particulars",
            "Voucher Type",
            "Voucher No",
            "Debit",
            "Credit",
            "Balance",
        ]
        .into_iter()
        .map(column)
        .collect(),
        rows,
        totals: vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Amount(SignedAmount::dr(dr_total)),
            Cell::Amount(SignedAmount::cr(cr_total)),
            Cell::Amount(SignedAmount::from_signed(balance)?),
        ],
        notes: ledger_notes(books, params),
    })
}

fn ledger_notes(books: &Books, params: &ReportParams) -> Vec<String> {
    let mut notes = vec![crate::scenario::words(books, &params.scenario)];
    if params.period.from() < books.company.books_begin {
        notes.push(format!(
            "The period starts before the books begin on {}; the opening balance is as at that date.",
            books.company.books_begin
        ));
    }
    notes
}

/// One voucher row with the running balance after the posting.
fn voucher_row(
    books: &Books,
    posting: &Posting,
    particulars: String,
    balance: Paise,
) -> Result<ReportRow, ReportError> {
    let (debit, credit) = match posting.amount.side {
        DrCr::Dr => (Cell::Amount(posting.amount), Cell::Empty),
        DrCr::Cr => (Cell::Empty, Cell::Amount(posting.amount)),
    };
    let type_name = voucher_type_of(books, posting.type_id)?.name.clone();
    let number = books
        .vouchers
        .get(&posting.voucher)
        .and_then(|v| v.number.as_deref())
        .map_or(Cell::Empty, |n| Cell::Text(n.to_owned()));
    Ok(ReportRow {
        key: Some(DrillKey::Voucher(posting.voucher)),
        label: particulars.clone(),
        depth: 0,
        kind: RowKind::Voucher,
        cells: vec![
            Cell::Date(posting.date),
            Cell::Text(particulars),
            Cell::Text(type_name),
            number,
            debit,
            credit,
            Cell::Amount(SignedAmount::from_signed(balance)?),
        ],
    })
}

/// A row that shows only a balance in the last column.
fn balance_row(label: &str, kind: RowKind, balance: Paise) -> Result<ReportRow, ReportError> {
    Ok(ReportRow {
        key: None,
        label: label.to_string(),
        depth: 0,
        kind,
        cells: vec![
            Cell::Empty,
            Cell::Text(label.to_string()),
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Amount(SignedAmount::from_signed(balance)?),
        ],
    })
}

/// For each voucher shown, the names of the other ledgers it posts to, joined with `, `.
fn counter_ledgers(
    books: &Books,
    this: LedgerId,
    shown: &[&Included<'_>],
) -> Result<BTreeMap<VoucherId, String>, ReportError> {
    let wanted: BTreeSet<VoucherId> = shown.iter().map(|i| i.posting.voucher).collect();
    let mut seen: BTreeMap<VoucherId, Vec<LedgerId>> = BTreeMap::new();
    for posting in &books.postings {
        if posting.ledger == this || !wanted.contains(&posting.voucher) {
            continue;
        }
        let ids = seen.entry(posting.voucher).or_default();
        if !ids.contains(&posting.ledger) {
            ids.push(posting.ledger);
        }
    }
    let mut out = BTreeMap::new();
    for (voucher, ids) in seen {
        let mut names = Vec::with_capacity(ids.len());
        for id in ids {
            let ledger = books
                .masters
                .ledgers
                .get(&id)
                .ok_or_else(|| ReportError::NotFound {
                    what: format!("ledger {} named by voucher {}", id.0, voucher.0),
                })?;
            names.push(ledger.name.as_str());
        }
        out.insert(voucher, names.join(", "));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Group summary
// ---------------------------------------------------------------------------------------------

/// Summary of one group as of `params.as_of`: its sub-groups and ledgers one level down.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not `GroupSummary(group)`, `as_of` precedes the
/// books, a stored amount is negative, or an included posting precedes `books_begin`;
/// [`ReportError::NotFound`] when the group or a posting's voucher type does not exist;
/// [`ReportError::Money`] on overflow.
pub fn group_summary(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<Report>, ReportError> {
    Ok(match summary(books, params, group, false)? {
        Outcome::Value((report, _)) => Outcome::Value(report),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// [`group_summary`] with the rows it leaves out as nil kept, each flagged `true` where the
/// single report shows it (round s41, Auto Column; see `crate::columns`).
pub(crate) fn group_summary_rows(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    summary(books, params, group, true)
}

fn summary(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
    keep_nil: bool,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    if params.kind != ReportKind::GroupSummary(group) {
        return Err(wrong_kind("the group summary engine"));
    }
    let master = books
        .masters
        .groups
        .get(&group)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("group {}", group.0),
        })?;
    let mut checked = params.clone();
    if params.filter.ledgers.is_empty()
        && row_filter::in_groups(books, Some(group), &params.filter.groups)?
    {
        // The filter of the report this one was drilled from: it selects the whole group.
        checked.filter.groups.clear();
    }
    if let Some(unsupported) = unsupported_params(&checked, GROUP_NAME) {
        return Ok(unsupported);
    }
    if params.as_of < books.company.books_begin {
        return Err(ReportError::Invalid {
            field: "as_of".to_string(),
            reason: format!(
                "{} is before the books begin on {}",
                params.as_of, books.company.books_begin
            ),
        });
    }
    let members = members_of(books, group);
    let year = YearStart::of(books, params)?;
    if year.is_later() && members.iter().any(|l| is_profit_and_loss(l)) {
        return Ok(unsupported_profit_and_loss());
    }
    let member_ids: BTreeSet<LedgerId> = members.iter().map(|l| l.id).collect();
    let included = match collect(books, &params.scenario, &year, params.as_of, |p| {
        member_ids.contains(&p.ledger)
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported(reason) => {
            return Ok(unsupported_scenario(GROUP_NAME, reason));
        }
    };
    let mut balances = match openings(&members, &year)? {
        Outcome::Value(openings) => openings,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    for item in &included {
        if let Some(b) = balances.get_mut(&item.posting.ledger) {
            *b = b.checked_add(item.signed)?;
        }
    }
    build_group_report(
        books,
        params,
        master.name.as_str(),
        group,
        &members,
        &balances,
        keep_nil,
    )
    .map(Outcome::Value)
}

/// The ledgers in `group` or in a group below it.
pub(crate) fn members_of(books: &Books, group: GroupId) -> Vec<&Ledger> {
    let subtree = descendants(books, group);
    books
        .masters
        .ledgers
        .values()
        .filter(|l| l.group.is_some_and(|g| subtree.contains(&g)))
        .collect()
}

/// The balance each of `members` starts the year with.
pub(crate) fn openings(
    members: &[&Ledger],
    year: &YearStart<'_>,
) -> Result<Outcome<BTreeMap<LedgerId, Paise>>, ReportError> {
    let mut out = BTreeMap::new();
    for l in members {
        match year.opening(l)? {
            Outcome::Value(start) => out.insert(l.id, start),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
    }
    Ok(Outcome::Value(out))
}

/// The group and every group below it. Cycles in a corrupt tree are visited once.
pub(crate) fn descendants(books: &Books, root: GroupId) -> BTreeSet<GroupId> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        stack.extend(
            books
                .masters
                .groups
                .values()
                .filter(|g| g.parent == Some(id))
                .map(|g| g.id),
        );
    }
    seen
}

fn build_group_report(
    books: &Books,
    params: &ReportParams,
    group_name: &str,
    group: GroupId,
    members: &[&Ledger],
    balances: &BTreeMap<LedgerId, Paise>,
    keep_nil: bool,
) -> Result<(Report, Vec<bool>), ReportError> {
    let balance_of = |id: LedgerId| balances.get(&id).copied().unwrap_or(Paise::ZERO);
    // Each row with its balance and whether the single report shows it.
    let mut shown: Vec<(ReportRow, Paise, bool)> = Vec::new();
    let mut net = Paise::ZERO;

    for child in books
        .masters
        .groups
        .values()
        .filter(|g| g.parent == Some(group))
    {
        let sub = descendants(books, child.id);
        let mut child_net = Paise::ZERO;
        let mut any = false;
        for l in members
            .iter()
            .filter(|l| l.group.is_some_and(|g| sub.contains(&g)))
        {
            let b = balance_of(l.id);
            child_net = child_net.checked_add(b)?;
            any = any || !b.is_zero();
        }
        net = net.checked_add(child_net)?;
        if any || keep_nil {
            let row = summary_row(
                DrillKey::Group(child.id),
                &child.name,
                RowKind::Group,
                child_net,
            )?;
            shown.push((row, child_net, any));
        }
    }
    for l in members.iter().filter(|l| l.group == Some(group)) {
        let b = balance_of(l.id);
        net = net.checked_add(b)?;
        if !b.is_zero() || keep_nil {
            shown.push((
                summary_row(DrillKey::Ledger(l.id), &l.name, RowKind::Ledger, b)?,
                b,
                !b.is_zero(),
            ));
        }
    }
    let mut dr_total = Paise::ZERO;
    let mut cr_total = Paise::ZERO;
    let mut rows = Vec::with_capacity(shown.len().saturating_add(1));
    let mut flags = Vec::with_capacity(shown.len().saturating_add(1));
    for (row, b, on) in shown {
        if b.is_negative() {
            cr_total = cr_total.checked_add(b.checked_neg()?)?;
        } else {
            dr_total = dr_total.checked_add(b)?;
        }
        rows.push(row);
        flags.push(on);
    }
    flags.push(true);
    rows.push(ReportRow {
        key: None,
        label: format!("Net balance of {group_name}"),
        depth: 0,
        kind: RowKind::Subtotal,
        cells: balance_cells(net)?,
    });
    let report = Report {
        title: format!("Group Summary: {group_name}"),
        params: params.clone(),
        columns: vec![column("Debit"), column("Credit")],
        rows,
        totals: vec![
            Cell::Amount(SignedAmount::dr(dr_total)),
            Cell::Amount(SignedAmount::cr(cr_total)),
        ],
        notes: vec![
            crate::scenario::words(books, &params.scenario),
            format!("Closing balances as of {}.", params.as_of),
        ],
    };
    Ok((report, flags))
}

fn summary_row(
    key: DrillKey,
    label: &str,
    kind: RowKind,
    balance: Paise,
) -> Result<ReportRow, ReportError> {
    Ok(ReportRow {
        key: Some(key),
        label: label.to_string(),
        depth: 0,
        kind,
        cells: balance_cells(balance)?,
    })
}

// ---------------------------------------------------------------------------------------------
// Group ledgers
// ---------------------------------------------------------------------------------------------

/// One line of the group ledgers report: a ledger or a rolled-up sub-group.
#[derive(Default, Clone, Copy)]
pub(crate) struct Movement {
    pub(crate) opening: Paise,
    pub(crate) debit: Paise,
    pub(crate) credit: Paise,
    pub(crate) closing: Paise,
}

impl Movement {
    pub(crate) fn add(&mut self, other: Movement) -> Result<(), ReportError> {
        self.opening = self.opening.checked_add(other.opening)?;
        self.debit = self.debit.checked_add(other.debit)?;
        self.credit = self.credit.checked_add(other.credit)?;
        self.closing = self.closing.checked_add(other.closing)?;
        Ok(())
    }
}

/// A side-tagged amount cell for a debit-positive balance; nil reads as a debit of nil.
pub(crate) fn side_cell(balance: Paise) -> Result<Cell, ReportError> {
    Ok(Cell::Amount(SignedAmount::from_signed(balance)?))
}

/// An amount cell for a total of one side; empty when nil.
pub(crate) fn flow_cell(amount: Paise, side: DrCr) -> Cell {
    if amount.is_zero() {
        Cell::Empty
    } else {
        Cell::Amount(SignedAmount { amount, side })
    }
}

fn movement_cells(gstin: Cell, m: Movement) -> Result<Vec<Cell>, ReportError> {
    Ok(vec![
        gstin,
        side_cell(m.opening)?,
        flow_cell(m.debit, DrCr::Dr),
        flow_cell(m.credit, DrCr::Cr),
        side_cell(m.closing)?,
    ])
}

/// Each member ledger's opening (`openings`, moved by every posting before `from`), debits and
/// credits posted from `from`, and closing balance over `included`.
pub(crate) fn movements(
    openings: &BTreeMap<LedgerId, Paise>,
    included: &[Included<'_>],
    from: Date,
) -> Result<BTreeMap<LedgerId, Movement>, ReportError> {
    let mut lines: BTreeMap<LedgerId, Movement> = BTreeMap::new();
    for (id, opening) in openings {
        let opening = *opening;
        lines.insert(
            *id,
            Movement {
                opening,
                closing: opening,
                ..Movement::default()
            },
        );
    }
    for item in included {
        let Some(m) = lines.get_mut(&item.posting.ledger) else {
            continue;
        };
        m.closing = m.closing.checked_add(item.signed)?;
        if item.posting.date < from {
            m.opening = m.opening.checked_add(item.signed)?;
        } else {
            match item.posting.amount.side {
                DrCr::Dr => m.debit = m.debit.checked_add(item.posting.amount.amount)?,
                DrCr::Cr => m.credit = m.credit.checked_add(item.posting.amount.amount)?,
            }
        }
    }
    Ok(lines)
}

/// The rows of the group ledgers report (its direct sub-groups, then its own ledgers) and the
/// sum of every figure over them.
/// With `keep_nil`, a sub-group with nothing in any figure is kept too; beside each row is
/// whether the report shows it.
fn group_rows(
    books: &Books,
    group: GroupId,
    members: &[&Ledger],
    lines: &BTreeMap<LedgerId, Movement>,
    keep_nil: bool,
) -> Result<(Vec<ReportRow>, Vec<bool>, Movement), ReportError> {
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    let mut total = Movement::default();
    for child in books
        .masters
        .groups
        .values()
        .filter(|g| g.parent == Some(group))
    {
        let sub = descendants(books, child.id);
        let mut sum = Movement::default();
        for l in members
            .iter()
            .filter(|l| l.group.is_some_and(|g| sub.contains(&g)))
        {
            sum.add(lines.get(&l.id).copied().unwrap_or_default())?;
        }
        total.add(sum)?;
        let quiet = sum.opening.is_zero()
            && sum.debit.is_zero()
            && sum.credit.is_zero()
            && sum.closing.is_zero();
        if !quiet || keep_nil {
            rows.push(ReportRow {
                key: Some(DrillKey::Group(child.id)),
                label: child.name.clone(),
                depth: 0,
                kind: RowKind::Group,
                cells: movement_cells(Cell::Empty, sum)?,
            });
            shown.push(!quiet);
        }
    }
    for l in members.iter().filter(|l| l.group == Some(group)) {
        let m = lines.get(&l.id).copied().unwrap_or_default();
        total.add(m)?;
        let gstin = l
            .party_latest()
            .and_then(|p| p.gstin.clone())
            .map_or(Cell::Empty, |g| Cell::Text(g.as_str().to_string()));
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(l.id)),
            label: l.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: movement_cells(gstin, m)?,
        });
        shown.push(true);
    }
    Ok((rows, shown, total))
}

/// The ledgers directly in `group` and its direct sub-groups (rolled up), each with the balance
/// at the start of `params.period`, the debits and credits posted from then to `params.as_of`,
/// and the closing balance at `params.as_of`; a final `Subtotal` row carries the group's closing
/// balance (the figure the balance sheet shows for the group). A ledger is listed even when
/// nil; a sub-group with nothing in any of its figures is left out. The GSTIN column is the
/// ledger's GSTIN, empty for a sub-group or a ledger without one.
///
/// # Errors
/// As [`group_summary`]; the period's start before the books begin is not an error (the opening
/// is then as at the master's opening balance).
pub fn group_ledgers(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<Report>, ReportError> {
    Ok(ledgers_of_group(books, params, group, false)?.map(|(report, _)| report))
}

/// [`group_ledgers`] with every row it could show (round s58): a sub-group with nothing in any
/// figure is kept too, and beside each row is whether [`group_ledgers`] shows it, for setting
/// columns side by side ([`crate::columns::group_ledgers_columns`]).
///
/// # Errors
/// As [`group_ledgers`].
pub fn group_ledgers_rows(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    ledgers_of_group(books, params, group, true)
}

fn ledgers_of_group(
    books: &Books,
    params: &ReportParams,
    group: GroupId,
    keep_nil: bool,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    if params.kind != ReportKind::GroupLedgers(group) {
        return Err(wrong_kind("the group ledgers engine"));
    }
    let master = books
        .masters
        .groups
        .get(&group)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("group {}", group.0),
        })?;
    if let Some(unsupported) = unsupported_params(params, GROUP_NAME) {
        return Ok(unsupported);
    }
    if params.as_of < books.company.books_begin {
        return Err(ReportError::Invalid {
            field: "as_of".to_string(),
            reason: format!(
                "{} is before the books begin on {}",
                params.as_of, books.company.books_begin
            ),
        });
    }
    let members = members_of(books, group);
    let year = YearStart::of(books, params)?;
    if year.is_later() && members.iter().any(|l| is_profit_and_loss(l)) {
        return Ok(unsupported_profit_and_loss());
    }
    let member_ids: BTreeSet<LedgerId> = members.iter().map(|l| l.id).collect();
    let included = match collect(books, &params.scenario, &year, params.as_of, |p| {
        member_ids.contains(&p.ledger)
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported(reason) => {
            return Ok(unsupported_scenario(GROUP_NAME, reason));
        }
    };
    let from = params.period.from();
    let openings = match openings(&members, &year)? {
        Outcome::Value(openings) => openings,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let lines = movements(&openings, &included, from)?;
    let (mut rows, mut shown, total) = group_rows(books, group, &members, &lines, keep_nil)?;
    shown.push(true);
    rows.push(ReportRow {
        key: None,
        label: format!("Total of {}", master.name),
        depth: 0,
        kind: RowKind::Subtotal,
        cells: vec![
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            Cell::Empty,
            side_cell(total.closing)?,
        ],
    });
    Ok(Outcome::Value((
        Report {
            title: format!("Group Ledgers: {}", master.name),
            params: params.clone(),
            columns: ["GSTIN", "Opening", "Debit", "Credit", "Closing"]
                .into_iter()
                .map(column)
                .collect(),
            rows,
            totals: vec![],
            notes: vec![
                crate::scenario::words(books, &params.scenario),
                format!(
                    "Opening is the balance at {}; Debit and Credit are posted from then to {}.",
                    from, params.as_of
                ),
            ],
        },
        shown,
    )))
}
