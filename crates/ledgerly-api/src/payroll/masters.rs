//! Payroll masters over a company file: employee groups, employees, attendance and production
//! types, pay heads (a payroll role on a ledger) and salary details, plus the company's payroll
//! settings.
//!
//! Each master is a `SettingChanged` event holding JSON under its own key; an empty value
//! removes it. The checks are `ledgerly-payroll`'s plus the ones that need the books (the pay
//! head's ledger exists, names are unique, references resolve).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Decimal, LedgerId, Outcome, Rate};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, Calculation, ComputeOn, Employee,
    EmployeeGroup, EmployeeGroupId, EmployeeId, PayHead, PerDayBasis, SalaryDetails, SalaryOwner,
};
use ledgerly_payroll::{check_attendance_type, check_employee, check_pay_head};
use ledgerly_store::Event;

use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::events::read_all;
use crate::facade::Api;

/// Setting key of the company's payroll settings.
pub const CONFIG_KEY: &str = "payroll.config";
/// Prefix of an employee group (`payroll.group.<id>`).
pub const GROUP_PREFIX: &str = "payroll.group.";
/// Prefix of an employee (`payroll.employee.<id>`).
pub const EMPLOYEE_PREFIX: &str = "payroll.employee.";
/// Prefix of an attendance or production type (`payroll.attendance_type.<id>`).
pub const ATTENDANCE_TYPE_PREFIX: &str = "payroll.attendance_type.";
/// Prefix of a pay head (`payroll.pay_head.<ledger id>`).
pub const PAY_HEAD_PREFIX: &str = "payroll.pay_head.";
/// Prefix of an owner's salary details (`payroll.salary.employee.<id>` or
/// `payroll.salary.group.<id>`), holding every revision.
pub const SALARY_PREFIX: &str = "payroll.salary.";

/// The company's payroll settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollConfig {
    /// The PF contribution rate: 12% for establishments the Code on Social Security 2020
    /// s.16(1)(a) proviso notifies, 10% otherwise.
    pub pf_rate: Rate,
    /// The PF establishment code.
    pub pf_establishment: String,
    /// The ESI employer code.
    pub esi_employer_code: String,
    /// The professional tax registration number.
    pub pt_registration: String,
}

impl PayrollConfig {
    /// The 12% rate.
    pub fn twelve_percent() -> Rate {
        Rate(Decimal::from(12_u8))
    }
}

/// Every payroll master of the company.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PayrollMasters {
    /// Payroll settings; `None` until set.
    pub config: Option<PayrollConfig>,
    /// Employee groups.
    pub groups: BTreeMap<EmployeeGroupId, EmployeeGroup>,
    /// Employees.
    pub employees: BTreeMap<EmployeeId, Employee>,
    /// Attendance and production types.
    pub attendance_types: BTreeMap<AttendanceTypeId, AttendanceType>,
    /// Pay heads by ledger.
    pub pay_heads: BTreeMap<LedgerId, PayHead>,
    /// Salary details, every owner and revision.
    pub salary: Vec<SalaryDetails>,
}

pub(super) fn parse<T: for<'de> Deserialize<'de>>(key: &str, value: &str) -> Result<T, ApiError> {
    serde_json::from_str(value).map_err(|_| ApiError::BadSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    })
}

pub(super) fn to_json<T: Serialize>(key: &str, value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value).map_err(|e| ApiError::BadSetting {
        key: key.to_owned(),
        value: e.to_string(),
    })
}

fn salary_key(owner: SalaryOwner) -> String {
    match owner {
        SalaryOwner::Employee(e) => format!("{SALARY_PREFIX}employee.{}", e.0),
        SalaryOwner::Group(g) => format!("{SALARY_PREFIX}group.{}", g.0),
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "keeps every refusal a one-line return in the Api methods"
)]
pub(super) fn refuse(what: &str, reason: impl Into<String>) -> Result<Outcome<()>, ApiError> {
    Ok(Outcome::unsupported(what, reason))
}

impl Api {
    /// The latest value of every `payroll.` setting, empty values left out.
    pub(super) fn payroll_settings(&self) -> Result<BTreeMap<String, String>, ApiError> {
        let mut latest: BTreeMap<String, String> = BTreeMap::new();
        for record in read_all(self.store())? {
            match record.event {
                Event::SettingChanged { key, after, .. } => {
                    if key.starts_with("payroll.") {
                        latest.insert(key, after);
                    }
                }
                Event::MasterCreated(_)
                | Event::MasterAltered { .. }
                | Event::MasterDeleted(_)
                | Event::VoucherPosted(_)
                | Event::VoucherAltered { .. }
                | Event::VoucherCancelled { .. }
                | Event::VoucherDeleted { .. }
                | Event::PeriodLocked { .. }
                | Event::StatementImported(_)
                | Event::MatchConfirmed(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::AiActivityRecorded(_)
                | Event::EDocRecorded(_) => {}
            }
        }
        latest.retain(|_, v| !v.is_empty());
        Ok(latest)
    }

    /// Every payroll master of the company.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] for a master
    /// this build cannot read.
    pub fn payroll_masters(&self) -> Result<PayrollMasters, ApiError> {
        let mut m = PayrollMasters::default();
        for (key, value) in self.payroll_settings()? {
            if key == CONFIG_KEY {
                m.config = Some(parse(&key, &value)?);
            } else if key.starts_with(GROUP_PREFIX) {
                let g: EmployeeGroup = parse(&key, &value)?;
                m.groups.insert(g.id, g);
            } else if key.starts_with(EMPLOYEE_PREFIX) {
                let e: Employee = parse(&key, &value)?;
                m.employees.insert(e.id, e);
            } else if key.starts_with(ATTENDANCE_TYPE_PREFIX) {
                let t: AttendanceType = parse(&key, &value)?;
                m.attendance_types.insert(t.id, t);
            } else if key.starts_with(PAY_HEAD_PREFIX) {
                let h: PayHead = parse(&key, &value)?;
                m.pay_heads.insert(h.ledger, h);
            } else if key.starts_with(SALARY_PREFIX) {
                let revisions: Vec<SalaryDetails> = parse(&key, &value)?;
                m.salary.extend(revisions);
            }
        }
        Ok(m)
    }

    /// Sets the company's payroll settings. The PF rate must be 10% or 12% (Code on Social
    /// Security 2020 s.16(1)(a)).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn set_payroll_config(&mut self, config: &PayrollConfig) -> Result<Outcome<()>, ApiError> {
        let ten = Rate(Decimal::from(10_u8));
        if config.pf_rate != ten && config.pf_rate != PayrollConfig::twelve_percent() {
            return refuse(
                "PF rate",
                "the Code on Social Security 2020 s.16(1)(a) sets 10%, or 12% for notified establishments",
            );
        }
        let value = to_json(CONFIG_KEY, config)?;
        self.change_setting(CONFIG_KEY, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Creates or alters an employee group. The name must be unique and the parent must exist
    /// without making a loop.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_employee_group(&mut self, group: &EmployeeGroup) -> Result<Outcome<()>, ApiError> {
        let m = self.payroll_masters()?;
        let what = "Employee group";
        if group.name.trim().is_empty() {
            return refuse(what, "enter a name");
        }
        if m.groups
            .values()
            .any(|g| g.id != group.id && g.name.eq_ignore_ascii_case(group.name.trim()))
        {
            return refuse(what, format!("a group named {} exists", group.name.trim()));
        }
        let mut parent = group.under;
        let mut seen = BTreeSet::from([group.id]);
        while let Some(p) = parent {
            if !seen.insert(p) {
                return refuse(what, "a group cannot be under itself");
            }
            let Some(found) = m.groups.get(&p) else {
                return refuse(what, format!("there is no employee group with id {}", p.0));
            };
            parent = found.under;
        }
        let key = format!("{GROUP_PREFIX}{}", group.id.0);
        let value = to_json(&key, group)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Creates or alters an employee.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_employee(&mut self, employee: &Employee) -> Result<Outcome<()>, ApiError> {
        if let Outcome::Unsupported(u) = check_employee(employee) {
            return Ok(Outcome::Unsupported(u));
        }
        let m = self.payroll_masters()?;
        let what = "Employee";
        if let Some(g) = employee.group
            && !m.groups.contains_key(&g)
        {
            return refuse(what, format!("there is no employee group with id {}", g.0));
        }
        if m.employees
            .values()
            .any(|e| e.id != employee.id && e.name.eq_ignore_ascii_case(employee.name.trim()))
        {
            return refuse(
                what,
                format!("an employee named {} exists", employee.name.trim()),
            );
        }
        let key = format!("{EMPLOYEE_PREFIX}{}", employee.id.0);
        let value = to_json(&key, employee)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Creates or alters an attendance or production type.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_attendance_type(&mut self, ty: &AttendanceType) -> Result<Outcome<()>, ApiError> {
        if let Outcome::Unsupported(u) = check_attendance_type(ty) {
            return Ok(Outcome::Unsupported(u));
        }
        let m = self.payroll_masters()?;
        let what = "Attendance/Production type";
        if let Some(p) = ty.under
            && (p == ty.id || !m.attendance_types.contains_key(&p))
        {
            return refuse(what, format!("there is no other type with id {}", p.0));
        }
        if m.attendance_types
            .values()
            .any(|t| t.id != ty.id && t.name.eq_ignore_ascii_case(ty.name.trim()))
        {
            return refuse(what, format!("a type named {} exists", ty.name.trim()));
        }
        let key = format!("{ATTENDANCE_TYPE_PREFIX}{}", ty.id.0);
        let value = to_json(&key, ty)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Makes a ledger a pay head, or alters its payroll settings. The ledger must exist; the
    /// attendance types and pay heads it refers to must exist.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_pay_head(&mut self, head: &PayHead) -> Result<Outcome<()>, ApiError> {
        if let Outcome::Unsupported(u) = check_pay_head(head) {
            return Ok(Outcome::Unsupported(u));
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let what = "Pay head";
        if !books.masters.ledgers.contains_key(&head.ledger) {
            return refuse(
                what,
                format!("there is no ledger with id {}", head.ledger.0),
            );
        }
        let m = self.payroll_masters()?;
        let type_is = |id: AttendanceTypeId, kinds: &[AttendanceKind]| {
            m.attendance_types
                .get(&id)
                .is_some_and(|t| kinds.contains(&t.kind))
        };
        match &head.calculation {
            Calculation::OnAttendance {
                attendance,
                per_day,
                ..
            } => {
                if !type_is(
                    *attendance,
                    &[
                        AttendanceKind::AttendanceWithPay,
                        AttendanceKind::LeaveWithoutPay,
                    ],
                ) {
                    return refuse(
                        what,
                        "On Attendance needs an attendance type with pay or without pay",
                    );
                }
                if let PerDayBasis::UserDefinedCalendar { calendar } = per_day
                    && !type_is(*calendar, &[AttendanceKind::UserDefinedCalendar])
                {
                    return refuse(what, "the per-day basis needs a user-defined calendar type");
                }
                if let PerDayBasis::UserDefined { days } = per_day
                    && *days == 0
                {
                    return refuse(what, "a month has more than zero days");
                }
            }
            Calculation::OnProduction { production } => {
                if !type_is(*production, &[AttendanceKind::Production]) {
                    return refuse(what, "On Production needs a production type");
                }
            }
            Calculation::Computed { compute, .. } | Calculation::Statutory { compute } => {
                if let ComputeOn::Formula { add, subtract } = compute {
                    if add.is_empty() {
                        return refuse(what, "the formula needs at least one pay head to add");
                    }
                    for id in add.iter().chain(subtract) {
                        if *id == head.ledger || !m.pay_heads.contains_key(id) {
                            return refuse(
                                what,
                                format!("ledger {} in the formula is not another pay head", id.0),
                            );
                        }
                    }
                }
            }
            Calculation::FlatRate | Calculation::UserDefined | Calculation::IncomeTaxSlab => {}
        }
        let key = format!("{PAY_HEAD_PREFIX}{}", head.ledger.0);
        let value = to_json(&key, head)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Saves salary details effective from a date (replacing a revision with the same date). The
    /// owner and every pay head must exist; flat-rate, on-attendance and on-production heads need
    /// a rate and the others take none.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_salary_details(&mut self, details: &SalaryDetails) -> Result<Outcome<()>, ApiError> {
        let m = self.payroll_masters()?;
        let what = "Salary details";
        let owner_exists = match details.owner {
            SalaryOwner::Employee(e) => m.employees.contains_key(&e),
            SalaryOwner::Group(g) => m.groups.contains_key(&g),
        };
        if !owner_exists {
            return refuse(what, "the employee or group does not exist");
        }
        if details.lines.is_empty() {
            return refuse(what, "add at least one pay head");
        }
        let mut seen = BTreeSet::new();
        for line in &details.lines {
            if !seen.insert(line.pay_head) {
                return refuse(what, format!("ledger {} is listed twice", line.pay_head.0));
            }
            let Some(head) = m.pay_heads.get(&line.pay_head) else {
                return refuse(
                    what,
                    format!("ledger {} is not a pay head", line.pay_head.0),
                );
            };
            let needs_rate = match head.calculation {
                Calculation::FlatRate
                | Calculation::OnAttendance { .. }
                | Calculation::OnProduction { .. } => true,
                Calculation::UserDefined
                | Calculation::Computed { .. }
                | Calculation::Statutory { .. }
                | Calculation::IncomeTaxSlab => false,
            };
            match (needs_rate, line.rate) {
                (true, None) => {
                    return refuse(what, format!("enter a rate for ledger {}", line.pay_head.0));
                }
                (true, Some(r)) if r.get() < 0 => {
                    return refuse(what, "a rate cannot be negative");
                }
                (false, Some(_)) => {
                    return refuse(
                        what,
                        format!(
                            "ledger {} is computed or entered in the voucher and takes no rate",
                            line.pay_head.0
                        ),
                    );
                }
                (true, Some(_)) | (false, None) => {}
            }
        }
        let key = salary_key(details.owner);
        let mut revisions: Vec<SalaryDetails> = m
            .salary
            .into_iter()
            .filter(|d| d.owner == details.owner && d.from != details.from)
            .collect();
        revisions.push(details.clone());
        revisions.sort_by_key(|d| d.from);
        let value = to_json(&key, &revisions)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Removes a payroll master by its setting key (for example `payroll.employee.3`).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn remove_payroll_master(&mut self, key: &str) -> Result<Outcome<()>, ApiError> {
        if !key.starts_with("payroll.") || key == CONFIG_KEY {
            return refuse("Payroll master", format!("{key} is not a payroll master"));
        }
        self.change_setting(key, "")?;
        Ok(Outcome::Value(()))
    }
}
