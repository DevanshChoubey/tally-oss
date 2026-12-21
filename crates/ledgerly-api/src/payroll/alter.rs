//! Altering a posted payroll voucher (round s33).
//!
//! The product opens a saved voucher in alteration mode
//! (<https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and its
//! payroll auto-fill takes the process, the period, the employee group and the payroll ledger
//! (the payroll voucher help cited in [`super::vouchers`], read 2026-11-30). Every figure of a payroll voucher here is the engine's
//! ([`super::vouchers`]), so an alteration changes what the auto-fill takes that the stored
//! voucher can keep: the voucher date, the payroll ledger and the narration. The engine works the
//! pay out again for the same process, month and employees, leaving the voucher itself out of
//! what was posted before it.
//!
//! Two guards keep a figure from changing that the user did not touch:
//! - The voucher drafted again with its stored inputs must give the stored lines and working;
//!   otherwise the masters or attendance changed since it was posted, and the alteration is
//!   refused with that reason.
//! - A voucher another posted payroll voucher was worked from is refused: a contribution of the
//!   same month is worked from the salary posted, and a later month's income tax from the tax
//!   deducted before it, as an attendance voucher a payroll voucher used is refused.

use ledgerly_core::{Date, LedgerId, Outcome, VoucherId};
use ledgerly_model::{Books, Voucher};
use ledgerly_payroll::Process;
use ledgerly_payroll::masters::StatutoryType;

use super::vouchers::{PayrollFill, posted_payroll, stored_payroll};
use crate::error::ApiError;
use crate::facade::Api;

/// What the refusals are for.
const WHAT: &str = "altering a payroll voucher";

/// What an alteration of a payroll voucher changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollChanges {
    /// The voucher date.
    pub date: Date,
    /// The payroll ledger credited (salary payable, bank or cash; PF or ESI payable).
    pub ledger: LedgerId,
    /// The narration.
    pub narration: String,
}

/// A payroll voucher altered: the voucher to send, and the employee group it was found to be
/// processed for (`None` is every employee).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollAltered {
    /// The voucher to send with [`crate::Command::AlterVoucher`].
    pub voucher: Voucher,
    /// The group of the auto-fill that gives the stored voucher.
    pub group: Option<ledgerly_payroll::masters::EmployeeGroupId>,
    /// That group's name; `None` for every employee.
    pub group_name: Option<String>,
}

impl Api {
    /// The stored payroll voucher `id` with `changes`, its pay worked out again by the engine:
    /// the voucher to send with [`crate::Command::AlterVoucher`]. Its id, type, number and status
    /// are the stored ones. `changes` equal to the stored date, ledger and narration give the
    /// stored voucher exactly.
    ///
    /// `Unsupported` when `id` is not a payroll voucher, another posted payroll voucher was
    /// worked from it, or the engine's pay for its stored inputs is not the stored pay.
    ///
    /// # Errors
    /// As [`Api::payroll_draft`].
    pub fn payroll_alteration(
        &self,
        id: VoucherId,
        changes: &PayrollChanges,
    ) -> Result<Outcome<PayrollAltered>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(stored) = books.vouchers.get(&id).cloned() else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("voucher {} is not in the books", id.0),
            ));
        };
        let Some(record) = stored_payroll(&stored)? else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the voucher is not a payroll voucher",
            ));
        };
        let employees: Vec<_> = record.workings.iter().map(|w| w.employee).collect();
        if let Some(why) =
            used_by_others(&books, &stored, (record.from, record.process), &employees)?
        {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        let m = self.payroll_masters()?;
        let mut groups = vec![None];
        groups.extend(m.groups.keys().copied().map(Some));
        let fill_of = |group, ledger, date| PayrollFill {
            process: record.process,
            from: record.from,
            to: record.to,
            group,
            ledger,
            date,
            id,
            user_values: std::collections::BTreeMap::new(),
        };
        // The group is not stored: it is the one whose draft, with the stored inputs, is the
        // stored voucher.
        let mut found = None;
        for group in groups {
            let fill = fill_of(group, record.ledger, stored.date);
            let Outcome::Value(draft) = self.payroll_draft(&fill)? else {
                continue;
            };
            let same_people = draft
                .record
                .workings
                .iter()
                .map(|w| w.employee)
                .eq(employees.iter().copied());
            if same_people && kept(&stored, &draft.voucher, &stored.narration) == stored {
                found = Some(group);
                break;
            }
        }
        let Some(group) = found else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the pay the engine works out today for this voucher's month and employees is not the pay stored on it (the masters, salary details or attendance changed since it was posted, or it was posted with values typed for user-defined pay heads); altering it here would change figures nobody touched",
            ));
        };
        let fill = fill_of(group, changes.ledger, changes.date);
        Ok(match self.payroll_draft(&fill)? {
            Outcome::Value(draft) => Outcome::Value(PayrollAltered {
                voucher: kept(&stored, &draft.voucher, changes.narration.trim()),
                group,
                group_name: group.and_then(|g| m.groups.get(&g)).map(|g| g.name.clone()),
            }),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}

/// `stored` with the date, lines and working of `draft`, and `narration`.
fn kept(stored: &Voucher, draft: &Voucher, narration: &str) -> Voucher {
    let mut v = stored.clone();
    v.date = draft.date;
    v.narration = narration.into();
    v.ledger_lines.clone_from(&draft.ledger_lines);
    v.rare.extra.clone_from(&draft.rare.extra);
    v
}

/// Why the salary voucher `id` is not cancelled or deleted, naming what to cancel first: a posted
/// contribution of the same month for one of its employees, or a later salary of the tax year
/// whose income tax counts what this one paid and deducted. A contribution, and a voucher already
/// cancelled, hold nothing.
pub(super) fn worked_from_refusal(
    api: &Api,
    books: &Books,
    id: VoucherId,
) -> Result<Option<ledgerly_core::Unsupported>, ApiError> {
    let Some(stored) = books
        .vouchers
        .get(&id)
        .filter(|v| v.status != ledgerly_model::VoucherStatus::Cancelled)
    else {
        return Ok(None);
    };
    let Some(record) = stored_payroll(stored)?.filter(|r| r.process == Process::Salary) else {
        return Ok(None);
    };
    let year = ledgerly_payroll::income_tax::tax_year(record.from);
    let heads = api.pay_heads_for_checks()?;
    let paid = |e| record.workings.iter().any(|w| w.employee == e);
    let taxed = |w: &ledgerly_payroll::PayWorking| {
        w.lines.iter().any(|l| {
            heads
                .get(&l.pay_head)
                .is_some_and(|h| h.statutory == Some(StatutoryType::IncomeTax))
        })
    };
    let first: Vec<String> = posted_payroll(books)?
        .into_iter()
        .filter(|p| p.voucher != id)
        .filter(|p| {
            let r = &p.record;
            let contribution = r.from == record.from && r.process != Process::Salary;
            let later = r.process == Process::Salary
                && r.from > record.from
                && ledgerly_payroll::income_tax::tax_year(r.from) == year;
            r.workings
                .iter()
                .any(|w| paid(w.employee) && (contribution || later && taxed(w)))
        })
        .map(|p| {
            format!(
                "{} ({}, {} {})",
                p.number.unwrap_or_else(|| p.voucher.0.to_string()),
                p.record.process.label(),
                p.record.from.month(),
                p.record.from.year()
            )
        })
        .collect();
    Ok((!first.is_empty()).then(|| ledgerly_core::Unsupported {
        what: "Payroll voucher".to_owned(),
        reason: format!(
            "the posted payroll vouchers {} were worked from this salary; cancel them first",
            first.join(", ")
        ),
    }))
}

/// Why `stored`, a payroll voucher of `process` for the month from `from` paying `employees`,
/// cannot be altered because another posted payroll voucher for one of them was worked from it:
/// one for the same month (a contribution worked from the salary, or the salary a contribution
/// was worked from), or, for a salary, a later month's salary (its income tax counts the tax
/// deducted before it). `None` when there is none.
fn used_by_others(
    books: &Books,
    stored: &Voucher,
    (from, process): (Date, Process),
    employees: &[ledgerly_payroll::masters::EmployeeId],
) -> Result<Option<String>, ApiError> {
    let others: Vec<String> = posted_payroll(books)?
        .into_iter()
        .filter(|p| p.voucher != stored.id)
        .filter(|p| {
            p.record
                .workings
                .iter()
                .any(|w| employees.contains(&w.employee))
        })
        .filter(|p| {
            // A contribution of the same month is worked from the salary of that month; a later
            // salary's income tax counts the tax a salary deducted before it.
            p.record.from == from
                || (p.record.from > from
                    && process == Process::Salary
                    && p.record.process == Process::Salary)
        })
        .map(|p| {
            format!(
                "{} ({})",
                p.number.unwrap_or_else(|| p.voucher.0.to_string()),
                p.record.process.label()
            )
        })
        .collect();
    if others.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "the posted payroll vouchers {} were worked from this voucher or it from them; cancel them first, or the pay they hold would no longer agree with it",
        others.join(", ")
    )))
}
