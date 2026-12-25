//! Trial balance. **Card RP2** implements this module.
//!
//! Frozen interface (plan card RP2):
//!
//! ```text
//! pub fn trial_balance(books: &Books, params: &ReportParams) -> Result<Outcome<Report>, ReportError>;
//! ```
//!
//! The report shows the closing balance of every ledger as of `params.as_of`, rolled up through the
//! group tree, in a Debit and a Credit column. A ledger's closing balance is the balance it starts
//! the year with plus the included postings dated on or before `as_of`. In a year after the first
//! ([`crate::year_start`], the year `params.period` starts in) an income or expense ledger starts
//! at nil and the Profit & Loss A/c starts with the earlier years' profit or loss, so the stock
//! that year opened with is a debit on a line of its own, `Opening stock`. In the first year that
//! line is the opening stock of the stock items (`crate::opening_stock`), an opening balance on
//! no ledger: it is the figure the Profit & Loss A/c opens with and the Balance Sheet deducts, so
//! the difference in opening balances is the one the Balance Sheet shows. Opening balances may be
//! unbalanced (spec invariant 4); the difference is an explicit [`RowKind::Difference`] row on the
//! short side so both columns total the same. Postings that do not balance among themselves are corrupt input
//! and are a [`ReportError::Invalid`], never absorbed into that row.
//!
//! TallyPrime keeps the predefined Profit & Loss A/c under Primary, not under a group, and carries
//! the previous year's profit or loss as its opening balance
//! (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>, read
//! 2026-11-27). Its balance is a depth-0 ledger row after the primary groups, shown when it is not
//! zero, and it counts in both totals. Books without that ledger show a profit brought forward on a
//! line of the same name. When the stock at the start of a later year has no value, the profit
//! brought forward, the opening stock and the totals are `Unsupported` cells and every other line
//! keeps its figure. Any other ledger without a group is corrupt input.
//!
//! A filter by ledger or group lists the ledgers it selects, one row each, with their own total;
//! the report's totals stay those of the whole trial balance ([`crate::row_filter`]).
//!
//! Unsupported (never guessed): comparative and monthly columns, filters by voucher type or item,
//! `exceptions_only`, and a scenario naming statuses over memorandum or reversing-journal postings
//! (one naming voucher types takes them, see [`crate::scenario`]). Comparative and monthly columns
//! are `crate::columns::trial_balance_columns`, which runs this report once per column (round s41).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, GroupId, LedgerId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_model::{Books, Group, Ledger, ReservedLedger, Scenario};

use crate::figures::{Fig, Got, Sides, balance_cells, is_nil};
use crate::row_filter;
use crate::scenario::{self, Inclusion};
use crate::year_start::{StockOn, YearStart, has_item_opening, no_values};
use crate::{
    ColumnHeader, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// Label of the explicit opening-difference row.
const DIFFERENCE_LABEL: &str = "Difference in opening balances";

/// Label of the stock items' value at the start of the year.
const STOCK_LABEL: &str = "Opening stock";

/// Label of the profit brought forward in books without the Profit & Loss A/c ledger.
const PROFIT_LABEL: &str = "Profit & Loss A/c";

/// Deepest group nesting the report follows. `ReportRow::depth` is a `u8`.
const MAX_DEPTH: u8 = 200;

/// The trial balance and the closing balance (debit positive) of every ledger it was built from.
type Run = (Report, BTreeMap<LedgerId, Got>);

/// The checks and the computation behind [`trial_balance`] and [`ledger_closing`].
fn run(
    books: &Books,
    params: &ReportParams,
    stock: StockOn<'_>,
) -> Result<Outcome<Run>, ReportError> {
    Ok(match run_rows(books, params, false, (stock, true))? {
        Outcome::Value((report, _, balances)) => Outcome::Value((report, balances)),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// The trial balance with every row the books could show and, beside each row, whether the
/// single report shows it (round s41, Auto Column): a row is left out only when its balance is
/// nil, so a kept row that is not shown carries the cells of a nil balance (both blank). With
/// `keep_nil` false only shown rows are built. `with_items` false leaves the first year's opening
/// stock out ([`ledger_trial_balance`]).
type RunRows = (Report, Vec<bool>, BTreeMap<LedgerId, Got>);

fn run_rows(
    books: &Books,
    params: &ReportParams,
    keep_nil: bool,
    (stock, with_items): (StockOn<'_>, bool),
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
    let year = YearStart::of(books, params)?;
    let movement = match movement_by_ledger(books, params, &year)? {
        Movement::Totals(m) => m,
        Movement::Unsupported(what, reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    let items = if with_items && !year.is_later() {
        crate::opening_stock::items(books)?
    } else {
        Outcome::Value(Paise::ZERO)
    };
    let start = closing_balances(books, params, &year, &movement, (stock, items))?;
    let (report, shown) = build_report(books, params, &start, keep_nil)?;
    Ok(Outcome::Value((report, shown, start.balances)))
}

/// Builds the trial balance as of `params.as_of` (spec 6.2), as [`trial_balance_with_stock`] does
/// for a caller with no stock values to give: in a year after the first, books with stock items
/// then have no figure for the profit brought forward, and the cell says why.
///
/// # Errors
/// As [`trial_balance_with_stock`].
pub fn trial_balance(books: &Books, params: &ReportParams) -> Result<Outcome<Report>, ReportError> {
    trial_balance_with_stock(books, params, &mut no_values)
}

/// Builds the trial balance as of `params.as_of` (spec 6.2). `stock` values the stock items at the
/// end of a day; it is asked only in a year after the first of books with stock items.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not a trial balance, `as_of` precedes the
/// company's `books_begin`, a stored amount is negative, a posting precedes `books_begin`, the
/// included postings do not balance, or a ledger cannot be reached from a primary group;
/// [`ReportError::NotFound`] when a posting names a ledger or voucher type that does not exist;
/// [`ReportError::Money`] on overflow.
pub fn trial_balance_with_stock(
    books: &Books,
    params: &ReportParams,
    stock: StockOn<'_>,
) -> Result<Outcome<Report>, ReportError> {
    if row_filter::ledgers_only(&params.filter) {
        // The whole report is run first, so every check it makes is made and its totals are kept.
        let whole = ReportParams {
            detail: Detail::Detailed,
            filter: ReportFilter::default(),
            ..params.clone()
        };
        return Ok(match run(books, &whole, stock)? {
            Outcome::Value((report, _)) => {
                Outcome::Value(row_filter::selected_ledgers(books, report, params)?)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        });
    }
    Ok(match run(books, params, stock)? {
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
    stock: StockOn<'_>,
) -> Result<Outcome<(Report, Vec<bool>)>, ReportError> {
    Ok(match run_rows(books, params, true, (stock, true))? {
        Outcome::Value((report, shown, _)) => Outcome::Value((report, shown)),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    })
}

/// [`trial_balance`] without the opening stock that the stock items have in the first year: every
/// row has a group or a ledger behind it, or is the ledgers' own difference in opening balances.
/// For setting the ledgers against another program's.
///
/// # Errors
/// As [`trial_balance`].
pub fn ledger_trial_balance(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    Ok(run_rows(books, params, false, (&mut no_values, false))?.map(|(report, _, _)| report))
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
    ledger_closing_with_stock(books, params, ledger, &mut no_values)
}

/// [`ledger_closing`] with the stock values of [`trial_balance_with_stock`], which only the Profit
/// & Loss A/c needs: they are asked for that ledger alone.
///
/// # Errors
/// As [`trial_balance_with_stock`].
pub fn ledger_closing_with_stock(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
    stock: StockOn<'_>,
) -> Result<Outcome<LedgerClosing>, ReportError> {
    let takes_profit = profit_ledger(books).is_some_and(|l| l.id == ledger);
    let ran = if takes_profit {
        run(books, params, stock)?
    } else {
        run(books, params, &mut no_values)?
    };
    let balances = match ran {
        Outcome::Value((_, balances)) => balances,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let balance = match balances.get(&ledger) {
        None => {
            return Ok(Outcome::unsupported(
                "ledger balance",
                "the ledger is not in the books",
            ));
        }
        Some(Err(why)) => return Ok(Outcome::Unsupported(why.clone())),
        Some(Ok(Fig {
            provisional: Some(reason),
            ..
        })) => {
            return Ok(Outcome::unsupported(
                "ledger balance",
                format!("the balance is provisional: {reason}"),
            ));
        }
        Some(Ok(fig)) => fig.value,
    };
    Ok(Outcome::Value(if balance.is_zero() {
        LedgerClosing::Nil
    } else {
        LedgerClosing::Balance(SignedAmount::from_signed(balance)?)
    }))
}

/// The ledger the earlier years' profit or loss is brought forward to: the predefined Profit &
/// Loss A/c, wherever the chart has it.
fn profit_ledger(books: &Books) -> Option<&Ledger> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ReservedLedger::ProfitAndLoss))
}

/// Parameters this card does not compute.
fn unsupported_params<T>(params: &ReportParams) -> Option<Outcome<T>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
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

/// Net movement, debit positive.
struct Moved {
    /// Of every ledger since its balance starts.
    by_ledger: BTreeMap<LedgerId, Paise>,
    /// Of the income and expense ledgers in the years before the report's.
    closed: Paise,
}

/// Net movement per ledger, or the reason it cannot be computed.
enum Movement {
    Totals(Moved),
    Unsupported(&'static str, &'static str),
}

fn movement_by_ledger(
    books: &Books,
    params: &ReportParams,
    year: &YearStart<'_>,
) -> Result<Movement, ReportError> {
    scenario::check(books, &params.scenario)?;
    let mut by_ledger: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    let mut net = Paise::ZERO;
    let mut closed = Paise::ZERO;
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
        let entry = if year.closed(posting.ledger, posting.date) {
            &mut closed
        } else {
            by_ledger.entry(posting.ledger).or_insert(Paise::ZERO)
        };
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
    Ok(Movement::Totals(Moved { by_ledger, closed }))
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

/// The figures the report is built from, debit positive.
struct Closing {
    /// Every ledger's closing balance.
    balances: BTreeMap<LedgerId, Got>,
    /// The profit brought forward when the books have no Profit & Loss A/c ledger to hold it.
    loose_profit: Got,
    /// The stock items' value at the start of the year.
    stock: Got,
    /// The opening difference (spec invariant 4): the net of all opening balances on the short
    /// side, a debit when the opening credits exceed the debits.
    difference: Got,
}

/// Closing balance of every ledger, and the figures no ledger holds. `items` is the opening stock
/// of the stock items in the first year.
fn closing_balances(
    books: &Books,
    params: &ReportParams,
    year: &YearStart<'_>,
    moved: &Moved,
    (stock, items): (StockOn<'_>, Outcome<Paise>),
) -> Result<Closing, ReportError> {
    let mut balances: BTreeMap<LedgerId, Got> = BTreeMap::new();
    let mut opening_net = Paise::ZERO;
    for (id, ledger) in &books.masters.ledgers {
        opening_net = opening_net.checked_add(signed_amount(ledger.opening, "opening")?)?;
        let since = moved.by_ledger.get(id).copied().unwrap_or(Paise::ZERO);
        let balance = match year.opening(ledger)? {
            Outcome::Value(start) => Ok(Fig::of(start.checked_add(since)?)),
            Outcome::Unsupported(u) => Err(u),
        };
        balances.insert(*id, balance);
    }
    let nil = || Ok(Fig::of(Paise::ZERO));
    let (profit, stock, opening_net): (Got, Got, Got) =
        match year.carried(moved.closed, &params.scenario, stock)? {
            None => match items {
                Outcome::Value(first) => (
                    nil(),
                    Ok(Fig::of(first)),
                    Ok(Fig::of(opening_net.checked_add(first)?)),
                ),
                Outcome::Unsupported(u) => (nil(), Err(u.clone()), Err(u)),
            },
            Some(Outcome::Value(c)) => (
                Ok(c.profit),
                Ok(c.stock),
                Ok(Fig::of(opening_net.checked_add(c.first_stock)?)),
            ),
            Some(Outcome::Unsupported(u)) => {
                let stock = if books.masters.stock_items.is_empty() {
                    nil()
                } else {
                    Err(u.clone())
                };
                let opening_net = if has_item_opening(books) {
                    Err(u.clone())
                } else {
                    Ok(Fig::of(opening_net))
                };
                (Err(u), stock, opening_net)
            }
        };
    let mut loose_profit = nil();
    match profit_ledger(books).and_then(|l| balances.get_mut(&l.id)) {
        Some(own) => {
            let with: Result<Got, ReportError> = match (&*own, &profit) {
                (Ok(a), Ok(b)) => a.plus(b).map(Ok),
                (Err(u), _) | (_, Err(u)) => Ok(Err(Unsupported::clone(u))),
            };
            *own = with?;
        }
        None => loose_profit = profit,
    }
    Ok(Closing {
        balances,
        loose_profit,
        stock,
        difference: match opening_net {
            Ok(net) => Ok(net.negated()?),
            Err(u) => Err(u),
        },
    })
}

/// Walks the group tree and assembles rows, totals and the difference row.
struct Builder<'a> {
    children: BTreeMap<Option<GroupId>, Vec<&'a Group>>,
    ledgers: BTreeMap<GroupId, Vec<&'a Ledger>>,
    balances: &'a BTreeMap<LedgerId, Got>,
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
    /// The sum of the debit balances, and of the credit balances, of every ledger in the group and
    /// its sub-groups.
    sides: Sides,
    /// The rows, each with whether the single report shows it.
    rows: Vec<(ReportRow, bool)>,
    shown: bool,
}

impl<'a> Builder<'a> {
    fn new(
        books: &'a Books,
        balances: &'a BTreeMap<LedgerId, Got>,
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
        let mut sides = Sides::nil();
        let mut shown = false;
        let mut body = Vec::new();

        let own_ledgers = self.ledgers.get(&group.id).cloned().unwrap_or_default();
        for l in own_ledgers {
            self.placed_ledgers.insert(l.id);
            let balance = balance_of(self.balances, l.id);
            let nil = is_nil(&balance);
            if nil && !self.keep_nil {
                continue;
            }
            sides.add(&balance)?;
            shown |= !nil;
            if detailed {
                body.push((
                    ReportRow {
                        key: Some(DrillKey::Ledger(l.id)),
                        label: l.name.clone(),
                        depth: depth.saturating_add(1),
                        kind: RowKind::Ledger,
                        cells: balance_cells(&balance)?,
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
            sides.merge(&out.sides)?;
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
                cells: sides.cells(),
            },
            shown,
        ));
        rows.extend(body);
        Ok(GroupOut { sides, rows, shown })
    }
}

/// The balance of `ledger`, nil when it has none.
fn balance_of(balances: &BTreeMap<LedgerId, Got>, ledger: LedgerId) -> Got {
    balances
        .get(&ledger)
        .cloned()
        .unwrap_or_else(|| Ok(Fig::of(Paise::ZERO)))
}

/// A top-level line that no ledger or group stands behind, with whether the report shows it.
fn own_line(label: &str, kind: RowKind, balance: &Got) -> Result<(ReportRow, bool), ReportError> {
    Ok((
        ReportRow {
            key: None,
            label: label.to_string(),
            depth: 0,
            kind,
            cells: balance_cells(balance)?,
        },
        !is_nil(balance),
    ))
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

fn build_report(
    books: &Books,
    params: &ReportParams,
    closing: &Closing,
    keep_nil: bool,
) -> Result<(Report, Vec<bool>), ReportError> {
    let mut builder = Builder::new(books, &closing.balances, params.detail, keep_nil);
    let primaries = builder.children.get(&None).cloned().unwrap_or_default();

    let mut rows: Vec<(ReportRow, bool)> = Vec::new();
    let mut total = Sides::nil();
    for primary in primaries {
        let out = builder.group(primary, 0)?;
        total.merge(&out.sides)?;
        if out.shown || keep_nil {
            rows.extend(out.rows);
        }
    }
    if keep_nil || !is_nil(&closing.stock) {
        rows.push(own_line(STOCK_LABEL, RowKind::Item, &closing.stock)?);
        total.add(&closing.stock)?;
    }
    // The predefined Profit & Loss A/c sits under Primary itself (see the module doc).
    for l in books.masters.ledgers.values() {
        if l.group.is_some() || l.reserved != Some(ReservedLedger::ProfitAndLoss) {
            continue;
        }
        builder.placed_ledgers.insert(l.id);
        let balance = balance_of(&closing.balances, l.id);
        if is_nil(&balance) && !keep_nil {
            continue;
        }
        total.add(&balance)?;
        rows.push((
            ReportRow {
                key: Some(DrillKey::Ledger(l.id)),
                label: l.name.clone(),
                depth: 0,
                kind: RowKind::Ledger,
                cells: balance_cells(&balance)?,
            },
            !is_nil(&balance),
        ));
    }
    if keep_nil || !is_nil(&closing.loose_profit) {
        rows.push(own_line(
            PROFIT_LABEL,
            RowKind::Ledger,
            &closing.loose_profit,
        )?);
        total.add(&closing.loose_profit)?;
    }
    check_all_placed(books, &builder.placed_ledgers)?;

    if keep_nil || !is_nil(&closing.difference) {
        rows.push(own_line(
            DIFFERENCE_LABEL,
            RowKind::Difference,
            &closing.difference,
        )?);
        total.add(&closing.difference)?;
    }
    if total.differ() {
        return Err(ReportError::Invalid {
            field: "totals".to_string(),
            reason: "debit and credit totals differ after the opening difference".to_string(),
        });
    }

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
        totals: total.totals(),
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
