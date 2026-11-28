//! Figures the check works out from the books' own reports and compares with the other
//! program's ledger closings: the net profit, and each bill-wise party's open bills.
//!
//! * **Net profit** (first year only, and only when neither side holds stock). Ours is the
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
//! What cannot be worked out for a period is listed in [`super::PeriodCheck::not_compared`] with
//! the reason and does not count as a difference: the lines that feed it are compared, and
//! counted, in their own sections.

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, Outcome, Paise, Period, Unsupported};
use ledgerly_model::{Books, Nature, ReservedGroup, ReservedLedger, Scenario};
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::profit_loss::profit_loss;
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportParams, RowKind,
};

use super::{LATER_YEAR, MAX_GROUP_DEPTH, TheirFigures, compared, net, placement};
use crate::reconcile::{
    LineKind, LineStatus, ReconAmount, ReconLine, SectionReport, SectionStatus, compare,
};

/// The section name of the net profit.
pub const NET_PROFIT: &str = "Net profit (the other program's income less expenses)";
/// The section name of the bill-wise party totals.
pub const BILL_WISE: &str = "Bill-wise outstanding against party balances";

/// The check's ledger closing lines, each with the ledger of ours it matched, if any.
pub(super) type MatchedLines = [(Option<LedgerId>, ReconLine)];

/// The figures of one period, and what could not be worked out.
#[derive(Debug, Default)]
pub(super) struct Worked {
    pub(super) net_profit: Option<SectionReport>,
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
            bill_wise: None,
            not_compared: vec![not_compared(NET_PROFIT, why), not_compared(BILL_WISE, why)],
        }
    }

    /// Both figures for `period` from the matched ledger `lines`.
    pub(super) fn work_out(
        books: &Books,
        theirs: &TheirFigures,
        period: Period,
        first_year: bool,
        lines: &MatchedLines,
    ) -> Worked {
        let mut out = Worked::default();
        match net_profit(books, theirs, period, first_year, lines) {
            Ok(section) => out.net_profit = Some(section),
            Err(u) => out.not_compared.push(u),
        }
        match bill_wise(books, period, lines) {
            Ok(section) => out.bill_wise = Some(section),
            Err(u) => out.not_compared.push(u),
        }
        out
    }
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
fn under_stock_in_hand(books: &Books, ledger: &ledgerly_model::Ledger) -> bool {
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

/// The other program's income less expenses, from its ledger closings; why not, when a ledger
/// that may be income or expense cannot be read or placed.
fn their_profit(books: &Books, lines: &MatchedLines) -> Result<i64, Unsupported> {
    let mut sum: i64 = 0;
    for (ledger, line) in lines {
        let Some(master) = ledger.and_then(|id| books.masters.ledgers.get(&id)) else {
            return Err(not_compared(
                NET_PROFIT,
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
                    NET_PROFIT,
                    format!("our ledger {} is under a group with no nature", master.name),
                ));
            }
        }
        if master.reserved == Some(ReservedLedger::ProfitAndLoss) {
            continue;
        }
        let Some(amount) = line.theirs else {
            return Err(not_compared(
                NET_PROFIT,
                format!(
                    "the other program gives no readable closing balance for {}",
                    line.label
                ),
            ));
        };
        sum = net(amount)
            .and_then(|n| sum.checked_add(n))
            .ok_or_else(|| not_compared(NET_PROFIT, "the sum overflows"))?;
    }
    Ok(sum)
}

/// Our net profit, positive for a profit, from the "Net profit" row; the section to show
/// instead when it cannot be read; why not, when our profit and loss account does not compute
/// it (for example an opening balance on an income or expense ledger).
fn our_profit(books: &Books, period: Period) -> Result<Result<i64, SectionReport>, Unsupported> {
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
                NET_PROFIT,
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

fn net_profit(
    books: &Books,
    theirs: &TheirFigures,
    period: Period,
    first_year: bool,
    lines: &MatchedLines,
) -> Result<SectionReport, Unsupported> {
    if !first_year {
        return Err(not_compared(NET_PROFIT, LATER_YEAR));
    }
    let holds_stock = !books.masters.stock_items.is_empty()
        || !theirs.items.is_empty()
        || books
            .masters
            .ledgers
            .values()
            .any(|l| under_stock_in_hand(books, l));
    if holds_stock {
        return Err(not_compared(
            NET_PROFIT,
            "the books hold stock, and the profit needs the closing stock value, which the \
             other program's stock item closings do not give (they are quantities)",
        ));
    }
    let their_sum = their_profit(books, lines)?;
    let ours = match our_profit(books, period)? {
        Ok(p) => p,
        Err(section) => return Ok(section),
    };
    let (Some(o), Some(t)) = (columns(ours), columns(their_sum)) else {
        return Ok(failed("the net profit overflows".to_owned()));
    };
    Ok(compared(vec![ReconLine {
        label: "Net profit".to_owned(),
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

/// Our net outstanding of every bill-wise party, debit positive, or why not.
fn ours_outstanding(
    books: &Books,
    period: Period,
) -> Result<Result<BTreeMap<LedgerId, i64>, SectionReport>, Unsupported> {
    let mut by_ledger = BTreeMap::new();
    for receivable in [true, false] {
        let p = params(ReportKind::Outstanding { receivable }, period);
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
    let parties: Vec<&ledgerly_model::Ledger> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bill_wise.is_some() && placement(books, l.group).party)
        .collect();
    if parties.is_empty() {
        return Err(not_compared(
            BILL_WISE,
            "the books have no bill-wise ledger under Sundry Debtors or Sundry Creditors",
        ));
    }
    let ours = match ours_outstanding(books, period)? {
        Ok(ours) => ours,
        Err(section) => return Ok(section),
    };
    let mut out = Vec::new();
    for party in parties {
        // A party our bills reports leave out has nothing open and nothing on account.
        let open = ours.get(&party.id).copied().unwrap_or(0);
        let Some(o) = open.checked_neg().and_then(columns) else {
            return Ok(failed(format!("{}: the amount overflows", party.name)));
        };
        let theirs = lines.iter().find(|(id, _)| *id == Some(party.id));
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
