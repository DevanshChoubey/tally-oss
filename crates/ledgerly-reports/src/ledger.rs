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
//! an `Opening Balance` row (the ledger's opening balance plus every included posting dated before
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
//! per ledger directly in the group, with the closing balance as of `params.as_of` (opening plus
//! included postings dated on or before it). Rows with a nil balance are left out; a final
//! `Subtotal` row shows the net balance of the group. The totals are the sums of the Debit and
//! Credit columns. `params.detail` plays no part: the summary is always one level down; drill
//! into a row for more.
//!
//! # Unsupported (never guessed)
//!
//! Comparative columns other than a daily breakup (and monthly columns on the group summary), filters, `exceptions_only`, a
//! named scenario over memorandum or reversing-journal postings, and the reserved Profit and Loss
//! ledger (its balance folds in prior-year profit at query time, spec 6.1, which no card computes
//! yet).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, GroupId, LedgerId, Outcome, Paise, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, Ledger, Posting, ReservedLedger, Scenario, VoucherStatus, VoucherType,
};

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
struct Included<'a> {
    posting: &'a Posting,
    signed: Paise,
}

/// Result of selecting postings.
enum Collected<'a> {
    Postings(Vec<Included<'a>>),
    Unsupported,
}

/// What a posting contributes under the scenario.
enum Inclusion {
    Include,
    Exclude,
    Unsupported,
}

fn inclusion(posting: &Posting, voucher_type: &VoucherType, scenario: &Scenario) -> Inclusion {
    // Spec invariant 3: memorandum and reversing vouchers never touch base balances; only a named
    // scenario could include them, and no rule says how, so a named scenario is unsupported.
    match voucher_type.base {
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => {
            return match scenario {
                Scenario::Actual => Inclusion::Exclude,
                Scenario::Including(statuses) if statuses.is_empty() => Inclusion::Exclude,
                Scenario::Including(_) => Inclusion::Unsupported,
            };
        }
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => {}
    }
    let included = match posting.status {
        // Post-dated vouchers enter the books on their date; the caller cuts at the end date.
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        // A cancelled voucher keeps its number but has no amounts.
        VoucherStatus::Cancelled => false,
        VoucherStatus::Optional => match scenario {
            Scenario::Actual => false,
            Scenario::Including(statuses) => statuses.contains(&VoucherStatus::Optional),
        },
    };
    if included {
        Inclusion::Include
    } else {
        Inclusion::Exclude
    }
}

/// Postings selected by `keep`, dated on or before `cut`, that count under `scenario`.
fn collect<'a>(
    books: &'a Books,
    scenario: &Scenario,
    cut: Date,
    keep: impl Fn(&Posting) -> bool,
) -> Result<Collected<'a>, ReportError> {
    let mut out = Vec::new();
    for posting in &books.postings {
        if posting.date > cut || !keep(posting) {
            continue;
        }
        let voucher_type = voucher_type_of(books, posting.type_id)?;
        match inclusion(posting, voucher_type, scenario) {
            Inclusion::Exclude => continue,
            Inclusion::Unsupported => return Ok(Collected::Unsupported),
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
        ColumnSpec::Comparative(_) | ColumnSpec::Monthly => {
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

fn unsupported_scenario<T>(report: &str) -> Outcome<T> {
    Outcome::unsupported(
        format!("{report}: memorandum or reversing journal vouchers in a named scenario"),
        "no rule defines whether a named scenario includes them; use the actual scenario",
    )
}

fn unsupported_profit_and_loss<T>(report: &str) -> Outcome<T> {
    Outcome::unsupported(
        format!("{report}: the Profit and Loss ledger"),
        "its balance folds in prior-year profit at query time, which is not computed yet",
    )
}

/// `true` for the reserved Profit and Loss ledger.
fn is_profit_and_loss(ledger: &Ledger) -> bool {
    match ledger.reserved {
        Some(ReservedLedger::ProfitAndLoss) => true,
        Some(ReservedLedger::Cash | ReservedLedger::InvoiceRounding) | None => false,
    }
}

fn status_name(status: VoucherStatus) -> &'static str {
    match status {
        VoucherStatus::Regular => "Regular",
        VoucherStatus::Optional => "Optional",
        VoucherStatus::PostDated => "PostDated",
        VoucherStatus::Cancelled => "Cancelled",
    }
}

fn scenario_note(scenario: &Scenario) -> String {
    match scenario {
        Scenario::Actual => "Scenario: Actual.".to_string(),
        Scenario::Including(statuses) => {
            let names: Vec<&str> = statuses.iter().map(|s| status_name(*s)).collect();
            format!("Scenario: Actual plus {}.", names.join(", "))
        }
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

/// Vouchers of one ledger over `params.period`, with opening, running and closing balance.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not `LedgerVouchers(ledger)`, the period ends
/// before the books begin, a stored amount is negative, or an included posting precedes
/// `books_begin`; [`ReportError::NotFound`] when the ledger, a counter ledger or a voucher type
/// does not exist; [`ReportError::Money`] on overflow.
pub fn ledger_vouchers(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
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
    let monthly = params.columns == ColumnSpec::Monthly || daily;
    let checked = if monthly {
        let mut single = params.clone();
        single.columns = ColumnSpec::Single;
        unsupported_params(&single, LEDGER_NAME)
    } else {
        unsupported_params(params, LEDGER_NAME)
    };
    if let Some(unsupported) = checked {
        return Ok(unsupported);
    }
    if is_profit_and_loss(master) {
        return Ok(unsupported_profit_and_loss(LEDGER_NAME));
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
    let mut included = match collect(books, &params.scenario, params.period.to(), |p| {
        p.ledger == ledger
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported => return Ok(unsupported_scenario(LEDGER_NAME)),
    };
    // Stable sort: lines of one voucher keep their stored order.
    included.sort_by_key(|i| (i.posting.date, i.posting.voucher));
    if monthly {
        return build_monthly_summary(books, params, master, &included, daily).map(Outcome::Value);
    }
    build_ledger_report(books, params, master, &included).map(Outcome::Value)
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
    let mut notes = vec![scenario_note(&params.scenario)];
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
        .and_then(|v| v.number.clone())
        .map_or(Cell::Empty, Cell::Text);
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
    let subtree = descendants(books, group);
    let members: Vec<&Ledger> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.group.is_some_and(|g| subtree.contains(&g)))
        .collect();
    if members.iter().any(|l| is_profit_and_loss(l)) {
        return Ok(unsupported_profit_and_loss(GROUP_NAME));
    }
    let member_ids: BTreeSet<LedgerId> = members.iter().map(|l| l.id).collect();
    let included = match collect(books, &params.scenario, params.as_of, |p| {
        member_ids.contains(&p.ledger)
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported => return Ok(unsupported_scenario(GROUP_NAME)),
    };
    let mut balances: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    for l in &members {
        balances.insert(l.id, signed_amount(l.opening, "opening")?);
    }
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

/// The group and every group below it. Cycles in a corrupt tree are visited once.
fn descendants(books: &Books, root: GroupId) -> BTreeSet<GroupId> {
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
            scenario_note(&params.scenario),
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
struct Movement {
    opening: Paise,
    debit: Paise,
    credit: Paise,
    closing: Paise,
}

impl Movement {
    fn add(&mut self, other: Movement) -> Result<(), ReportError> {
        self.opening = self.opening.checked_add(other.opening)?;
        self.debit = self.debit.checked_add(other.debit)?;
        self.credit = self.credit.checked_add(other.credit)?;
        self.closing = self.closing.checked_add(other.closing)?;
        Ok(())
    }
}

/// A side-tagged amount cell for a debit-positive balance; nil reads as a debit of nil.
fn side_cell(balance: Paise) -> Result<Cell, ReportError> {
    Ok(Cell::Amount(SignedAmount::from_signed(balance)?))
}

/// An amount cell for a total of one side; empty when nil.
fn flow_cell(amount: Paise, side: DrCr) -> Cell {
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

/// Each member ledger's opening (the master's, moved by every posting before `from`), debits and
/// credits posted from `from`, and closing balance over `included`.
fn movements(
    members: &[&Ledger],
    included: &[Included<'_>],
    from: Date,
) -> Result<BTreeMap<LedgerId, Movement>, ReportError> {
    let mut lines: BTreeMap<LedgerId, Movement> = BTreeMap::new();
    for l in members {
        let opening = signed_amount(l.opening, "opening")?;
        lines.insert(
            l.id,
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
fn group_rows(
    books: &Books,
    group: GroupId,
    members: &[&Ledger],
    lines: &BTreeMap<LedgerId, Movement>,
) -> Result<(Vec<ReportRow>, Movement), ReportError> {
    let mut rows = Vec::new();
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
        if !quiet {
            rows.push(ReportRow {
                key: Some(DrillKey::Group(child.id)),
                label: child.name.clone(),
                depth: 0,
                kind: RowKind::Group,
                cells: movement_cells(Cell::Empty, sum)?,
            });
        }
    }
    for l in members.iter().filter(|l| l.group == Some(group)) {
        let m = lines.get(&l.id).copied().unwrap_or_default();
        total.add(m)?;
        let gstin = l
            .party
            .as_ref()
            .and_then(|p| p.gstin.as_ref())
            .map_or(Cell::Empty, |g| Cell::Text(g.as_str().to_string()));
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(l.id)),
            label: l.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: movement_cells(gstin, m)?,
        });
    }
    Ok((rows, total))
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
    let subtree = descendants(books, group);
    let members: Vec<&Ledger> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.group.is_some_and(|g| subtree.contains(&g)))
        .collect();
    if members.iter().any(|l| is_profit_and_loss(l)) {
        return Ok(unsupported_profit_and_loss(GROUP_NAME));
    }
    let member_ids: BTreeSet<LedgerId> = members.iter().map(|l| l.id).collect();
    let included = match collect(books, &params.scenario, params.as_of, |p| {
        member_ids.contains(&p.ledger)
    })? {
        Collected::Postings(v) => v,
        Collected::Unsupported => return Ok(unsupported_scenario(GROUP_NAME)),
    };
    let from = params.period.from();
    let lines = movements(&members, &included, from)?;
    let (mut rows, total) = group_rows(books, group, &members, &lines)?;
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
    Ok(Outcome::Value(Report {
        title: format!("Group Ledgers: {}", master.name),
        params: params.clone(),
        columns: ["GSTIN", "Opening", "Debit", "Credit", "Closing"]
            .into_iter()
            .map(column)
            .collect(),
        rows,
        totals: vec![],
        notes: vec![
            scenario_note(&params.scenario),
            format!(
                "Opening is the balance at {}; Debit and Credit are posted from then to {}.",
                from, params.as_of
            ),
        ],
    }))
}
