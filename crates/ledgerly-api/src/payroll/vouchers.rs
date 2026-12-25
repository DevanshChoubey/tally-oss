//! Attendance vouchers and payroll vouchers, with their auto-fill.
//!
//! The behaviour follows the product's payroll voucher help (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30):
//! * Attendance auto-fill takes the voucher date, the employee or group, the attendance or
//!   production type, a default value to fill and the order (Sort by: Employee Name or
//!   Employee Number), and lists every employee with that value
//!   (<https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/>).
//! * Payroll auto-fill takes what to process for (Salary, PF Contribution, ESI Contribution,
//!   NPS Contribution), the period, the employee or group and the payroll (payable, bank or
//!   cash) ledger, and fills every employee's pay heads.
//!
//! Ledgerly keeps an attendance voucher as a `payroll.attendance.<number>` setting (it posts
//! nothing to the books). A payroll voucher is a journal: for the salary, each earning and
//! reimbursement pay head is debited, each deduction credited and the net salary credited to
//! the payroll ledger; for an employer's contribution, each contribution head is debited and
//! the payroll ledger credited. Every figure, and each employee's working, comes from
//! [`ledgerly_payroll::compute_pay`]; the working is kept on the voucher under
//! [`PAYROLL_KEY`].
//!
//! Not built: employee categories (the auto-fill's "Employee Category"), and the "User Defined"
//! process.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, LedgerLine, Voucher, VoucherMode, VoucherStatus};
use ledgerly_payroll::compute::is_calendar_month;
use ledgerly_payroll::esi::{contribution_period_start, was_covered};
use ledgerly_payroll::masters::{
    AttendanceTypeId, Calculation, Employee, EmployeeGroup, EmployeeGroupId, EmployeeId, PayHead,
    PayHeadType, StatutoryType,
};
use ledgerly_payroll::pf::establishment_total;
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate, employer_nps};
use ledgerly_payroll::tax_claims::RentMonth;
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use ledgerly_tds::DeductorOffice;
use ledgerly_tds::statement::GovernmentCategory;
use serde::{Deserialize, Serialize};

use super::masters::{Needs, PayrollMasters, STATUTORY_OFF, parse, refuse, to_json};
use super::month_checks;
use crate::error::ApiError;
use crate::facade::Api;

/// Prefix of an attendance voucher (`payroll.attendance.<number>`).
pub const ATTENDANCE_PREFIX: &str = "payroll.attendance.";
/// Key, in a journal's `extra`, of the payroll working it was posted from.
pub const PAYROLL_KEY: &str = "payroll.voucher";

/// One employee's attendance or production on an attendance voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttendanceEntry {
    /// The employee.
    pub employee: EmployeeId,
    /// The attendance or production type.
    pub attendance_type: AttendanceTypeId,
    /// Days, or units for a production type.
    pub value: Decimal,
}

/// An attendance voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttendanceVoucher {
    /// Voucher number.
    pub number: u64,
    /// Voucher date.
    pub date: Date,
    /// Narration.
    pub narration: String,
    /// The entries.
    pub entries: Vec<AttendanceEntry>,
}

/// The attendance auto-fill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttendanceFill {
    /// Voucher date: employees employed on it are listed.
    pub date: Date,
    /// The group (with its sub-groups); `None` is every employee.
    pub group: Option<EmployeeGroupId>,
    /// The attendance or production type.
    pub attendance_type: AttendanceTypeId,
    /// The default value to fill.
    pub value: Decimal,
    /// The order of the employees (the help's "Sort by").
    pub order: FillOrder,
}

/// The order the attendance auto-fill lists the employees in: the help's "Sort by" (Employee
/// Name or Employee Number; help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/,
/// read 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillOrder {
    /// By the employee's name.
    EmployeeName,
    /// By the employee number, compared as text (the master's number is free text, such as
    /// `E001`), then by name.
    EmployeeNumber,
}

/// The payroll auto-fill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollFill {
    /// What to process for.
    pub process: Process,
    /// First day of the month.
    pub from: Date,
    /// Last day of the month.
    pub to: Date,
    /// The group (with its sub-groups); `None` is every employee.
    pub group: Option<EmployeeGroupId>,
    /// The payroll ledger credited (salary payable, bank or cash; PF or ESI payable).
    pub ledger: LedgerId,
    /// Voucher date.
    pub date: Date,
    /// The new voucher's id.
    pub id: VoucherId,
    /// Values typed for "As User Defined Value" pay heads, by employee.
    pub user_values: BTreeMap<EmployeeId, BTreeMap<LedgerId, Paise>>,
}

/// What a payroll voucher was posted from, kept on it under [`PAYROLL_KEY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollRecord {
    /// What it processes.
    pub process: Process,
    /// First day of the month.
    pub from: Date,
    /// Last day of the month.
    pub to: Date,
    /// The payroll ledger credited.
    pub ledger: LedgerId,
    /// Each employee's pay.
    pub workings: Vec<PayWorking>,
}

/// A payroll voucher ready to post, with its working.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollDraft {
    /// The journal; post it with [`crate::Command::PostVoucher`].
    pub voucher: Voucher,
    /// The working kept on it.
    pub record: PayrollRecord,
    /// Employees in the group with no salary details in force, left out.
    pub without_salary_details: Vec<EmployeeId>,
}

/// A posted payroll voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedPayroll {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its number.
    pub number: Option<String>,
    /// Its date.
    pub date: Date,
    /// What it was posted from.
    pub record: PayrollRecord,
}

/// Whether `employee` is in `group` or one of its sub-groups (`None` is every employee).
pub fn in_group(
    employee: &Employee,
    groups: &BTreeMap<EmployeeGroupId, EmployeeGroup>,
    group: Option<EmployeeGroupId>,
) -> bool {
    let Some(wanted) = group else {
        return true;
    };
    let mut at = employee.group;
    for _ in 0..=groups.len() {
        let Some(g) = at else {
            return false;
        };
        if g == wanted {
            return true;
        }
        at = groups.get(&g).and_then(|x| x.under);
    }
    false
}

/// The setting key of attendance voucher `number`.
fn attendance_key(number: u64) -> String {
    format!("{ATTENDANCE_PREFIX}{number:08}")
}

/// Why `v` cannot change: the posted payroll vouchers `uses` hold pay worked from it.
fn covered(v: &AttendanceVoucher, uses: &[String]) -> String {
    format!(
        "voucher {} of {} is used by the posted payroll vouchers {}; cancel them first, or the pay they hold would no longer agree with the attendance",
        v.number,
        v.date,
        uses.join(", ")
    )
}

pub(super) fn employed_between(e: &Employee, from: Date, to: Date) -> bool {
    e.joined <= to && e.resigned.is_none_or(|r| r >= from)
}

pub(super) fn tax_year_start(on: Date) -> Option<Date> {
    let year = if u8::from(on.month()) >= 4 {
        on.year()
    } else {
        on.year() - 1
    };
    Date::from_calendar_date(year, time::Month::April, 1).ok()
}

fn plain_line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

/// The payroll record kept on a voucher, if it is a payroll voucher.
///
/// # Errors
/// [`ApiError::BadSetting`] when the record cannot be read.
pub fn stored_payroll(v: &Voucher) -> Result<Option<PayrollRecord>, ApiError> {
    v.rare
        .extra
        .get(PAYROLL_KEY)
        .map(|text| parse(PAYROLL_KEY, text))
        .transpose()
}

/// Income tax figures of the tax year before `from`, from earlier salary vouchers.
fn tax_to_date(
    employee: EmployeeId,
    from: Date,
    posted: &[PostedPayroll],
    heads: &BTreeMap<LedgerId, PayHead>,
) -> Result<TaxToDate, ApiError> {
    let mut t = TaxToDate::default();
    let Some(start) = tax_year_start(from) else {
        return Ok(t);
    };
    for p in posted {
        let r = &p.record;
        if r.process != Process::Salary || r.from < start || r.from >= from {
            continue;
        }
        for w in r.workings.iter().filter(|w| w.employee == employee) {
            t.rent_months.push(RentMonth::of(r.from, &w.lines, heads)?);
            for l in &w.lines {
                let Some(h) = heads.get(&l.pay_head) else {
                    continue;
                };
                let slot = match h.statutory {
                    Some(StatutoryType::IncomeTax) => &mut t.tax_deducted,
                    Some(StatutoryType::ProfessionalTax) => &mut t.professional_tax,
                    Some(StatutoryType::NpsTier1) if employer_nps(h) => &mut t.employer_nps,
                    None if h.kind.is_earning() && h.taxable => {
                        if h.nps_salary {
                            t.nps_salary = t
                                .nps_salary
                                .checked_add(l.amount)
                                .map_err(ledgerly_payroll::PayrollError::from)?;
                        }
                        &mut t.salary
                    }
                    Some(
                        StatutoryType::PfAccount
                        | StatutoryType::EpsAccount
                        | StatutoryType::EdliContribution
                        | StatutoryType::AdminCharges
                        | StatutoryType::EmployeeStateInsurance
                        | StatutoryType::NpsTier1
                        | StatutoryType::NpsTier2,
                    )
                    | None => continue,
                };
                *slot = slot
                    .checked_add(l.amount)
                    .map_err(ledgerly_payroll::PayrollError::from)?;
            }
        }
    }
    Ok(t)
}

/// Whether the employee was covered by ESI in a month of the contribution period before `from`,
/// from the posted payroll vouchers. `None` when no posted month shows it.
fn esi_covered_earlier(
    e: &Employee,
    from: Date,
    posted: &[PostedPayroll],
    heads: &BTreeMap<LedgerId, PayHead>,
) -> Option<bool> {
    let start = contribution_period_start(from)?;
    posted
        .iter()
        .map(|p| &p.record)
        .filter(|r| r.from >= start && r.from < from)
        .flat_map(|r| r.workings.iter().filter(|w| w.employee == e.id))
        .flat_map(|w| &w.lines)
        .filter(|l| {
            heads
                .get(&l.pay_head)
                .is_some_and(|h| h.statutory == Some(StatutoryType::EmployeeStateInsurance))
        })
        .filter_map(|l| was_covered(l.base?, l.amount, e.esi.disabled))
        .reduce(|a, b| a || b)
}

impl Api {
    /// Every attendance voucher, by number.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn attendance_vouchers(&self) -> Result<Vec<AttendanceVoucher>, ApiError> {
        let mut out = Vec::new();
        for (key, value) in self.payroll_settings()? {
            if key.starts_with(ATTENDANCE_PREFIX) {
                out.push(parse::<AttendanceVoucher>(&key, &value)?);
            }
        }
        out.sort_by_key(|v| v.number);
        Ok(out)
    }

    /// Deletes attendance voucher `number`. Refused for a number not recorded, and for a voucher
    /// a posted payroll voucher used (see [`Api::put_attendance_voucher`]): the refusal names
    /// those vouchers.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`]; as [`Api::books`].
    pub fn delete_attendance_voucher(&mut self, number: u64) -> Result<Outcome<()>, ApiError> {
        let what = "Attendance voucher";
        if let Outcome::Unsupported(u) = self.payroll_gate(what, Needs::Payroll)? {
            return Ok(Outcome::Unsupported(u));
        }
        let Some(old) = self
            .attendance_vouchers()?
            .into_iter()
            .find(|v| v.number == number)
        else {
            return refuse(what, format!("there is no attendance voucher {number}"));
        };
        let uses = self.attendance_uses(old.date, old.entries.iter().map(|e| e.employee))?;
        if !uses.is_empty() {
            return refuse(what, covered(&old, &uses));
        }
        // An empty value removes the setting.
        self.change_setting(&attendance_key(number), "")?;
        Ok(Outcome::Value(()))
    }

    /// The posted payroll vouchers (not cancelled) for the month holding `date` that paid one of
    /// `employees`, named by number and process ("9 (Salary)"). Every process reads the
    /// month's attendance, so each counts. When the books cannot be read the reason is the one
    /// entry, so that nothing is changed unchecked.
    fn attendance_uses(
        &self,
        date: Date,
        employees: impl Iterator<Item = EmployeeId>,
    ) -> Result<Vec<String>, ApiError> {
        let employees: std::collections::BTreeSet<EmployeeId> = employees.collect();
        let posted = match self.payroll_vouchers()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => {
                return Ok(vec![format!(
                    "the payroll vouchers cannot be read: {}",
                    u.reason
                )]);
            }
        };
        Ok(posted
            .iter()
            .filter(|p| p.record.from <= date && date <= p.record.to)
            .filter(|p| {
                p.record
                    .workings
                    .iter()
                    .any(|w| employees.contains(&w.employee))
            })
            .map(|p| {
                format!(
                    "{} ({})",
                    p.number.clone().unwrap_or_else(|| p.voucher.0.to_string()),
                    p.record.process.label()
                )
            })
            .collect())
    }

    /// The next free attendance voucher number.
    ///
    /// # Errors
    /// As [`Api::attendance_vouchers`].
    pub fn next_attendance_number(&self) -> Result<u64, ApiError> {
        Ok(self
            .attendance_vouchers()?
            .last()
            .map_or(1, |v| v.number.saturating_add(1)))
    }

    /// Saves an attendance voucher (a new number creates it, an existing one alters it).
    /// Employees and types must exist, the employee must be employed on the date, values must
    /// not be negative and an employee appears once per type.
    ///
    /// A posted payroll voucher is worked from the attendance of its month, so its pay must keep
    /// agreeing with it: a voucher is refused when a posted payroll voucher (any process) for the
    /// month of its date paid one of its employees, and an alter is refused when that is so of
    /// the voucher as stored or as altered. An alter that changes only the narration, or
    /// nothing, is saved. The refusal names the payroll vouchers.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_attendance_voucher(
        &mut self,
        v: &AttendanceVoucher,
    ) -> Result<Outcome<()>, ApiError> {
        let what = "Attendance voucher";
        if let Outcome::Unsupported(u) = self.payroll_gate(what, Needs::Payroll)? {
            return Ok(Outcome::Unsupported(u));
        }
        let m = self.payroll_masters()?;
        if v.entries.is_empty() {
            return refuse(what, "enter at least one employee");
        }
        let mut seen = std::collections::BTreeSet::new();
        for e in &v.entries {
            let Some(emp) = m.employees.get(&e.employee) else {
                return refuse(
                    what,
                    format!("there is no employee with id {}", e.employee.0),
                );
            };
            if !m.attendance_types.contains_key(&e.attendance_type) {
                return refuse(
                    what,
                    format!(
                        "there is no attendance type with id {}",
                        e.attendance_type.0
                    ),
                );
            }
            if !employed_between(emp, v.date, v.date) {
                return refuse(what, format!("{} is not employed on {}", emp.name, v.date));
            }
            if e.value < Decimal::ZERO {
                return refuse(what, format!("{}'s value cannot be negative", emp.name));
            }
            if !seen.insert((e.employee, e.attendance_type)) {
                return refuse(
                    what,
                    format!("{} appears twice for the same type", emp.name),
                );
            }
        }
        let stored = self
            .attendance_vouchers()?
            .into_iter()
            .find(|s| s.number == v.number);
        // Saved untouched, or with only the narration changed, nothing a figure reads changes.
        let unchanged = stored
            .as_ref()
            .is_some_and(|old| old.date == v.date && old.entries == v.entries);
        if !unchanged {
            for check in stored.iter().chain(std::iter::once(v)) {
                let uses =
                    self.attendance_uses(check.date, check.entries.iter().map(|e| e.employee))?;
                if !uses.is_empty() {
                    return refuse(what, covered(check, &uses));
                }
            }
        }
        let key = attendance_key(v.number);
        let value = to_json(&key, v)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The attendance auto-fill: every employee of the group employed on the date, by name,
    /// with the default value.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn attendance_autofill(
        &self,
        fill: &AttendanceFill,
    ) -> Result<Outcome<Vec<AttendanceEntry>>, ApiError> {
        let what = "Attendance auto-fill";
        if let Outcome::Unsupported(u) = self.payroll_gate(what, Needs::Payroll)? {
            return Ok(Outcome::Unsupported(u));
        }
        let m = self.payroll_masters()?;
        if !m.attendance_types.contains_key(&fill.attendance_type) {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "there is no attendance type with id {}",
                    fill.attendance_type.0
                ),
            ));
        }
        if fill.value < Decimal::ZERO {
            return Ok(Outcome::unsupported(what, "the value cannot be negative"));
        }
        let mut employees: Vec<&Employee> = m
            .employees
            .values()
            .filter(|e| in_group(e, &m.groups, fill.group))
            .filter(|e| employed_between(e, fill.date, fill.date))
            .collect();
        match fill.order {
            FillOrder::EmployeeName => {
                employees.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
            }
            FillOrder::EmployeeNumber => employees.sort_by(|a, b| {
                a.number
                    .cmp(&b.number)
                    .then(a.name.cmp(&b.name))
                    .then(a.id.cmp(&b.id))
            }),
        }
        Ok(Outcome::Value(
            employees
                .into_iter()
                .map(|e| AttendanceEntry {
                    employee: e.id,
                    attendance_type: fill.attendance_type,
                    value: fill.value,
                })
                .collect(),
        ))
    }

    /// Each employee's attendance and production from the attendance vouchers dated `from` to
    /// `to`, summed by type.
    ///
    /// # Errors
    /// As [`Api::attendance_vouchers`]; [`ApiError::Payroll`] on overflow.
    pub fn attendance_between(
        &self,
        from: Date,
        to: Date,
    ) -> Result<BTreeMap<EmployeeId, BTreeMap<AttendanceTypeId, Decimal>>, ApiError> {
        let mut out: BTreeMap<EmployeeId, BTreeMap<AttendanceTypeId, Decimal>> = BTreeMap::new();
        for v in self.attendance_vouchers()? {
            if v.date < from || v.date > to {
                continue;
            }
            for e in v.entries {
                let slot = out
                    .entry(e.employee)
                    .or_default()
                    .entry(e.attendance_type)
                    .or_insert(Decimal::ZERO);
                *slot = slot
                    .checked_add(e.value)
                    .ok_or(ledgerly_payroll::PayrollError::Money(
                        ledgerly_core::MoneyError::Overflow,
                    ))?;
            }
        }
        Ok(out)
    }

    /// Every payroll voucher in the books (cancelled ones left out), by date.
    ///
    /// # Errors
    /// [`ApiError::Stale`] and the other [`Api::books`] errors; [`ApiError::BadSetting`] for a
    /// record this build cannot read.
    pub fn payroll_vouchers(&self) -> Result<Outcome<Vec<PostedPayroll>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::Payroll,
            crate::security::Action::Display,
        )?;
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(posted_payroll(&books)?))
    }

    /// The payroll auto-fill: a journal for the process, the month and the group, with every
    /// employee's pay worked by the engine. Nothing is posted.
    ///
    /// Unsupported: no payroll settings; a ledger or journal voucher type missing; a period
    /// that is not a calendar month; a PF contribution for one group, or for a month already
    /// posted (EDLI and admin are the establishment's); an employee already processed; any
    /// employee's pay the engine cannot work (the reason names the employee); nothing to post.
    ///
    /// # Errors
    /// As [`Api::books`] and [`Api::payroll_masters`].
    pub fn payroll_draft(&self, fill: &PayrollFill) -> Result<Outcome<PayrollDraft>, ApiError> {
        let what = "Payroll voucher";
        let statutory_on = match self.draft_features(what, fill.process)? {
            Outcome::Value(on) => on,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let m = self.payroll_masters()?;
        let pf_rate = match draft_pf_rate(&m, statutory_on) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = ledger_refusal(&books, fill.ledger) {
            return Ok(Outcome::unsupported(what, reason));
        }
        if let Some(reason) = period_refusal(fill) {
            return Ok(Outcome::unsupported(what, reason));
        }
        let Some(type_id) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Journal)
            .map(|t| t.id)
        else {
            return Ok(Outcome::unsupported(
                what,
                "the company has no journal voucher type",
            ));
        };
        // A voucher drafted again for its own id (an alteration, round s33) leaves itself out: its
        // employees are not "already processed", and its tax is not tax deducted before it.
        let posted = posted_before(&books, fill.id)?;
        if fill.process == Process::PfContribution
            && let Some(reason) = pf_refusal(fill, &posted)
        {
            return Ok(Outcome::unsupported(what, reason));
        }
        let worked = match work_employees(self, &m, &posted, fill, pf_rate)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (workings, without) = worked;
        if let Some(reason) = unused_value(&books, &m, &workings, fill) {
            return Ok(Outcome::unsupported(what, reason));
        }
        let lines = match journal_lines(&m, &workings, fill)? {
            Outcome::Value(l) => l,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = over_recovered(&books, &m, &lines, fill)? {
            return Ok(Outcome::unsupported(what, reason));
        }
        let record = PayrollRecord {
            process: fill.process,
            from: fill.from,
            to: fill.to,
            ledger: fill.ledger,
            workings,
        };
        let mut extra = BTreeMap::new();
        extra.insert(PAYROLL_KEY.to_owned(), to_json(PAYROLL_KEY, &record)?);
        let voucher = journal(fill, type_id, lines, extra);
        Ok(Outcome::Value(PayrollDraft {
            voucher,
            record,
            without_salary_details: without,
        }))
    }

    /// The ledgers a payroll voucher can credit, by name: those [`Api::payroll_draft`] takes for
    /// [`PayrollFill::ledger`].
    ///
    /// # Errors
    /// As [`Api::books`].
    pub fn payroll_ledgers(&self) -> Result<Outcome<Vec<(LedgerId, String)>>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out: Vec<(LedgerId, String)> = books
            .masters
            .ledgers
            .values()
            .filter(|l| suits_payroll(&books, l.group))
            .map(|l| (l.id, l.name.clone()))
            .collect();
        out.sort_by_key(|(id, name)| (name.to_lowercase(), *id));
        Ok(Outcome::Value(out))
    }

    /// The amounts a payroll voucher of `process` for the month and the group takes as typed
    /// ([`PayrollFill::user_values`]): each employee, by name, with each pay head As User Defined
    /// Value of their salary details, in its order. An employee the process already paid for the
    /// month is left out.
    ///
    /// # Errors
    /// As [`Api::payroll_vouchers`] and [`Api::payroll_masters`].
    pub fn payroll_typed_heads(
        &self,
        process: Process,
        (from, to): (Date, Date),
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<Vec<(EmployeeId, LedgerId)>>, ApiError> {
        let posted = match self.payroll_vouchers()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let m = self.payroll_masters()?;
        let mut out = Vec::new();
        for e in to_process(&m, group, (from, to)) {
            let paid = posted.iter().any(|p| {
                p.record.process == process
                    && p.record.from == from
                    && p.record.workings.iter().any(|w| w.employee == e.id)
            });
            // Details the month cannot be worked on are the draft's to refuse, in its words.
            let Outcome::Value(Some(details)) = month_checks::details_for(&m, e, (from, to)) else {
                continue;
            };
            if paid {
                continue;
            }
            for line in &details.lines {
                if m.pay_heads.get(&line.pay_head).is_some_and(|h| {
                    h.calculation == Calculation::UserDefined && process.includes(h)
                }) {
                    out.push((e.id, line.pay_head));
                }
            }
        }
        Ok(Outcome::Value(out))
    }

    /// The company features a payroll draft of `process` needs: `Value(statutory on)`, or the
    /// refusal of `what`.
    fn draft_features(&self, what: &str, process: Process) -> Result<Outcome<bool>, ApiError> {
        let needs = match process {
            Process::Salary => Needs::Payroll,
            Process::PfContribution | Process::EsiContribution | Process::NpsContribution => {
                Needs::Statutory
            }
        };
        if let Outcome::Unsupported(u) = self.payroll_gate(what, needs)? {
            return Ok(Outcome::Unsupported(u));
        }
        Ok(Outcome::Value(self.payroll_features()?.statutory_on()))
    }
}

/// The PF rate a payroll draft works with. With statutory off no pay head may have a statutory
/// type (`set_payroll_features` and `put_pay_head` refuse it), so nothing reads the rate and
/// none is needed; with it on, the company's payroll settings must hold it.
fn draft_pf_rate(m: &PayrollMasters, statutory_on: bool) -> Outcome<Option<ledgerly_core::Rate>> {
    let what = "Payroll voucher";
    if !statutory_on && m.pay_heads.values().any(|h| h.statutory.is_some()) {
        return Outcome::unsupported(what, STATUTORY_OFF);
    }
    match (&m.config, statutory_on) {
        (Some(config), _) => Outcome::Value(Some(config.pf_rate)),
        (None, false) => Outcome::Value(None),
        (None, true) => {
            Outcome::unsupported(what, "set the company's payroll settings (PF rate) first")
        }
    }
}

/// Why the payroll ledger cannot be credited.
fn ledger_refusal(books: &Books, id: LedgerId) -> Option<String> {
    let Some(ledger) = books.masters.ledgers.get(&id) else {
        return Some(format!("there is no ledger with id {}", id.0));
    };
    (!suits_payroll(books, ledger.group)).then(|| {
        format!(
            "{} is not a ledger to credit a payroll voucher to; choose a payable ledger under Current Liabilities, or a bank or cash ledger",
            ledger.name
        )
    })
}

/// Why the period and the voucher date cannot be processed.
fn period_refusal(fill: &PayrollFill) -> Option<String> {
    if !is_calendar_month(fill.from, fill.to) {
        return Some("Ledgerly processes payroll one calendar month at a time".to_owned());
    }
    (fill.date < fill.from).then(|| {
        format!(
            "the voucher date ({}) is before the month it is for begins ({}); date it in that month or after",
            fill.date, fill.from
        )
    })
}

/// Why a PF contribution cannot be processed: EDLI and admin charges are the establishment's.
fn pf_refusal(fill: &PayrollFill, posted: &[PostedPayroll]) -> Option<&'static str> {
    if fill.group.is_some() {
        return Some(
            "EDLI and admin charges are worked for the whole establishment; process the PF contribution for every employee at once",
        );
    }
    posted
        .iter()
        .any(|p| p.record.process == Process::PfContribution && p.record.from == fill.from)
        .then_some(
            "the PF contribution for this month is already posted; alter or cancel that voucher instead",
        )
}

/// The posted payroll vouchers other than `id`.
fn posted_before(books: &Books, id: VoucherId) -> Result<Vec<PostedPayroll>, ApiError> {
    Ok(posted_payroll(books)?
        .into_iter()
        .filter(|p| p.voucher != id)
        .collect())
}

pub(crate) fn posted_payroll(books: &Books) -> Result<Vec<PostedPayroll>, ApiError> {
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if v.status == VoucherStatus::Cancelled {
            continue;
        }
        if let Some(record) = stored_payroll(v)? {
            out.push(PostedPayroll {
                voucher: v.id,
                number: v.number.as_deref().map(str::to_owned),
                date: v.date,
                record,
            });
        }
    }
    out.sort_by_key(|p| (p.date, p.voucher));
    Ok(out)
}

/// Why a drafted payroll voucher is not posted: another voucher, posted since it was worked out
/// or before, already pays one of its employees for the same process and month.
pub(crate) fn repeated_refusal(
    books: &Books,
    v: &Voucher,
) -> Result<Option<ledgerly_core::Unsupported>, ApiError> {
    let Some(record) = stored_payroll(v)? else {
        return Ok(None);
    };
    let other = posted_before(books, v.id)?.into_iter().find(|p| {
        p.record.process == record.process
            && p.record.from == record.from
            && p.record
                .workings
                .iter()
                .any(|w| record.workings.iter().any(|x| x.employee == w.employee))
    });
    Ok(other.map(|p| ledgerly_core::Unsupported {
        what: "Payroll voucher".to_owned(),
        reason: format!(
            "{} for {} {} is already processed for one of its employees in voucher {}",
            record.process.label(),
            record.from.month(),
            record.from.year(),
            p.number.as_deref().unwrap_or("(unnumbered)")
        ),
    }))
}

/// Why the loans and advances recovered are more than the books show to be owed, on the voucher
/// date or once every voucher posted is counted; `None` when none is.
///
/// Only a pay head whose ledger is an asset is looked at (the help puts a salary advance under
/// "Loans & Advances (Asset)"): what is recovered for a lender outside is owed to them, not by
/// the employee. The ledger is one for every employee, so the whole recovery is set against the
/// whole balance; what each employee owes is not in the books.
fn over_recovered(
    books: &Books,
    m: &PayrollMasters,
    lines: &[LedgerLine],
    fill: &PayrollFill,
) -> Result<Option<String>, ApiError> {
    let error =
        |e: ledgerly_core::MoneyError| ApiError::from(ledgerly_payroll::PayrollError::from(e));
    for line in lines {
        if m.pay_heads.get(&line.ledger).map(|h| h.kind) != Some(PayHeadType::LoansAndAdvances) {
            continue;
        }
        let Some(ledger) = books
            .masters
            .ledgers
            .get(&line.ledger)
            .filter(|l| is_asset(books, l.group))
        else {
            continue;
        };
        let opening = ledger.opening.to_signed().map_err(error)?;
        let (mut on_date, mut in_all) = (opening, opening);
        // What the books hold, by the engine's rule: a memorandum, a reversing journal and an
        // optional or cancelled voucher give no advance.
        let held = ledgerly_engine::scenario::effective_postings(
            books,
            &ledgerly_model::Scenario::Actual,
            Date::MAX,
        )?;
        let held = match held {
            Outcome::Value(held) => held,
            Outcome::Unsupported(u) => return Ok(Some(format!("{}: {}", u.what, u.reason))),
        };
        for p in held
            .into_iter()
            .filter(|p| p.ledger == line.ledger && p.voucher != fill.id)
        {
            let amount = p.amount.to_signed().map_err(error)?;
            in_all = in_all.checked_add(amount).map_err(error)?;
            if p.date <= fill.date {
                on_date = on_date.checked_add(amount).map_err(error)?;
            }
        }
        let owed = on_date.min(in_all).max(Paise::ZERO);
        if line.amount.amount > owed {
            return Ok(Some(format!(
                "{} recovers {}, and only {} is owed on it; enter the advance, or recover no more than that",
                ledger.name,
                line.amount.amount.to_rupees(),
                owed.to_rupees()
            )));
        }
    }
    Ok(None)
}

/// Whether the account group, or the primary group above it, is an asset.
fn is_asset(books: &Books, group: Option<ledgerly_core::GroupId>) -> bool {
    nature_of(books, group) == Some(ledgerly_model::Nature::Asset)
}

/// Whether a payroll voucher can credit a ledger: the help's "Payroll/Bank/Cash Ledger"
/// (<https://help.tallysolutions.com/salary-process-tally/> and
/// <https://help.tallysolutions.com/salary-payment-tally/>, read 2026-12-21) is a payable ledger,
/// which it puts under Current Liabilities
/// (<https://help.tallysolutions.com/payroll-create-payable-ledgers-tally/>, read 2026-12-21), or
/// a bank or cash ledger. Any liability is taken for a payable ledger.
fn suits_payroll(books: &Books, group: Option<ledgerly_core::GroupId>) -> bool {
    use ledgerly_model::ReservedGroup;
    let mut at = group;
    for _ in 0..=books.masters.groups.len() {
        let Some(g) = at.and_then(|id| books.masters.groups.get(&id)) else {
            break;
        };
        if matches!(
            g.reserved,
            Some(ReservedGroup::BankAccounts | ReservedGroup::CashInHand)
        ) {
            return true;
        }
        at = g.parent;
    }
    nature_of(books, group) == Some(ledgerly_model::Nature::Liability)
}

/// The nature of the account group, from the primary group above it.
fn nature_of(
    books: &Books,
    group: Option<ledgerly_core::GroupId>,
) -> Option<ledgerly_model::Nature> {
    let mut at = group;
    // A parent loop cannot hold more groups than there are, so the walk always ends.
    for _ in 0..=books.masters.groups.len() {
        let g = at.and_then(|id| books.masters.groups.get(&id))?;
        if g.nature.is_some() {
            return g.nature;
        }
        at = g.parent;
    }
    None
}

/// Why a value typed for the voucher would not be used, naming the employee and the pay head;
/// `None` when every one is.
fn unused_value(
    books: &Books,
    m: &PayrollMasters,
    workings: &[PayWorking],
    fill: &PayrollFill,
) -> Option<String> {
    for (employee, values) in &fill.user_values {
        let Some(e) = m.employees.get(employee) else {
            return Some(format!(
                "a value is typed for employee {}, who does not exist",
                employee.0
            ));
        };
        let Some(w) = workings.iter().find(|w| w.employee == *employee) else {
            return Some(format!(
                "a value is typed for {}, whom this voucher does not pay",
                e.name
            ));
        };
        for (head, amount) in values {
            let name = books
                .masters
                .ledgers
                .get(head)
                .map_or_else(|| format!("ledger {}", head.0), |l| l.name.clone());
            if m.pay_heads.get(head).map(|h| &h.calculation) != Some(&Calculation::UserDefined) {
                return Some(format!(
                    "a value is typed for {name}, which is not a pay head As User Defined Value"
                ));
            }
            if !w.lines.iter().any(|l| l.pay_head == *head && l.included) {
                return Some(format!(
                    "a value is typed for {name}, which {} does not have in this {} voucher",
                    e.name,
                    fill.process.label()
                ));
            }
            if amount.get() < 0 {
                return Some(format!(
                    "the value typed for {name} of {} is negative",
                    e.name
                ));
            }
        }
    }
    None
}

type Worked = (Vec<PayWorking>, Vec<EmployeeId>);

/// The employees of the group employed in the month, by name.
fn to_process(
    m: &PayrollMasters,
    group: Option<EmployeeGroupId>,
    (from, to): (Date, Date),
) -> Vec<&Employee> {
    let mut employees: Vec<&Employee> = m
        .employees
        .values()
        .filter(|e| in_group(e, &m.groups, group))
        .filter(|e| employed_between(e, from, to))
        .collect();
    employees.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    employees
}

/// Whether the employer is the Central or a State Government (Income-tax Act 2025 s.124(1)), from
/// the deductor's details; `None` for a Government office whose category is not entered.
fn government_employer(details: &crate::tds::masters::DeductorDetails) -> Option<bool> {
    match details.office {
        DeductorOffice::Other => Some(false),
        DeductorOffice::Government => details.government.category.map(|c| match c {
            GovernmentCategory::Central | GovernmentCategory::State => true,
            GovernmentCategory::StatutoryCentral
            | GovernmentCategory::StatutoryState
            | GovernmentCategory::AutonomousCentral
            | GovernmentCategory::AutonomousState
            | GovernmentCategory::LocalCentral
            | GovernmentCategory::LocalState => false,
        }),
    }
}

fn work_employees(
    api: &Api,
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    fill: &PayrollFill,
    pf_rate: Option<ledgerly_core::Rate>,
) -> Result<Outcome<Worked>, ApiError> {
    let attendance = api.attendance_between(fill.from, fill.to)?;
    let employees = to_process(m, fill.group, (fill.from, fill.to));
    let none_attendance = BTreeMap::new();
    let none_values = BTreeMap::new();
    let government_employer = api
        .deductor_details(crate::tds::TaxKind::Tds)?
        .and_then(|d| government_employer(&d));
    let mut workings = Vec::new();
    let mut without = Vec::new();
    for e in employees {
        let details = match month_checks::details_for(m, e, (fill.from, fill.to)) {
            Outcome::Value(Some(d)) => d,
            Outcome::Value(None) => {
                without.push(e.id);
                continue;
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(p) = posted.iter().find(|p| {
            p.record.process == fill.process
                && p.record.from == fill.from
                && p.record.workings.iter().any(|w| w.employee == e.id)
        }) {
            return Ok(Outcome::unsupported(
                "Payroll voucher",
                format!(
                    "{} is already processed for {} in voucher {}",
                    e.name,
                    fill.process.label(),
                    p.number.as_deref().unwrap_or("(unnumbered)")
                ),
            ));
        }
        let entered = attendance.get(&e.id).unwrap_or(&none_attendance);
        if let Outcome::Unsupported(u) =
            month_checks::attendance(m, e, details, (fill.from, fill.to), entered)
        {
            return Ok(Outcome::Unsupported(u));
        }
        let mut tax_so_far = tax_to_date(e.id, fill.from, posted, &m.pay_heads)?;
        month_checks::earlier_months(api, m, posted, e, fill.from, &mut tax_so_far)?;
        tax_so_far.government_employer = government_employer;
        let statutory = StatutoryContext {
            pf_rate,
            tax_to_date: tax_so_far,
            esi_covered_earlier: esi_covered_earlier(e, fill.from, posted, &m.pay_heads),
        };
        let input = PayInput {
            employee: e,
            heads: &m.pay_heads,
            attendance_types: &m.attendance_types,
            details,
            from: fill.from,
            to: fill.to,
            attendance: entered,
            user_values: fill.user_values.get(&e.id).unwrap_or(&none_values),
            statutory: &statutory,
            process: fill.process,
        };
        match compute_pay(&input)? {
            Outcome::Value(w) => workings.push(w),
            Outcome::Unsupported(u) => {
                return Ok(Outcome::unsupported(
                    format!("{}: {}", e.name, u.what),
                    u.reason,
                ));
            }
        }
    }
    if workings.is_empty() {
        return Ok(Outcome::unsupported(
            "Payroll voucher",
            "no employee in the group has salary details in force for the month",
        ));
    }
    Ok(Outcome::Value((workings, without)))
}

/// An employer head's total for the voucher: EDLI and admin charges are the establishment's
/// totals (rounded, with the admin minimum); the others are the members' shares added up.
fn employer_total(statutory: Option<StatutoryType>, shares: &[Paise]) -> Result<Paise, ApiError> {
    match statutory {
        Some(StatutoryType::EdliContribution) => Ok(establishment_total(shares, false)?),
        Some(StatutoryType::AdminCharges) => Ok(establishment_total(shares, true)?),
        Some(
            StatutoryType::PfAccount
            | StatutoryType::EpsAccount
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::ProfessionalTax
            | StatutoryType::NpsTier1
            | StatutoryType::NpsTier2
            | StatutoryType::IncomeTax,
        )
        | None => {
            let mut t = Paise::ZERO;
            for a in shares {
                t = t
                    .checked_add(*a)
                    .map_err(|e| ApiError::from(ledgerly_payroll::PayrollError::from(e)))?;
            }
            Ok(t)
        }
    }
}

fn journal_lines(
    m: &PayrollMasters,
    workings: &[PayWorking],
    fill: &PayrollFill,
) -> Result<Outcome<Vec<LedgerLine>>, ApiError> {
    let overflow =
        |e: ledgerly_core::MoneyError| ApiError::from(ledgerly_payroll::PayrollError::from(e));
    let mut dr: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    let mut cr: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    let mut credit_to_ledger = Paise::ZERO;
    let mut members: BTreeMap<LedgerId, Vec<Paise>> = BTreeMap::new();
    for w in workings {
        for l in w.lines.iter().filter(|l| l.included) {
            let Some(h) = m.pay_heads.get(&l.pay_head) else {
                continue;
            };
            let debit = match fill.process {
                Process::Salary => {
                    if !h.affects_net {
                        continue;
                    }
                    match h.kind {
                        PayHeadType::Earnings | PayHeadType::Reimbursements => true,
                        PayHeadType::Deductions
                        | PayHeadType::LoansAndAdvances
                        | PayHeadType::EmployeeStatutoryDeductions => false,
                        PayHeadType::EmployerStatutoryContributions
                        | PayHeadType::EmployerOtherCharges
                        | PayHeadType::Gratuity
                        | PayHeadType::NotApplicable => continue,
                    }
                }
                Process::PfContribution | Process::EsiContribution | Process::NpsContribution => {
                    members.entry(l.pay_head).or_default().push(l.amount);
                    continue;
                }
            };
            let side = if debit { &mut dr } else { &mut cr };
            let slot = side.entry(l.pay_head).or_insert(Paise::ZERO);
            *slot = slot.checked_add(l.amount).map_err(overflow)?;
        }
        if fill.process == Process::Salary {
            credit_to_ledger = credit_to_ledger.checked_add(w.net).map_err(overflow)?;
        }
    }
    // An employer's contribution: EDLI and admin charges are the establishment's totals
    // (rounded, with the admin minimum); the others are the members' shares added up.
    for (head, shares) in members {
        let total = employer_total(m.pay_heads.get(&head).and_then(|h| h.statutory), &shares)?;
        credit_to_ledger = credit_to_ledger.checked_add(total).map_err(overflow)?;
        dr.insert(head, total);
    }
    let mut lines: Vec<LedgerLine> = dr
        .into_iter()
        .filter(|(_, a)| !a.is_zero())
        .map(|(l, a)| plain_line(l, SignedAmount::dr(a)))
        .collect();
    lines.extend(
        cr.into_iter()
            .filter(|(_, a)| !a.is_zero())
            .map(|(l, a)| plain_line(l, SignedAmount::cr(a))),
    );
    if !credit_to_ledger.is_zero() {
        lines.push(plain_line(fill.ledger, SignedAmount::cr(credit_to_ledger)));
    }
    if lines.is_empty() {
        return Ok(Outcome::unsupported(
            "Payroll voucher",
            format!(
                "every amount for {} is zero; there is nothing to post",
                fill.process.label()
            ),
        ));
    }
    Ok(Outcome::Value(lines))
}

fn journal(
    fill: &PayrollFill,
    type_id: ledgerly_core::VoucherTypeId,
    lines: Vec<LedgerLine>,
    extra: BTreeMap<String, String>,
) -> Voucher {
    Voucher {
        id: fill.id,
        type_id,
        number: None,
        rare: ledgerly_model::RareFields {
            extra: extra.into(),
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date: fill.date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: format!(
            "{} for {} {}",
            fill.process.label(),
            fill.from.month(),
            fill.from.year()
        )
        .into(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}
