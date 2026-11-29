//! Attendance vouchers and payroll vouchers, with their auto-fill.
//!
//! The behaviour follows the product's payroll voucher help (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30):
//! * Attendance auto-fill takes the voucher date, the employee or group, the attendance or
//!   production type and a default value to fill, and lists every employee with that value.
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
use ledgerly_payroll::masters::{
    AttendanceTypeId, Employee, EmployeeGroup, EmployeeGroupId, EmployeeId, PayHead, PayHeadType,
    StatutoryType,
};
use ledgerly_payroll::pf::establishment_total;
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay, salary_details_for};
use serde::{Deserialize, Serialize};

use super::masters::{PayrollMasters, parse, refuse, to_json};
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

fn employed_between(e: &Employee, from: Date, to: Date) -> bool {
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
        bills: Vec::new(),
        cost: Vec::new(),
        bank: None,
        ineligible_itc: None,
    }
}

/// The payroll record kept on a voucher, if it is a payroll voucher.
///
/// # Errors
/// [`ApiError::BadSetting`] when the record cannot be read.
pub fn stored_payroll(v: &Voucher) -> Result<Option<PayrollRecord>, ApiError> {
    v.extra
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
            for l in &w.lines {
                let Some(h) = heads.get(&l.pay_head) else {
                    continue;
                };
                let slot = match h.statutory {
                    Some(StatutoryType::IncomeTax) => &mut t.tax_deducted,
                    Some(StatutoryType::ProfessionalTax) => &mut t.professional_tax,
                    None if h.kind.is_earning() && h.taxable => &mut t.salary,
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
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_attendance_voucher(
        &mut self,
        v: &AttendanceVoucher,
    ) -> Result<Outcome<()>, ApiError> {
        let what = "Attendance voucher";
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
        let key = format!("{ATTENDANCE_PREFIX}{:08}", v.number);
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
        employees.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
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
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let m = self.payroll_masters()?;
        let Some(config) = m.config.clone() else {
            return Ok(Outcome::unsupported(
                what,
                "set the company's payroll settings (PF rate) first",
            ));
        };
        if !books.masters.ledgers.contains_key(&fill.ledger) {
            return Ok(Outcome::unsupported(
                what,
                format!("there is no ledger with id {}", fill.ledger.0),
            ));
        }
        if !is_calendar_month(fill.from, fill.to) {
            return Ok(Outcome::unsupported(
                what,
                "Ledgerly processes payroll one calendar month at a time",
            ));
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
        let posted = posted_payroll(&books)?;
        if fill.process == Process::PfContribution {
            if fill.group.is_some() {
                return Ok(Outcome::unsupported(
                    what,
                    "EDLI and admin charges are worked for the whole establishment; process the PF contribution for every employee at once",
                ));
            }
            if posted
                .iter()
                .any(|p| p.record.process == Process::PfContribution && p.record.from == fill.from)
            {
                return Ok(Outcome::unsupported(
                    what,
                    "the PF contribution for this month is already posted; alter or cancel that voucher instead",
                ));
            }
        }
        let worked = match work_employees(self, &m, &posted, fill, config.pf_rate)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (workings, without) = worked;
        let lines = match journal_lines(&m, &workings, fill)? {
            Outcome::Value(l) => l,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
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
}

fn posted_payroll(books: &Books) -> Result<Vec<PostedPayroll>, ApiError> {
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        if v.status == VoucherStatus::Cancelled {
            continue;
        }
        if let Some(record) = stored_payroll(v)? {
            out.push(PostedPayroll {
                voucher: v.id,
                number: v.number.clone(),
                date: v.date,
                record,
            });
        }
    }
    out.sort_by_key(|p| (p.date, p.voucher));
    Ok(out)
}

type Worked = (Vec<PayWorking>, Vec<EmployeeId>);

fn work_employees(
    api: &Api,
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    fill: &PayrollFill,
    pf_rate: ledgerly_core::Rate,
) -> Result<Outcome<Worked>, ApiError> {
    let attendance = api.attendance_between(fill.from, fill.to)?;
    let mut employees: Vec<&Employee> = m
        .employees
        .values()
        .filter(|e| in_group(e, &m.groups, fill.group))
        .filter(|e| employed_between(e, fill.from, fill.to))
        .collect();
    employees.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let none_attendance = BTreeMap::new();
    let none_values = BTreeMap::new();
    let mut workings = Vec::new();
    let mut without = Vec::new();
    for e in employees {
        let Some(details) = salary_details_for(e, &m.groups, &m.salary, fill.to) else {
            without.push(e.id);
            continue;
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
        let statutory = StatutoryContext {
            pf_rate,
            tax_to_date: tax_to_date(e.id, fill.from, posted, &m.pay_heads)?,
        };
        let input = PayInput {
            employee: e,
            heads: &m.pay_heads,
            attendance_types: &m.attendance_types,
            details,
            from: fill.from,
            to: fill.to,
            attendance: attendance.get(&e.id).unwrap_or(&none_attendance),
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
        series: None,
        date: fill.date,
        supply_date: None,
        payment_date: None,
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
        ),
        ledger_lines: lines,
        inventory_lines: Vec::new(),
        gst: None,
        tally: None,
        extra,
        price_level: None,
        forex: Vec::new(),
        additional_costs: Vec::new(),
    }
}
