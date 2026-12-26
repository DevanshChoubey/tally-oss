//! Cheque Register, bank-wise (round s25): each bank account with its cheques by status.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/tally-prime/banking-utilities/cheque-register/`
//! (bank-wise rows; columns Available Cheques, Unreconciled, Reconciled, Blank, Cancelled and Out
//! of Period; Available Cheques are unused leaves and are shown only when a cheque range is set
//! for the bank) and `help.tallysolutions.com/cheque-payments-set-up/`
//! (a range is From Number, To Number and the Name of Cheque Book).
//!
//! A cheque is a credit line on a bank ledger (money out) whose bank allocation is a cheque, as
//! `ledgerly_bank::cheques::check_leaf` counts leaves; a debit line holds a cheque received, from
//! someone else's book. Each issued cheque falls in one column, tried in this order:
//!
//! 1. **Out of Period** when its date is outside `params.period`. Its date is the instrument date,
//!    or the voucher's when that is later (the cheque is not in the books before it) or the
//!    instrument has none. The page does not say which date decides; this is our choice.
//! 2. **Cancelled** when its voucher is cancelled. The page's Cancelled cheques are "voided"; a
//!    leaf voided without a voucher is not stored, so that part is not built.
//! 3. **Reconciled** when the bank has cleared it by the period's last day (a bank date, set only by
//!    a confirmed match).
//! 4. **Unreconciled** otherwise. A cheque cleared later is unreconciled on that day, as in the bank
//!    reconciliation as at it (round s111).
//!
//! A cheque on an optional voucher is in no column, but its leaf is used.
//!
//! **Available Cheques** are the leaves of the bank's ranges that no voucher (of any status) has
//! used, numbers compared as integers. A bank with no range shows it as `Unsupported`, and so does
//! a bank one of whose cheque numbers cannot be read as a leaf (it might be one of the range's).
//! The Blank column is not built: the page names no field that marks a leaf blank.
//!
//! Banks with a range or at least one issued cheque are listed, in name order. Counts are text
//! cells; the totals add each column across the banks, and the available total is `Unsupported`
//! when one bank's is.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{DrCr, LedgerId, Outcome, Unsupported};
use ledgerly_model::{Books, InstrumentKind, ReservedGroup, VoucherStatus};
use serde::{Deserialize, Serialize};

use crate::{
    Cell, ColumnHeader, ColumnSpec, Report, ReportError, ReportParams, ReportRow, RowKind,
};

/// A cheque range of one bank account: leaves `from..=to`, with the cheque book's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChequeRange {
    /// The bank ledger.
    pub bank: LedgerId,
    /// The first leaf number.
    pub from: u64,
    /// The last leaf number (inclusive).
    pub to: u64,
    /// The Name of Cheque Book.
    pub name: String,
}

impl ChequeRange {
    /// Builds a range.
    ///
    /// # Errors
    /// [`ReportError::Invalid`] when `from` is after `to`.
    pub fn new(bank: LedgerId, from: u64, to: u64, name: &str) -> Result<Self, ReportError> {
        if from > to {
            return Err(invalid(format!(
                "a cheque range runs upward; {from} is after {to}"
            )));
        }
        Ok(ChequeRange {
            bank,
            from,
            to,
            name: name.trim().to_owned(),
        })
    }

    /// The number of leaves in the range.
    #[must_use]
    pub fn leaves(&self) -> u64 {
        self.to.saturating_sub(self.from).saturating_add(1)
    }

    /// `true` when `leaf` is in the range.
    #[must_use]
    pub fn contains(&self, leaf: u64) -> bool {
        (self.from..=self.to).contains(&leaf)
    }
}

fn invalid(reason: impl Into<String>) -> ReportError {
    ReportError::Invalid {
        field: "cheque register".to_owned(),
        reason: reason.into(),
    }
}

/// The counts of one bank.
#[derive(Debug, Default)]
struct Counts {
    unreconciled: u64,
    reconciled: u64,
    cancelled: u64,
    out_of_period: u64,
    /// Leaf numbers written on any voucher's cheque on this bank.
    used: BTreeSet<u64>,
    /// Why the leaves used cannot all be known: the first cheque with no number or with a number
    /// that cannot be read as a leaf.
    unreadable: Option<String>,
}

/// Reads a cheque number as a leaf: ASCII digits only, at least one, within `u64`.
fn leaf(number: &str) -> Option<u64> {
    let t = number.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

/// `true` when `ledger` is under Bank Accounts or Bank OD (at any depth).
fn is_bank(books: &Books, ledger: LedgerId) -> bool {
    let mut next = books.masters.ledgers.get(&ledger).and_then(|l| l.group);
    for _ in 0..=books.masters.groups.len() {
        let Some(group) = next.and_then(|g| books.masters.groups.get(&g)) else {
            return false;
        };
        match group.reserved {
            Some(ReservedGroup::BankAccounts | ReservedGroup::BankOd) => return true,
            Some(_) | None => next = group.parent,
        }
    }
    false
}

fn add(n: &mut u64) -> Result<(), ReportError> {
    *n = n
        .checked_add(1)
        .ok_or_else(|| invalid("too many cheques to count"))?;
    Ok(())
}

/// The reason the register cannot be drawn for `params`, if any.
fn refused(params: &ReportParams) -> Option<Outcome<Report>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "Cheque Register with comparative or monthly columns",
                "the register has one set of status columns",
            ));
        }
    }
    match &params.scenario {
        ledgerly_model::Scenario::Actual => {}
        ledgerly_model::Scenario::Including(_) | ledgerly_model::Scenario::WithTypes(_) => {
            return Some(Outcome::unsupported(
                "Cheque Register under a named scenario",
                "cheques are counted from the actual books",
            ));
        }
    }
    let f = &params.filter;
    if !f.ledgers.is_empty()
        || !f.groups.is_empty()
        || !f.voucher_types.is_empty()
        || !f.items.is_empty()
        || params.exceptions_only
    {
        return Some(Outcome::unsupported(
            "Cheque Register with a filter",
            "filters are not built for the Cheque Register",
        ));
    }
    None
}

/// The cheques issued from each bank account (a range's bank counts even with none issued).
fn count_cheques(
    books: &Books,
    params: &ReportParams,
    ranges: &[ChequeRange],
) -> Result<BTreeMap<LedgerId, Counts>, ReportError> {
    let mut banks: BTreeMap<LedgerId, Counts> = BTreeMap::new();
    for r in ranges {
        banks.entry(r.bank).or_default();
    }
    for v in books.vouchers.values() {
        for line in &v.ledger_lines {
            let Some(bank) = &line.rare.bank else {
                continue;
            };
            let issued = line.amount.side == DrCr::Cr
                && bank.instrument == InstrumentKind::Cheque
                && is_bank(books, line.ledger);
            if !issued {
                continue;
            }
            let c = banks.entry(line.ledger).or_default();
            let which = || {
                v.number
                    .as_deref()
                    .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
            };
            match bank.instrument_number.as_deref().map(|n| (n, leaf(n))) {
                Some((_, Some(n))) => {
                    c.used.insert(n);
                }
                Some((number, None)) => {
                    if c.unreadable.is_none() {
                        c.unreadable = Some(format!(
                            "voucher {} has the cheque number '{number}', which cannot be read as a leaf, so the unused leaves cannot be counted",
                            which()
                        ));
                    }
                }
                None => {
                    if c.unreadable.is_none() {
                        c.unreadable = Some(format!(
                            "voucher {} pays by cheque with no cheque number, so the unused leaves cannot be counted",
                            which()
                        ));
                    }
                }
            }
            let on = bank.instrument_date.map_or(v.date, |on| on.max(v.date));
            let in_period = params.period.from() <= on && on <= params.period.to();
            match v.status {
                VoucherStatus::Optional => {}
                VoucherStatus::Regular | VoucherStatus::PostDated | VoucherStatus::Cancelled
                    if !in_period =>
                {
                    add(&mut c.out_of_period)?;
                }
                VoucherStatus::Cancelled => add(&mut c.cancelled)?,
                VoucherStatus::Regular | VoucherStatus::PostDated => {
                    if bank.bank_date.is_some_and(|day| day <= params.period.to()) {
                        add(&mut c.reconciled)?;
                    } else {
                        add(&mut c.unreconciled)?;
                    }
                }
            }
        }
    }
    Ok(banks)
}

/// The unused leaves of a bank's ranges, or the reason they cannot be counted.
fn available(
    name: &str,
    c: &Counts,
    own: &[&ChequeRange],
) -> Result<Result<u64, String>, ReportError> {
    if own.is_empty() {
        return Ok(Err(format!("no cheque range is set for {name}")));
    }
    if let Some(reason) = &c.unreadable {
        return Ok(Err(reason.clone()));
    }
    let mut leaves: BTreeSet<u64> = BTreeSet::new();
    let mut count: u64 = 0;
    for r in own {
        count = count
            .checked_add(r.leaves())
            .ok_or_else(|| invalid("too many cheque leaves to count"))?;
        leaves.extend(c.used.iter().copied().filter(|n| r.contains(*n)));
    }
    let used =
        u64::try_from(leaves.len()).map_err(|_| invalid("too many cheque leaves to count"))?;
    Ok(Ok(count.saturating_sub(used)))
}

/// The register's five status columns.
fn columns() -> Vec<ColumnHeader> {
    [
        "Available Cheques",
        "Unreconciled",
        "Reconciled",
        "Cancelled",
        "Out of Period",
    ]
    .iter()
    .map(|l| ColumnHeader {
        label: (*l).to_owned(),
        period: None,
    })
    .collect()
}

/// The Cheque Register for `params.period`, from the books and the stored cheque ranges.
///
/// `Unsupported` for comparative or monthly columns, a named scenario, filters or
/// `exceptions_only`.
///
/// # Errors
/// [`ReportError::Invalid`] when a range names a ledger that is not a bank account.
pub fn cheque_register(
    books: &Books,
    params: &ReportParams,
    ranges: &[ChequeRange],
) -> Result<Outcome<Report>, ReportError> {
    if let Some(refusal) = refused(params) {
        return Ok(refusal);
    }
    for r in ranges {
        if !is_bank(books, r.bank) {
            return Err(invalid(format!(
                "the cheque range '{}' is set for ledger {}, which is not a bank account",
                r.name, r.bank.0
            )));
        }
    }
    let banks = count_cheques(books, params, ranges)?;
    let mut rows = Vec::with_capacity(banks.len());
    let mut total_available: Option<u64> = Some(0);
    let mut totals = [0_u64; 4];
    let mut named: Vec<(String, LedgerId, Counts)> = banks
        .into_iter()
        .map(|(id, c)| {
            let name = books
                .masters
                .ledgers
                .get(&id)
                .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone());
            (name, id, c)
        })
        .collect();
    named.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    for (name, id, c) in named {
        let own: Vec<&ChequeRange> = ranges.iter().filter(|r| r.bank == id).collect();
        let first = match available(&name, &c, &own)? {
            Ok(n) => {
                total_available = total_available.and_then(|t| t.checked_add(n));
                Cell::Text(n.to_string())
            }
            Err(reason) => {
                total_available = None;
                Cell::Unsupported(Unsupported {
                    what: format!("available cheques of {name}"),
                    reason,
                })
            }
        };
        let figures = [c.unreconciled, c.reconciled, c.cancelled, c.out_of_period];
        for (t, n) in totals.iter_mut().zip(figures) {
            *t = t
                .checked_add(n)
                .ok_or_else(|| invalid("too many cheques to count"))?;
        }
        let mut cells = vec![first];
        cells.extend(figures.iter().map(|n| Cell::Text(n.to_string())));
        rows.push(ReportRow {
            key: None,
            label: name,
            depth: 0,
            kind: RowKind::Ledger,
            cells,
        });
    }
    let mut total_cells = vec![match total_available {
        Some(n) => Cell::Text(n.to_string()),
        None => Cell::Unsupported(Unsupported {
            what: "available cheques of all banks".to_owned(),
            reason: "the available cheques of a bank above are not known".to_owned(),
        }),
    }];
    total_cells.extend(totals.iter().map(|n| Cell::Text(n.to_string())));
    Ok(Outcome::Value(Report {
        title: "Cheque Register".to_owned(),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: total_cells,
        notes: vec![
            "Cheques issued from each bank account (credit lines by cheque). Out of Period goes by the cheque's date. Blank cheques and leaves voided without a voucher are not recorded.".to_owned(),
        ],
    }))
}
