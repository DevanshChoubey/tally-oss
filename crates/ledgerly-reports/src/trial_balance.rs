//! Trial balance. **Card RP2** implements this module.
//!
//! Frozen interface (plan card RP2):
//!
//! ```text
//! pub fn trial_balance(books: &Books, params: &ReportParams) -> Result<Outcome<Report>, ReportError>;
//! ```
//!
//! The report shows the closing balance of every ledger as of `params.as_of`, rolled up through the
//! group tree, in a Debit and a Credit column. A ledger's closing balance is its opening balance
//! plus the included postings dated on or before `as_of`. Opening balances may be unbalanced
//! (spec invariant 4); the difference is an explicit [`RowKind::Difference`] row on the short side
//! so both columns total the same. Postings that do not balance among themselves are corrupt input
//! and are a [`ReportError::Invalid`], never absorbed into that row.
//!
//! The opening stock of the stock items is an opening balance on no ledger, so it has a row of its
//! own, a debit before the difference (round s110): the figure the Profit & Loss A/c opens with and
//! the Balance Sheet deducts ([`crate::opening_stock`]). The difference in opening balances is then
//! the one the Balance Sheet shows. The closing stock is not shown: "the Trial Balance does not
//! display the closing stock" (<https://help.tallysolutions.com/trial-balance-tally/>, read
//! 2026-12-21); no page read says how it lists an item's opening stock, so the row is ours. Opening
//! stock that cannot be valued leaves the row, the difference and the totals `Unsupported`, and
//! every ledger as it is.
//!
//! TallyPrime keeps the predefined Profit & Loss A/c under Primary, not under a group, and carries
//! the previous year's profit or loss as its opening balance
//! (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>, read
//! 2026-11-27). Its balance is a depth-0 ledger row after the primary groups, shown when it is not
//! zero, and it counts in both totals. Any other ledger without a group is corrupt input.
//!
//! A filter by ledger or group lists the ledgers it selects, one row each, with their own total;
//! the report's totals stay those of the whole trial balance ([`crate::row_filter`]).
//!
//! Unsupported (never guessed): comparative and monthly columns, filters by voucher type or item,
//! `exceptions_only`, and a scenario naming statuses over memorandum or reversing-journal postings
//! (one naming voucher types takes them, see [`crate::scenario`]). Comparative and monthly columns
//! are `crate::columns::trial_balance_columns`, which runs this report once per column (round s41).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, GroupId, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{Books, Group, Ledger, ReservedLedger, Scenario};

use crate::row_filter;
use crate::scenario::{self, Inclusion};
use crate::{
    Cell, ColumnHeader, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportFilter,
    ReportKind, ReportParams, ReportRow, RowKind,
};

/// Label of the explicit opening-difference row.
const DIFFERENCE_LABEL: &str = "Difference in opening balances";

/// Label of the opening stock of the stock items.
const OPENING_STOCK_LABEL: &str = "Opening stock";

/// Deepest group nesting the report follows. `ReportRow::depth` is a `u8`.
const MAX_DEPTH: u8 = 200;

/// The trial balance and the closing balance (debit positive) of every ledger it was built from.
type Run = (Report, BTreeMap<LedgerId, Paise>);

/// The checks and the computation behind [`trial_balance`] and [`ledger_closing`].
fn run(books: &Books, params: &ReportParams) -> Result<Outcome<Run>, ReportError> {
    Ok(match run_rows(books, params, false, true)? {
        Outcome::Value((report, _, balances)) => Outcome::Value((report, balances)),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// The trial balance with every row the books could show and, beside each row, whether the
/// single report shows it (round s41, Auto Column): a row is left out only when its balance is
/// nil, so a kept row that is not shown carries the cells of a nil balance (both blank). With
/// `keep_nil` false only shown rows are built.
type RunRows = (Report, Vec<bool>, BTreeMap<LedgerId, Paise>);

fn run_rows(
    books: &Books,
    params: &ReportParams,
    keep_nil: bool,
    with_items: bool,
) -> Result<Outcome<RunRows>, ReportError> {
    if params.kind != ReportKind::TrialBalance {
        return Err(ReportError::Invalid {
            field: "kind".to_string(),
            reason: "the trial balance engine only runs the trial balance".to_string(),
        });
    }
    if let Some(unsupported) = unsupported_params(params) {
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
    let movement = match movement_by_ledger(books, params)? {
        Movement::Totals(m) => m,
        Movement::Unsupported(what, reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    let (balances, opening_net) = closing_balances(books, &movement)?;
    let items = if with_items {
        crate::opening_stock::items(books)?
    } else {
        Outcome::Value(Paise::ZERO)
    };
    let (report, shown) = build_report(books, params, &balances, (opening_net, items), keep_nil)?;
    Ok(Outcome::Value((report, shown, balances)))
}

/// Builds the trial balance as of `params.as_of` (spec 6.2).
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not a trial balance, `as_of` precedes the
/// company's `books_begin`, a stored amount is negative, a posting precedes `books_begin`, the
/// included postings do not balance, or a ledger cannot be reached from a primary group;
/// [`ReportError::NotFound`] when a posting names a ledger or voucher type that does not exist;
/// [`ReportError::Money`] on overflow.
pub fn trial_balance(books: &Books, params: &ReportParams) -> Result<Outcome<Report>, ReportError> {
    if row_filter::ledgers_only(&params.filter) {
        // The whole report is run first, so every check it makes is made and its totals are kept.
        let whole = ReportParams {
            detail: Detail::Detailed,
            filter: ReportFilter::default(),
            ..params.clone()
        };
        return Ok(match run(books, &whole)? {
            Outcome::Value((report, _)) => {
                Outcome::Value(row_filter::selected_ledgers(books, report, params)?)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        });
    }
    Ok(match run(books, params)? {
        Outcome::Value((report, _)) => Outcome::Value(report),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// [`trial_balance`] with the rows it leaves out as nil kept, each flagged: `true` where the
/// single report shows the row. Every column of an Auto Column report then has the same rows, in
/// the same order (`crate::columns`).
pub(crate) fn trial_balance_rows(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    Ok(match run_rows(books, params, true, true)? {
        Outcome::Value((report, shown, _)) => Outcome::Value((report, shown)),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// [`trial_balance`] of the ledgers alone, without the opening stock of the stock items: every row
/// has a group or a ledger behind it, or is the ledgers' own difference in opening balances. For
/// setting the ledgers against another program's.
///
/// # Errors
/// As [`trial_balance`].
pub fn ledger_trial_balance(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    Ok(run_rows(books, params, false, false)?.map(|(report, _, _)| report))
}

/// One ledger's closing balance, as the trial balance works it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerClosing {
    /// The balance is nil (zero), so the trial balance shows no row for the ledger. TallyPrime's
    /// word for a zero balance is "Nil" ("Setting the Opening Balances of Ledgers to Nil",
    /// <https://help.tallysolutions.com/docs/te9rel66/Reports/Display_Registers_Ledgers/Set_Opbalances_to_Zero.htm>,
    /// read 2026-12-05).
    Nil,
    /// A debit or credit balance: the amount on the ledger's row.
    Balance(SignedAmount),
}

/// `ledger`'s closing balance as of `params.as_of`, from the same computation as
/// [`trial_balance`]: every check that report makes is made, so a balance is given only when the
/// trial balance itself would be. A ledger that is not in the books is `Unsupported`.
///
/// # Errors
/// As [`trial_balance`].
pub fn ledger_closing(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
) -> Result<Outcome<LedgerClosing>, ReportError> {
    let balances = match run(books, params)? {
        Outcome::Value((_, balances)) => balances,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let Some(balance) = balances.get(&ledger).copied() else {
        return Ok(Outcome::unsupported(
            "ledger balance",
            "the ledger is not in the books",
        ));
    };
    Ok(Outcome::Value(if balance.is_zero() {
        LedgerClosing::Nil
    } else if balance.is_negative() {
        LedgerClosing::Balance(SignedAmount::cr(balance.checked_neg()?))
    } else {
        LedgerClosing::Balance(SignedAmount::dr(balance))
    }))
}

/// Parameters this card does not compute.
fn unsupported_params<T>(params: &ReportParams) -> Option<Outcome<T>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_) | ColumnSpec::Monthly | ColumnSpec::ValuationMethods => {
            return Some(Outcome::unsupported(
                "trial balance: comparative or monthly columns",
                "only the single closing-balance column pair is computed; run one report per period",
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
            "trial balance: filters",
            "only a ledger or group filter on the single-column report selects its rows; clear the filter",
        ));
    }
    if params.exceptions_only {
        return Some(Outcome::unsupported(
            "trial balance: exceptions only",
            "no exception rules are defined for the trial balance",
        ));
    }
    None
}

/// Net movement (debit positive) per ledger, or the reason it cannot be computed.
enum Movement {
    Totals(BTreeMap<LedgerId, Paise>),
    Unsupported(&'static str, &'static str),
}

fn movement_by_ledger(books: &Books, params: &ReportParams) -> Result<Movement, ReportError> {
    scenario::check(books, &params.scenario)?;
    let mut by_ledger: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    let mut net = Paise::ZERO;
    for posting in &books.postings {
        if posting.date > params.as_of {
            continue;
        }
        match scenario::posting(books, posting, &params.scenario, params.as_of)? {
            Inclusion::Exclude => continue,
            Inclusion::Unsupported(reason) => {
                return Ok(Movement::Unsupported(
                    "trial balance: Memorandum or reversing journal vouchers in a named scenario",
                    reason,
                ));
            }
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
        if !books.masters.ledgers.contains_key(&posting.ledger) {
            return Err(ReportError::NotFound {
                what: format!(
                    "ledger {} named by voucher {}",
                    posting.ledger.0, posting.voucher.0
                ),
            });
        }
        let signed = signed_amount(posting.amount, "postings")?;
        let entry = by_ledger.entry(posting.ledger).or_insert(Paise::ZERO);
        *entry = entry.checked_add(signed)?;
        net = net.checked_add(signed)?;
    }
    if !net.is_zero() {
        return Err(ReportError::Invalid {
            field: "postings".to_string(),
            reason: format!(
                "debits and credits of the included postings differ by {} paise",
                net.get()
            ),
        });
    }
    Ok(Movement::Totals(by_ledger))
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

/// Closing balance (debit positive) of every ledger, and the net of all opening balances.
fn closing_balances(
    books: &Books,
    movement: &BTreeMap<LedgerId, Paise>,
) -> Result<(BTreeMap<LedgerId, Paise>, Paise), ReportError> {
    let mut balances = BTreeMap::new();
    let mut opening_net = Paise::ZERO;
    for (id, ledger) in &books.masters.ledgers {
        let opening = signed_amount(ledger.opening, "opening")?;
        opening_net = opening_net.checked_add(opening)?;
        let moved = movement.get(id).copied().unwrap_or(Paise::ZERO);
        balances.insert(*id, opening.checked_add(moved)?);
    }
    Ok((balances, opening_net))
}

/// Walks the group tree and assembles rows, totals and the difference row.
struct Builder<'a> {
    children: BTreeMap<Option<GroupId>, Vec<&'a Group>>,
    ledgers: BTreeMap<GroupId, Vec<&'a Ledger>>,
    balances: &'a BTreeMap<LedgerId, Paise>,
    detail: Detail,
    placed_ledgers: BTreeSet<LedgerId>,
    /// Build the rows of nil balances too, flagged as not shown (see [`trial_balance_rows`]).
    keep_nil: bool,
}

/// One group's roll-up. Tally does not net a group whose ledgers sit on both sides: its row shows
/// the total of its debit-balance ledgers and the total of its credit-balance ledgers, and the
/// grand total adds those columns. Source: the Trial Balance screenshots in
/// <https://help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Financial_Statements/Display_Trial_Balance.htm>,
/// read 2026-11-21 (see the rp2 test for the arithmetic).
struct GroupOut {
    /// Sum of the debit balances of every ledger in the group and its sub-groups.
    dr: Paise,
    /// Sum of the credit balances (as positive amounts) of every ledger in the group and its
    /// sub-groups.
    cr: Paise,
    /// The rows, each with whether the single report shows it.
    rows: Vec<(ReportRow, bool)>,
    shown: bool,
}

impl<'a> Builder<'a> {
    fn new(
        books: &'a Books,
        balances: &'a BTreeMap<LedgerId, Paise>,
        detail: Detail,
        keep_nil: bool,
    ) -> Self {
        let mut children: BTreeMap<Option<GroupId>, Vec<&Group>> = BTreeMap::new();
        for g in books.masters.groups.values() {
            children.entry(g.parent).or_default().push(g);
        }
        let mut ledgers: BTreeMap<GroupId, Vec<&Ledger>> = BTreeMap::new();
        for l in books.masters.ledgers.values() {
            if let Some(group) = l.group {
                ledgers.entry(group).or_default().push(l);
            }
        }
        Builder {
            children,
            ledgers,
            balances,
            detail,
            placed_ledgers: BTreeSet::new(),
            keep_nil,
        }
    }

    fn group(&mut self, group: &Group, depth: u8) -> Result<GroupOut, ReportError> {
        if depth > MAX_DEPTH {
            return Err(ReportError::Invalid {
                field: "groups".to_string(),
                reason: format!("group {} is nested too deeply", group.id.0),
            });
        }
        let detailed = match self.detail {
            Detail::Detailed => true,
            Detail::Condensed => false,
        };
        let mut dr = Paise::ZERO;
        let mut cr = Paise::ZERO;
        let mut shown = false;
        let mut body = Vec::new();

        let own_ledgers = self.ledgers.get(&group.id).cloned().unwrap_or_default();
        for l in own_ledgers {
            self.placed_ledgers.insert(l.id);
            let balance = self.balances.get(&l.id).copied().unwrap_or(Paise::ZERO);
            let nil = balance.is_zero();
            if nil && !self.keep_nil {
                continue;
            }
            if balance.is_negative() {
                cr = cr.checked_add(balance.checked_neg()?)?;
            } else {
                dr = dr.checked_add(balance)?;
            }
            shown |= !nil;
            if detailed {
                body.push((
                    ReportRow {
                        key: Some(DrillKey::Ledger(l.id)),
                        label: l.name.clone(),
                        depth: depth.saturating_add(1),
                        kind: RowKind::Ledger,
                        cells: balance_cells(balance)?,
                    },
                    !nil,
                ));
            }
        }
        let subgroups = self
            .children
            .get(&Some(group.id))
            .cloned()
            .unwrap_or_default();
        for sub in subgroups {
            let out = self.group(sub, depth.saturating_add(1))?;
            dr = dr.checked_add(out.dr)?;
            cr = cr.checked_add(out.cr)?;
            shown |= out.shown;
            if (out.shown || self.keep_nil) && detailed {
                body.extend(out.rows);
            }
        }
        let mut rows = Vec::with_capacity(body.len().saturating_add(1));
        rows.push((
            ReportRow {
                key: Some(DrillKey::Group(group.id)),
                label: group.name.clone(),
                depth,
                kind: RowKind::Group,
                cells: side_cells(dr, cr),
            },
            shown,
        ));
        rows.extend(body);
        Ok(GroupOut {
            dr,
            cr,
            rows,
            shown,
        })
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

/// `[Debit, Credit]` cells for a group: each side shows its own total, so a group with ledgers on
/// both sides shows both.
fn side_cells(dr: Paise, cr: Paise) -> Vec<Cell> {
    let side = |amount: Paise, cell: fn(Paise) -> SignedAmount| {
        if amount.is_zero() {
            Cell::Empty
        } else {
            Cell::Amount(cell(amount))
        }
    };
    vec![side(dr, SignedAmount::dr), side(cr, SignedAmount::cr)]
}

/// The explicit opening-difference row.
fn difference_row(cells: Vec<Cell>) -> ReportRow {
    ReportRow {
        key: None,
        label: DIFFERENCE_LABEL.to_string(),
        depth: 0,
        kind: RowKind::Difference,
        cells,
    }
}

/// Every ledger must sit under a primary group, or its balance would be missing from the report.
fn check_all_placed(books: &Books, placed: &BTreeSet<LedgerId>) -> Result<(), ReportError> {
    match books
        .masters
        .ledgers
        .values()
        .find(|l| !placed.contains(&l.id))
    {
        Some(orphan) => Err(ReportError::Invalid {
            field: "groups".to_string(),
            reason: match orphan.group {
                Some(_) => format!(
                    "ledger {} is in {}, which is missing or not reachable from a primary group",
                    orphan.name,
                    crate::group_text(orphan.group)
                ),
                None => format!(
                    "ledger {} has no group; only the predefined Profit & Loss A/c sits under Primary",
                    orphan.name
                ),
            },
        }),
        None => Ok(()),
    }
}

/// Adds the items' opening stock and the difference in opening balances to `rows`, and gives the
/// report's totals. `ledgers` is the debit and credit total of the rows so far and `opening_net`
/// the net of the ledgers' opening balances.
fn close_openings(
    rows: &mut Vec<(ReportRow, bool)>,
    (mut dr_total, mut cr_total): (Paise, Paise),
    opening_net: Paise,
    items: Outcome<Paise>,
) -> Result<Vec<Cell>, ReportError> {
    let stock_row = |cell| ReportRow {
        key: None,
        label: OPENING_STOCK_LABEL.to_string(),
        depth: 0,
        kind: RowKind::Item,
        cells: vec![cell, Cell::Empty],
    };
    let items = match items {
        Outcome::Value(items) => items,
        Outcome::Unsupported(u) => {
            let cell = Cell::Unsupported(u);
            rows.push((stock_row(cell.clone()), true));
            rows.push((difference_row(vec![cell.clone(), Cell::Empty]), true));
            return Ok(vec![cell.clone(), cell]);
        }
    };
    if !items.is_zero() {
        dr_total = dr_total.checked_add(items)?;
        rows.push((stock_row(Cell::Amount(SignedAmount::dr(items))), true));
    }
    // Spec invariant 4: an unbalanced opening is shown as an explicit line on the short side.
    let opening_net = opening_net.checked_add(items)?;
    if !opening_net.is_zero() {
        let amount = opening_net.checked_abs()?;
        let cells = if opening_net.is_negative() {
            // Opening credits exceed debits: the difference is a debit.
            dr_total = dr_total.checked_add(amount)?;
            vec![Cell::Amount(SignedAmount::dr(amount)), Cell::Empty]
        } else {
            cr_total = cr_total.checked_add(amount)?;
            vec![Cell::Empty, Cell::Amount(SignedAmount::cr(amount))]
        };
        rows.push((difference_row(cells), true));
    }
    if dr_total != cr_total {
        return Err(ReportError::Invalid {
            field: "totals".to_string(),
            reason: "debit and credit totals differ after the opening difference".to_string(),
        });
    }
    Ok(vec![
        Cell::Amount(SignedAmount::dr(dr_total)),
        Cell::Amount(SignedAmount::cr(cr_total)),
    ])
}

fn build_report(
    books: &Books,
    params: &ReportParams,
    balances: &BTreeMap<LedgerId, Paise>,
    (opening_net, items): (Paise, Outcome<Paise>),
    keep_nil: bool,
) -> Result<(Report, Vec<bool>), ReportError> {
    let mut builder = Builder::new(books, balances, params.detail, keep_nil);
    let primaries = builder.children.get(&None).cloned().unwrap_or_default();

    let mut rows: Vec<(ReportRow, bool)> = Vec::new();
    let mut dr_total = Paise::ZERO;
    let mut cr_total = Paise::ZERO;
    for primary in primaries {
        let out = builder.group(primary, 0)?;
        dr_total = dr_total.checked_add(out.dr)?;
        cr_total = cr_total.checked_add(out.cr)?;
        if out.shown || keep_nil {
            rows.extend(out.rows);
        }
    }
    // The predefined Profit & Loss A/c sits under Primary itself (see the module doc).
    for l in books.masters.ledgers.values() {
        if l.group.is_some() || l.reserved != Some(ReservedLedger::ProfitAndLoss) {
            continue;
        }
        builder.placed_ledgers.insert(l.id);
        let balance = balances.get(&l.id).copied().unwrap_or(Paise::ZERO);
        if balance.is_zero() && !keep_nil {
            continue;
        }
        if balance.is_negative() {
            cr_total = cr_total.checked_add(balance.checked_neg()?)?;
        } else {
            dr_total = dr_total.checked_add(balance)?;
        }
        rows.push((
            ReportRow {
                key: Some(DrillKey::Ledger(l.id)),
                label: l.name.clone(),
                depth: 0,
                kind: RowKind::Ledger,
                cells: balance_cells(balance)?,
            },
            !balance.is_zero(),
        ));
    }
    check_all_placed(books, &builder.placed_ledgers)?;

    let totals = close_openings(&mut rows, (dr_total, cr_total), opening_net, items)?;

    let (rows, shown): (Vec<ReportRow>, Vec<bool>) = rows.into_iter().unzip();
    let report = Report {
        title: "Trial Balance".to_string(),
        params: params.clone(),
        columns: vec![
            ColumnHeader {
                label: "Debit".to_string(),
                period: None,
            },
            ColumnHeader {
                label: "Credit".to_string(),
                period: None,
            },
        ],
        rows,
        totals,
        notes: vec![scenario_note(books, &params.scenario, params.as_of)],
    };
    Ok((report, shown))
}

/// The note under an Auto Column trial balance (round s41): the scenario, and that each column's
/// balances are as of its own last day (each column's own note would name its date).
pub(crate) fn columns_note(books: &Books, scenario: &Scenario) -> String {
    format!(
        "{} Balances as of each column's last day.",
        scenario::words(books, scenario)
    )
}

fn scenario_note(books: &Books, scenario: &Scenario, as_of: Date) -> String {
    format!(
        "{} Balances as of {as_of}.",
        scenario::words(books, scenario)
    )
}
