//! Figures the check works out from the books' own reports and compares with the other
//! program's ledger closings: the net profit, and each bill-wise party's open bills.
//!
//! * **Net profit** (only when neither side holds stock). Ours is the
//!   "Net profit" row of our profit and loss account ([`ledgerly_reports::profit_loss`]). Theirs
//!   is worked out from its own ledger closings: the income ledgers' credit balances less the
//!   expense ledgers' debit balances, Profit & Loss A/c left out (the other program's own profit
//!   and loss account is not fetched: no public source documents its export layout). With stock
//!   the profit also needs the closing stock value, which the other program's stock item
//!   closings do not give (its `ClosingBalance` is a quantity, TDL reference appendix,
//!   <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
//!   read 2026-11-28), so the figure is not compared and says why.
//! * **Bill-wise outstanding against party balances.** For each of our bill-wise ledgers under
//!   Sundry Debtors or Sundry Creditors, ours is the party's net outstanding in our bills
//!   receivable or payable (open bills plus on-account amounts,
//!   [`ledgerly_reports::outstanding`]) and theirs is the party's closing balance in the other
//!   program. In our books a posting on a bill-wise ledger counts in the bills report only
//!   through its bill allocations (a bill or on account), so a difference is a posting on the
//!   party that names no bill, or a bill we hold otherwise. The
//!   other program's own bill-by-bill figures are not fetched: the appendix has no Bill object
//!   with a closing balance, only a ledger's opening bill details.
//!
//! Only what is affected is refused. A bill-wise party whose bills our reports cannot give (an
//! opening balance with no opening bills, a bill in a foreign currency) is listed as
//! [`LineStatus::NotCompared`] with the reason, and the other parties are compared. An opening
//! balance on an income or expense ledger leaves the net profit not compared, naming the ledger;
//! the profit of the other income and expense ledgers is compared in its place, under its own
//! name ([`REST_PROFIT`]), with that ledger left out on both sides.
//!
//! What cannot be worked out for a period is listed in [`super::PeriodCheck::not_compared`] with
//! the reason and does not count as a difference: the lines that feed it are compared, and
//! counted, in their own sections.

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, Outcome, Paise, Period, Unsupported};
use ledgerly_model::{Books, Ledger, Nature, ReservedGroup, ReservedLedger, Scenario};
use ledgerly_reports::outstanding::{outstanding, party_refusal};
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportParams, RowKind,
};

use super::{MAX_GROUP_DEPTH, TheirFigures, compared, net, placement};
use crate::mapping::PROFIT_AND_LOSS_LEDGER;
use crate::reconcile::{
    LineKind, LineStatus, ReconAmount, ReconLine, SectionReport, SectionStatus, compare,
};

/// The section name of the net profit.
pub const NET_PROFIT: &str = "Net profit (the other program's income less expenses)";
/// The section name of the profit compared when some ledgers have to be left out of the net
/// profit.
pub const REST_PROFIT: &str = "Profit of the other income and expense ledgers";
/// Why the bill-wise totals are not compared when there is no party to compare: nothing is
/// missing from the check then.
pub(super) const NO_PARTY: &str =
    "the books have no bill-wise ledger under Sundry Debtors or Sundry Creditors";
/// The section name of the bill-wise party totals.
pub const BILL_WISE: &str = "Bill-wise outstanding against party balances";

/// The check's ledger closing lines, each with the ledger of ours it matched, if any.
pub(super) type MatchedLines = [(Option<LedgerId>, ReconLine)];

/// The figures of one period, and what could not be worked out.
#[derive(Debug, Default)]
pub(super) struct Worked {
    pub(super) net_profit: Option<SectionReport>,
    pub(super) rest_profit: Option<SectionReport>,
    pub(super) bill_wise: Option<SectionReport>,
    pub(super) not_compared: Vec<Unsupported>,
}

fn not_compared(what: &str, reason: impl Into<String>) -> Unsupported {
    Unsupported {
        what: what.to_owned(),
        reason: reason.into(),
    }
}

fn failed(reason: String) -> SectionReport {
    SectionReport {
        status: SectionStatus::Failed { reason },
        lines: Vec::new(),
    }
}

impl Worked {
    /// Nothing worked out, because the ledger closings were not compared.
    pub(super) fn ledgers_not_compared() -> Worked {
        let why = "the ledger closing balances it is worked out from were not compared";
        Worked {
            net_profit: None,
            rest_profit: None,
            bill_wise: None,
            not_compared: vec![not_compared(NET_PROFIT, why), not_compared(BILL_WISE, why)],
        }
    }

    /// Both figures for `period` from the matched ledger `lines`.
    pub(super) fn work_out(
        books: &Books,
        theirs: &TheirFigures,
        period: Period,
        lines: &MatchedLines,
    ) -> Worked {
        let mut out = Worked::default();
        out.work_out_profit(books, theirs, period, lines);
        match bill_wise(books, period, lines) {
            Ok(section) => out.bill_wise = Some(section),
            Err(u) => out.not_compared.push(u),
        }
        out
    }

    /// The net profit; when an income or expense ledger has an opening balance, why not, and the
    /// profit of the others.
    fn work_out_profit(
        &mut self,
        books: &Books,
        theirs: &TheirFigures,
        period: Period,
        lines: &MatchedLines,
    ) {
        if let Err(u) = profit_can_be_compared(books, theirs) {
            self.not_compared.push(u);
            return;
        }
        let opened = opened_ledgers(books);
        if opened.is_empty() {
            match profit_section(books, period, lines, &opened, NET_PROFIT) {
                Ok(section) => self.net_profit = Some(section),
                Err(u) => self.not_compared.push(u),
            }
            return;
        }
        let others = books
            .masters
            .ledgers
            .values()
            .any(|l| is_income_or_expense(books, l) && !opened.contains_key(&l.id));
        self.not_compared.push(not_compared(
            NET_PROFIT,
            format!(
                "these ledgers of ours have an opening balance, and how it splits across periods \
                 is not defined, so our profit and loss gives no profit: {}; {}",
                names(&opened),
                if others {
                    "the profit of the other income and expense ledgers is worked out without them"
                } else {
                    "there is no other income or expense ledger"
                }
            ),
        ));
        if others {
            match profit_section(
                &without(books, &opened),
                period,
                lines,
                &opened,
                REST_PROFIT,
            ) {
                Ok(section) => self.rest_profit = Some(section),
                Err(u) => self.not_compared.push(u),
            }
        }
    }
}

/// `true` for an income or expense ledger, Profit & Loss A/c left out.
fn is_income_or_expense(books: &Books, ledger: &Ledger) -> bool {
    ledger.reserved != Some(ReservedLedger::ProfitAndLoss)
        && matches!(
            placement(books, ledger.group).nature,
            Some(Nature::Income | Nature::Expense)
        )
}

/// `true` for the line of Profit & Loss A/c: our ledger of that kind or, in books without one, the
/// other program's predefined ledger, known by its name. It is under no group, holds the profit
/// brought forward, and is neither income nor expense.
pub(super) fn is_profit_and_loss(
    books: &Books,
    ledger: Option<LedgerId>,
    line: &ReconLine,
) -> bool {
    match ledger.and_then(|id| books.masters.ledgers.get(&id)) {
        Some(ours) => ours.reserved == Some(ReservedLedger::ProfitAndLoss),
        None => line.label == PROFIT_AND_LOSS_LEDGER,
    }
}

/// Our income and expense ledgers with an opening balance, by id, each with its name.
fn opened_ledgers(books: &Books) -> BTreeMap<LedgerId, String> {
    books
        .masters
        .ledgers
        .values()
        .filter(|l| !l.opening.amount.is_zero() && is_income_or_expense(books, l))
        .map(|l| (l.id, l.name.clone()))
        .collect()
}

fn names(ledgers: &BTreeMap<LedgerId, String>) -> String {
    ledgers
        .values()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `books` with `left_out` neither opened nor posted to, for the profit and loss account of the
/// other ledgers. Used for that one figure only: these books do not balance.
fn without(books: &Books, left_out: &BTreeMap<LedgerId, String>) -> Books {
    let mut rest = books.clone();
    for ledger in rest.masters.ledgers.values_mut() {
        if left_out.contains_key(&ledger.id) {
            ledger.opening.amount = Paise::ZERO;
        }
    }
    rest.postings.retain(|p| !left_out.contains_key(&p.ledger));
    rest
}

/// A net figure, credit minus debit in paise, as debit and credit columns.
fn columns(net_credit: i64) -> Option<ReconAmount> {
    let magnitude = Paise::new(net_credit.checked_abs()?);
    Some(if net_credit < 0 {
        ReconAmount {
            debit: magnitude,
            credit: Paise::ZERO,
        }
    } else {
        ReconAmount {
            debit: Paise::ZERO,
            credit: magnitude,
        }
    })
}

fn params(kind: ReportKind, period: Period) -> ReportParams {
    ReportParams {
        kind,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// `true` when a ledger sits under Stock-in-Hand.
pub(super) fn under_stock_in_hand(books: &Books, ledger: &Ledger) -> bool {
    let mut current = ledger.group;
    for _ in 0..MAX_GROUP_DEPTH {
        let Some(g) = current.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if g.reserved == Some(ReservedGroup::StockInHand) {
            return true;
        }
        current = g.parent;
    }
    false
}

/// The other program's income less expenses, from its ledger closings, `left_out` (ledgers of
/// ours) not counted; why not, when a ledger that may be income or expense cannot be read or
/// placed. `what` is the figure's name.
fn their_profit(
    books: &Books,
    lines: &MatchedLines,
    left_out: &BTreeMap<LedgerId, String>,
    what: &str,
) -> Result<i64, Unsupported> {
    let mut sum: i64 = 0;
    for (ledger, line) in lines {
        if ledger.is_some_and(|id| left_out.contains_key(&id)) {
            continue;
        }
        if is_profit_and_loss(books, *ledger, line) {
            continue;
        }
        let Some(master) = ledger.and_then(|id| books.masters.ledgers.get(&id)) else {
            return Err(not_compared(
                what,
                format!(
                    "the other program's ledger {} is not matched to one of ours, so whether it \
                     is income or expense is not known",
                    line.label
                ),
            ));
        };
        let nature = placement(books, master.group).nature;
        match nature {
            Some(Nature::Asset | Nature::Liability) => continue,
            Some(Nature::Income | Nature::Expense) => {}
            None => {
                return Err(not_compared(
                    what,
                    format!("our ledger {} is under a group with no nature", master.name),
                ));
            }
        }
        let Some(amount) = line.theirs else {
            return Err(not_compared(
                what,
                format!(
                    "the other program gives no readable closing balance for {}",
                    line.label
                ),
            ));
        };
        sum = net(amount)
            .and_then(|n| sum.checked_add(n))
            .ok_or_else(|| not_compared(what, "the sum overflows"))?;
    }
    Ok(sum)
}

/// Our net profit, positive for a profit, from the "Net profit" row; the section to show
/// instead when it cannot be read; why not, when our profit and loss account does not compute
/// it. `what` is the figure's name.
fn our_profit(
    books: &Books,
    period: Period,
    what: &str,
) -> Result<Result<i64, SectionReport>, Unsupported> {
    let none = Outcome::Value(Vec::new());
    let report = match profit_loss(
        books,
        &params(ReportKind::ProfitAndLoss, period),
        &none,
        &none,
    ) {
        Ok(Outcome::Value(report)) => report,
        Ok(Outcome::Unsupported(u)) => {
            return Err(not_compared(
                what,
                format!("our profit and loss does not compute it: {}", u.reason),
            ));
        }
        Err(e) => {
            return Ok(Err(failed(format!(
                "our profit and loss could not be produced: {e}"
            ))));
        }
    };
    let mut rows = report
        .rows
        .iter()
        .filter(|r| r.label == "Net profit" && r.kind == RowKind::Subtotal);
    match (rows.next().and_then(|r| r.cells.first()), rows.next()) {
        (Some(Cell::Signed(p)), None) => Ok(Ok(p.get())),
        _ => Ok(Err(failed(
            "our profit and loss has no single plain Net profit figure".to_owned(),
        ))),
    }
}

/// Whether `books` have stock items or a ledger under Stock-in-Hand.
pub(super) fn holds_stock(books: &Books) -> bool {
    !books.masters.stock_items.is_empty()
        || books
            .masters
            .ledgers
            .values()
            .any(|l| under_stock_in_hand(books, l))
}

/// Why the profit of `books` cannot be compared at all, if it cannot: stock on either side.
fn profit_can_be_compared(books: &Books, theirs: &TheirFigures) -> Result<(), Unsupported> {
    if holds_stock(books) || !theirs.items.is_empty() {
        return Err(not_compared(
            NET_PROFIT,
            "the books hold stock, and the profit needs the closing stock value, which the \
             other program's stock item closings do not give (they are quantities)",
        ));
    }
    Ok(())
}

/// The section `what`: the profit of `books` against the other program's, `left_out` not counted
/// on either side (`books` already leaves them out).
fn profit_section(
    books: &Books,
    period: Period,
    lines: &MatchedLines,
    left_out: &BTreeMap<LedgerId, String>,
    what: &str,
) -> Result<SectionReport, Unsupported> {
    let their_sum = their_profit(books, lines, left_out, what)?;
    let ours = match our_profit(books, period, what)? {
        Ok(p) => p,
        Err(section) => return Ok(section),
    };
    let (Some(o), Some(t)) = (columns(ours), columns(their_sum)) else {
        return Ok(failed("the net profit overflows".to_owned()));
    };
    let label = if left_out.is_empty() {
        "Net profit".to_owned()
    } else {
        format!("Income less expenses, without {}", names(left_out))
    };
    Ok(compared(vec![ReconLine {
        label,
        kind: LineKind::Figure,
        ours: Some(o),
        theirs: Some(t),
        status: compare(o, t),
    }]))
}

/// Net outstanding per ledger, debit positive, from one bills report.
fn net_outstanding(report: &Report, out: &mut BTreeMap<LedgerId, i64>) -> Result<(), String> {
    for row in report.rows.iter().filter(|r| r.kind == RowKind::Ledger) {
        let Some(DrillKey::Ledger(id)) = row.key else {
            return Err(format!(
                "the bills report row {} names no ledger",
                row.label
            ));
        };
        let amount = match row.cells.get(10) {
            Some(Cell::Amount(a)) => a
                .to_signed()
                .map_err(|e| format!("{}: {e}", row.label))?
                .get(),
            Some(Cell::Empty) => 0,
            _ => {
                return Err(format!(
                    "the bills report row {} has no net figure",
                    row.label
                ));
            }
        };
        if out.insert(id, amount).is_some() {
            return Err(format!(
                "{} is listed twice in the bills reports",
                row.label
            ));
        }
    }
    Ok(())
}

/// Our net outstanding of `parties`, debit positive, or why not. The reports are narrowed to
/// `parties` only when some party is left out (`narrowed`); `parties` is never empty then.
fn ours_outstanding(
    books: &Books,
    period: Period,
    parties: &[&Ledger],
    narrowed: bool,
) -> Result<Result<BTreeMap<LedgerId, i64>, SectionReport>, Unsupported> {
    let mut by_ledger = BTreeMap::new();
    for receivable in [true, false] {
        let mut p = params(ReportKind::Outstanding { receivable }, period);
        if narrowed {
            p.filter.ledgers = parties.iter().map(|l| l.id).collect();
        }
        let report = match outstanding(books, &p, receivable) {
            Ok(Outcome::Value(report)) => report,
            Ok(Outcome::Unsupported(u)) => return Err(not_compared(BILL_WISE, u.reason)),
            Err(e) => {
                return Ok(Err(failed(format!(
                    "our bills outstanding could not be produced: {e}"
                ))));
            }
        };
        if let Err(reason) = net_outstanding(&report, &mut by_ledger) {
            return Ok(Err(failed(reason)));
        }
    }
    Ok(Ok(by_ledger))
}

fn bill_wise(
    books: &Books,
    period: Period,
    lines: &MatchedLines,
) -> Result<SectionReport, Unsupported> {
    let parties: Vec<&Ledger> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bill_wise.is_some() && placement(books, l.group).party)
        .collect();
    if parties.is_empty() {
        return Err(not_compared(BILL_WISE, NO_PARTY));
    }
    // Only a party whose own bills cannot be given is refused; the others are compared.
    let refused: BTreeMap<LedgerId, String> = parties
        .iter()
        .filter_map(|l| party_refusal(books, l).map(|u| (l.id, u.reason)))
        .collect();
    let given: Vec<&Ledger> = parties
        .iter()
        .copied()
        .filter(|l| !refused.contains_key(&l.id))
        .collect();
    if given.is_empty() {
        let reasons: Vec<&str> = refused.values().map(String::as_str).collect();
        return Err(not_compared(BILL_WISE, reasons.join("; ")));
    }
    let ours = match ours_outstanding(books, period, &given, !refused.is_empty())? {
        Ok(ours) => ours,
        Err(section) => return Ok(section),
    };
    let mut out = Vec::new();
    for party in parties {
        let theirs = lines.iter().find(|(id, _)| *id == Some(party.id));
        if let Some(reason) = refused.get(&party.id) {
            out.push(ReconLine {
                label: theirs.map_or_else(|| party.name.clone(), |(_, l)| l.label.clone()),
                kind: LineKind::Ledger,
                ours: None,
                theirs: theirs.and_then(|(_, l)| l.theirs),
                status: LineStatus::NotCompared {
                    reason: reason.clone(),
                },
            });
            continue;
        }
        // A party our bills reports leave out has nothing open and nothing on account.
        let open = ours.get(&party.id).copied().unwrap_or(0);
        let Some(o) = open.checked_neg().and_then(columns) else {
            return Ok(failed(format!("{}: the amount overflows", party.name)));
        };
        let line = match theirs.map(|(_, l)| l) {
            Some(their) => ReconLine {
                label: their.label.clone(),
                kind: LineKind::Ledger,
                ours: Some(o),
                theirs: their.theirs,
                status: their
                    .theirs
                    .map_or_else(|| their.status.clone(), |t| compare(o, t)),
            },
            None if open == 0 => continue,
            None => ReconLine {
                label: party.name.clone(),
                kind: LineKind::Ledger,
                ours: Some(o),
                theirs: None,
                status: LineStatus::OnlyInOurs,
            },
        };
        out.push(line);
    }
    Ok(compared(out))
}
