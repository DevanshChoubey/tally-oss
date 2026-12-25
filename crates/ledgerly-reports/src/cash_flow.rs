//! Cash Flow (round s26): the inflow and outflow of cash for each month, and the Cash Flow
//! Summary of one month by the groups the cash came from and went to.
//!
//! Sources, read 2026-11-30:
//! - `help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/`
//!   and `help.tallysolutions.com/?p=101489`: "the term 'cash' stands for cash and bank balances";
//!   the report shows the inflow and outflow of each month and a Nett Flow, which is negative
//!   "if you have more cash outflow and less cash inflow for a particular month"; selecting a
//!   month drills down to the Cash Flow Summary, which shows the current assets, current
//!   liabilities and the like behind the month's cash.
//! - `help.tallysolutions.com/article/Tally.ERP9/Reports/MIS_Reports/Cash_Flow_in_Tally.ERP.htm`:
//!   "Cash Flow is the inflow and outflow of cash during an accounting period".
//!
//! Cash is every ledger under Cash-in-Hand, Bank Accounts or Bank OD A/c. The pages do not say how
//! a voucher is split into inflow and outflow, so this is our rule, derived from the definition:
//! a voucher that touches cash moves cash against its other lines, and each other line is one
//! flow. A credit on another line is cash coming in from that line's group (a debtor paying, a
//! sale for cash); a debit is cash going out to it. A transfer between cash accounts has no other
//! line, so it is neither inflow nor outflow of the cash and bank balances taken together. The
//! lines of a balanced voucher sum to zero, so each voucher's inflow less its outflow is exactly
//! its net movement of cash, and the Nett Flow is the change in the cash and bank balances.
//!
//! A line belongs to the primary group of its ledger (the group directly under Primary); the
//! predefined Profit & Loss A/c, which sits under Primary itself, is its own line.
//!
//! Vouchers count as in the trial balance: regular, and post-dated on or before the report date;
//! optional and cancelled vouchers do not, and memorandum and reversing journals never do. A named
//! scenario, a filter, exceptions only and comparative or monthly columns are `Unsupported`.

use std::collections::BTreeMap;

use ledgerly_core::{GroupId, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Posting, ReservedGroup, VoucherStatus};

use crate::analysis::{AnalysisDrill, AnalysisKind};
use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportFilter, ReportKind,
    ReportParams, ReportRow, RowKind,
};

/// The monthly report's title.
pub const TITLE: &str = "Cash Flow";
/// The summary's title.
pub const SUMMARY_TITLE: &str = "Cash Flow Summary";

/// Where a flow came from or went to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    /// A primary group.
    Group(GroupId),
    /// A ledger under Primary itself (the predefined Profit & Loss A/c).
    Ledger(LedgerId),
}

/// Inflow and outflow, both positive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Flow {
    inflow: Paise,
    outflow: Paise,
}

impl Flow {
    /// Adds one other line of a voucher that touches cash (debit positive).
    fn add_line(&mut self, debit_positive: Paise) -> Result<(), ReportError> {
        if debit_positive.is_negative() {
            self.inflow = self.inflow.checked_add(debit_positive.checked_neg()?)?;
        } else {
            self.outflow = self.outflow.checked_add(debit_positive)?;
        }
        Ok(())
    }

    fn plus(self, other: Flow) -> Result<Flow, ReportError> {
        Ok(Flow {
            inflow: self.inflow.checked_add(other.inflow)?,
            outflow: self.outflow.checked_add(other.outflow)?,
        })
    }

    fn cells(self) -> Result<Vec<Cell>, ReportError> {
        Ok(vec![
            Cell::Signed(self.inflow),
            Cell::Signed(self.outflow),
            Cell::Signed(self.inflow.checked_sub(self.outflow)?),
        ])
    }
}

/// The reason a cash flow report cannot be drawn for `params`, if any.
fn refused(params: &ReportParams, title: &str) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                format!("{title}: comparative or monthly columns"),
                "the report lays out its own months; run it once per period",
            ));
        }
    }
    match &params.scenario {
        ledgerly_model::Scenario::Actual => {}
        ledgerly_model::Scenario::Including(_) | ledgerly_model::Scenario::WithTypes(_) => {
            return Some(Outcome::unsupported(
                format!("{title} under a named scenario"),
                "the cash flow is computed from the actual books",
            ));
        }
    }
    if params.filter != ReportFilter::default() || params.exceptions_only {
        return Some(Outcome::unsupported(
            format!("{title}: filters or exceptions"),
            "a filtered cash flow would not be the movement of the cash balances; clear the filter",
        ));
    }
    None
}

/// Whether `group` is one of `which` or sits under one.
pub(crate) fn under(books: &Books, group: Option<GroupId>, which: &[ReservedGroup]) -> bool {
    let mut next = group;
    // The hop bound stops a cyclic chart.
    for _ in 0..=books.masters.groups.len() {
        let Some(g) = next.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if g.reserved.is_some_and(|r| which.contains(&r)) {
            return true;
        }
        next = g.parent;
    }
    false
}

/// The group directly under Primary that `group` sits in.
fn primary_of(books: &Books, group: GroupId) -> Result<GroupId, ReportError> {
    let mut current = group;
    for _ in 0..=books.masters.groups.len() {
        let g = books
            .masters
            .groups
            .get(&current)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("group {}", current.0),
            })?;
        match g.parent {
            None => return Ok(current),
            Some(parent) => current = parent,
        }
    }
    Err(ReportError::Invalid {
        field: "groups".to_owned(),
        reason: format!("group {} does not reach Primary", group.0),
    })
}

const CASH: [ReservedGroup; 3] = [
    ReservedGroup::CashInHand,
    ReservedGroup::BankAccounts,
    ReservedGroup::BankOd,
];

/// Whether a posting counts, as in the trial balance (see the module notes).
pub(crate) fn counted(
    books: &Books,
    p: &Posting,
    as_of: ledgerly_core::Date,
) -> Result<bool, ReportError> {
    let vt = books
        .masters
        .voucher_types
        .get(&p.type_id)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("voucher type {}", p.type_id.0),
        })?;
    match vt.base {
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => return Ok(false),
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
    Ok(match p.status {
        VoucherStatus::Regular => true,
        VoucherStatus::PostDated => p.date <= as_of,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    })
}

/// One voucher's counted lines: whether it touches cash, and its other lines.
#[derive(Default)]
struct Lines {
    cash: bool,
    others: Vec<(Side, Paise)>,
}

/// The counted lines of every voucher dated in `period`, by voucher.
fn vouchers(
    books: &Books,
    period: Period,
    as_of: ledgerly_core::Date,
) -> Result<BTreeMap<VoucherId, (ledgerly_core::Date, Lines)>, ReportError> {
    let mut out: BTreeMap<VoucherId, (ledgerly_core::Date, Lines)> = BTreeMap::new();
    for p in &books.postings {
        if !period.contains(p.date) || !counted(books, p, as_of)? {
            continue;
        }
        let ledger = books
            .masters
            .ledgers
            .get(&p.ledger)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("ledger {} named by voucher {}", p.ledger.0, p.voucher.0),
            })?;
        let entry = out
            .entry(p.voucher)
            .or_insert_with(|| (p.date, Lines::default()));
        if under(books, ledger.group, &CASH) {
            entry.1.cash = true;
            continue;
        }
        let side = match ledger.group {
            Some(g) => Side::Group(primary_of(books, g)?),
            None => Side::Ledger(ledger.id),
        };
        entry.1.others.push((side, p.amount.to_signed()?));
    }
    Ok(out)
}

/// The flows of `period`, by where they came from or went to.
fn flows_by_side(
    books: &Books,
    period: Period,
    as_of: ledgerly_core::Date,
) -> Result<BTreeMap<Side, Flow>, ReportError> {
    let mut out: BTreeMap<Side, Flow> = BTreeMap::new();
    for (_, lines) in vouchers(books, period, as_of)?.values() {
        if !lines.cash {
            continue;
        }
        for (side, amount) in &lines.others {
            out.entry(*side).or_default().add_line(*amount)?;
        }
    }
    Ok(out)
}

/// The total of `flows`.
fn total(flows: &BTreeMap<Side, Flow>) -> Result<Flow, ReportError> {
    flows
        .values()
        .try_fold(Flow::default(), |acc, f| acc.plus(*f))
}

fn columns() -> Vec<ColumnHeader> {
    ["Inflow", "Outflow", "Nett Flow"]
        .iter()
        .map(|l| ColumnHeader {
            label: (*l).to_owned(),
            period: None,
        })
        .collect()
}

/// The months of `params.period`, each clipped to it.
fn months(params: &ReportParams) -> Result<Vec<(String, Period)>, ReportError> {
    let fy = ledgerly_core::FinancialYear::containing(params.period.from())?;
    let monthly = ReportParams {
        columns: ColumnSpec::Monthly,
        ..params.clone()
    };
    crate::params::expand_columns(&monthly, fy)?
        .into_iter()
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

/// The Cash Flow: one row per month of `params.period` (clipped to it), with its inflow, outflow
/// and nett flow, and the totals. Enter on a month opens its Cash Flow Summary.
///
/// # Errors
/// [`ReportError::Invalid`] when the kind is not the cash flow or the period is not inside one
/// financial year; [`ReportError::NotFound`] for a posting naming a missing ledger, group or
/// voucher type; [`ReportError::Money`] on overflow.
pub fn cash_flow(books: &Books, params: &ReportParams) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::CashFlow)?;
    if let Some(r) = refused(params, TITLE) {
        return Ok(r);
    }
    let mut rows = Vec::new();
    let mut sum = Flow::default();
    for (label, month) in months(params)? {
        let flow = total(&flows_by_side(books, month, params.as_of)?)?;
        sum = sum.plus(flow)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Analysis(AnalysisDrill::CashFlowSummary(month))),
            label,
            depth: 0,
            kind: RowKind::Item,
            cells: flow.cells()?,
        });
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: sum.cells()?,
        notes: vec![NOTE.to_owned()],
    }))
}

/// The note under both reports.
const NOTE: &str = "Cash is the cash and bank balances. A transfer between them is neither inflow nor outflow; each other line of a voucher is a flow of its group.";

/// The Cash Flow Summary of `params.period`: one row per primary group (and the Profit & Loss
/// A/c) that cash came from or went to, by name, with the totals.
///
/// # Errors
/// As [`cash_flow`].
pub fn cash_flow_summary(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::CashFlowSummary)?;
    if let Some(r) = refused(params, SUMMARY_TITLE) {
        return Ok(r);
    }
    let flows = flows_by_side(books, params.period, params.as_of)?;
    let mut named: Vec<(String, Side, Flow)> = Vec::new();
    for (side, flow) in &flows {
        let name = match side {
            Side::Group(g) => books.masters.groups.get(g).map(|g| g.name.clone()),
            Side::Ledger(l) => books.masters.ledgers.get(l).map(|l| l.name.clone()),
        }
        .ok_or_else(|| ReportError::NotFound {
            what: "a group or ledger of the cash flow".to_owned(),
        })?;
        named.push((name, *side, *flow));
    }
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rows = Vec::new();
    for (name, side, flow) in named {
        let kind = match side {
            Side::Group(_) => RowKind::Group,
            Side::Ledger(_) => RowKind::Ledger,
        };
        rows.push(ReportRow {
            // The pages do not say what a group of the summary opens, so it opens nothing.
            key: None,
            label: name,
            depth: 0,
            kind,
            cells: flow.cells()?,
        });
    }
    Ok(Outcome::Value(Report {
        title: SUMMARY_TITLE.to_owned(),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: total(&flows)?.cells()?,
        notes: vec![NOTE.to_owned()],
    }))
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
