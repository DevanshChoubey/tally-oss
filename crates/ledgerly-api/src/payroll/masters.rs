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
    EmployeeGroup, EmployeeGroupId, EmployeeId, PayHead, PayHeadType, PayrollUnit, PayrollUnitId,
    PerDayBasis, SalaryDetails, SalaryOwner, StatutoryType,
};
use ledgerly_payroll::{check_attendance_type, check_employee, check_pay_head};
use ledgerly_store::Event;

use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::facade::Api;

/// Setting key of the company's payroll settings.
pub const CONFIG_KEY: &str = "payroll.config";
/// Setting key of the company features "Maintain Payroll" and "Enable Payroll Statutory".
pub const FEATURES_KEY: &str = "payroll.features";
/// Why a payroll call is refused while "Maintain Payroll" is off.
pub const NOT_MAINTAINED: &str =
    "payroll is not maintained for this company; F11 turns on Maintain Payroll";
/// Why a statutory call is refused while "Enable Payroll Statutory" is off.
pub const STATUTORY_OFF: &str =
    "payroll statutory is not enabled for this company; F11 turns on Enable Payroll Statutory";

/// The company feature a payroll call needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    /// "Maintain Payroll".
    Payroll,
    /// "Maintain Payroll" and "Enable Payroll Statutory".
    Statutory,
}

/// Prefix of an employee group (`payroll.group.<id>`).
pub const GROUP_PREFIX: &str = "payroll.group.";
/// Prefix of an employee (`payroll.employee.<id>`).
pub const EMPLOYEE_PREFIX: &str = "payroll.employee.";
/// Prefix of an attendance or production type (`payroll.attendance_type.<id>`).
pub const ATTENDANCE_TYPE_PREFIX: &str = "payroll.attendance_type.";
/// Prefix of a unit of work (`payroll.unit.<id>`).
pub const UNIT_PREFIX: &str = "payroll.unit.";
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
    /// The other identifying numbers of the PF, ESI and NPS sections; a record stored before
    /// they existed reads with them empty.
    #[serde(default)]
    pub registrations: PayrollRegistrations,
}

/// The identifying numbers the help's payroll statutory settings list besides the PF and ESI
/// company codes (<https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read
/// 2026-11-30). None of them changes a figure.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PayrollRegistrations {
    /// Provident Fund: "Company account group code".
    #[serde(default)]
    pub pf_account_group_code: String,
    /// Provident Fund: "Company security code".
    #[serde(default)]
    pub pf_security_code: String,
    /// Employee State Insurance: "Name of ESI branch office".
    #[serde(default)]
    pub esi_branch_office: String,
    /// National Pension Scheme: "Corporate registration number".
    #[serde(default)]
    pub nps_registration: String,
    /// National Pension Scheme: "Corporate branch office number".
    #[serde(default)]
    pub nps_branch_office: String,
}

/// The company features (F11) that turn payroll on: "Maintain Payroll" and "Enable Payroll
/// Statutory" (<https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read
/// 2026-11-30). A company file stored before the switches existed reads with both on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayrollFeatures {
    /// "Maintain Payroll": payroll masters, vouchers and reports.
    pub maintain: bool,
    /// "Enable Payroll Statutory": the PF, ESI, NPS, professional tax and income tax features.
    pub statutory: bool,
}

impl PayrollFeatures {
    /// Whether the statutory features are in use: payroll maintained and statutory enabled.
    #[must_use]
    pub fn statutory_on(self) -> bool {
        self.maintain && self.statutory
    }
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
    /// Units of work.
    pub units: BTreeMap<PayrollUnitId, PayrollUnit>,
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
        self.guard_report(
            crate::security::ReportFacility::Payroll,
            crate::security::Action::Display,
        )?;
        self.stored_settings()
    }

    /// The pay heads for a check made on a user's behalf that shows none of them: a voucher is
    /// cancelled by a user who may not see payroll too, and the check still has to hold.
    pub(super) fn pay_heads_for_checks(&self) -> Result<BTreeMap<LedgerId, PayHead>, ApiError> {
        let mut heads = BTreeMap::new();
        for (key, value) in self.stored_settings()? {
            if key.starts_with(PAY_HEAD_PREFIX) {
                let head: PayHead = parse(&key, &value)?;
                heads.insert(head.ledger, head);
            }
        }
        Ok(heads)
    }

    fn stored_settings(&self) -> Result<BTreeMap<String, String>, ApiError> {
        let mut latest: BTreeMap<String, String> = BTreeMap::new();
        for record in self.journal()?.into_owned() {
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
                | Event::MatchRemoved(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::DuplicateDismissed { .. }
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
            } else if key.starts_with(UNIT_PREFIX) {
                let u: PayrollUnit = parse(&key, &value)?;
                m.units.insert(u.id, u);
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

    /// The company features "Maintain Payroll" and "Enable Payroll Statutory"; both on when the
    /// company has never stored them.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn payroll_features(&self) -> Result<PayrollFeatures, ApiError> {
        match self.setting(FEATURES_KEY)? {
            Some(value) if !value.is_empty() => parse(FEATURES_KEY, &value),
            Some(_) | None => Ok(PayrollFeatures {
                maintain: true,
                statutory: true,
            }),
        }
    }

    /// Stores the company features "Maintain Payroll" and "Enable Payroll Statutory". Turning
    /// either off keeps every master and voucher. Refused: payroll maintained with statutory off
    /// while a pay head has a statutory pay type (the refusal names them), since that head would
    /// be worked with the statutory features off.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`]; as [`Api::books`].
    pub fn set_payroll_features(
        &mut self,
        features: &PayrollFeatures,
    ) -> Result<Outcome<()>, ApiError> {
        if features.maintain && !features.statutory {
            let m = self.payroll_masters()?;
            let books = match self.books()? {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let mut names: Vec<String> = m
                .pay_heads
                .values()
                .filter(|h| h.statutory.is_some())
                .map(|h| {
                    books
                        .masters
                        .ledgers
                        .get(&h.ledger)
                        .map_or_else(|| format!("ledger {}", h.ledger.0), |l| l.name.clone())
                })
                .collect();
            if !names.is_empty() {
                names.sort();
                return refuse(
                    "Enable Payroll Statutory",
                    format!(
                        "these pay heads have a statutory pay type: {}; alter or delete them first",
                        names.join(", ")
                    ),
                );
            }
        }
        let value = to_json(FEATURES_KEY, features)?;
        self.change_setting(FEATURES_KEY, &value)?;
        Ok(Outcome::Value(()))
    }

    /// `Value(())` when the company feature `needs` is on; otherwise the refusal of `what`.
    ///
    /// # Errors
    /// As [`Api::payroll_features`].
    pub(crate) fn payroll_gate(&self, what: &str, needs: Needs) -> Result<Outcome<()>, ApiError> {
        let f = self.payroll_features()?;
        if !f.maintain {
            return refuse(what, NOT_MAINTAINED);
        }
        match needs {
            Needs::Payroll => Ok(Outcome::Value(())),
            Needs::Statutory => {
                if f.statutory {
                    Ok(Outcome::Value(()))
                } else {
                    refuse(what, STATUTORY_OFF)
                }
            }
        }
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
        if let Outcome::Unsupported(u) = group_check(&m, group) {
            return Ok(Outcome::Unsupported(u));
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
        if let Outcome::Unsupported(u) = employee_check(&m, employee) {
            return Ok(Outcome::Unsupported(u));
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
        // Counted as something else, the days already entered would pay or not pay anew.
        if m.attendance_types
            .get(&ty.id)
            .is_some_and(|old| old.kind != ty.kind)
            && let Some((_, name, uses)) = self.type_uses(&m, ty.id)?
            && !uses.is_empty()
        {
            return refuse(
                what,
                format!(
                    "what {name} counts cannot change while it is in use: {}",
                    uses.join("; ")
                ),
            );
        }
        // The unit is picked from the units of work
        // (<https://help.tallysolutions.com/create-attendance-or-production-types-payroll/>).
        if ty.kind == AttendanceKind::Production
            && !m
                .units
                .values()
                .any(|u| u.compound.is_none() && u.symbol == ty.unit)
        {
            return refuse(
                what,
                format!(
                    "there is no unit (work) with the symbol {}; create it under Units (Work) first",
                    ty.unit
                ),
            );
        }
        let key = format!("{ATTENDANCE_TYPE_PREFIX}{}", ty.id.0);
        let value = to_json(&key, ty)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Creates or alters a unit of work
    /// (<https://help.tallysolutions.com/create-payroll-units-tally/>, read 2026-11-30). A
    /// simple unit needs a symbol no other simple unit has. A compound unit names two different
    /// recorded simple units and a conversion above zero, and has no symbol of its own. A unit's
    /// symbol cannot change while a production type counts in it, and a unit a compound unit is
    /// made of cannot become compound.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_payroll_unit(&mut self, unit: &PayrollUnit) -> Result<Outcome<()>, ApiError> {
        let m = self.payroll_masters()?;
        let what = "Unit (work)";
        let before = m.units.get(&unit.id);
        match &unit.compound {
            None => {
                let symbol = unit.symbol.trim();
                if symbol.is_empty() {
                    return refuse(what, "enter a symbol");
                }
                if m.units.values().any(|u| {
                    u.id != unit.id
                        && u.compound.is_none()
                        && u.symbol.trim().eq_ignore_ascii_case(symbol)
                }) {
                    return refuse(what, format!("a unit with the symbol {symbol} exists"));
                }
            }
            Some(c) => {
                if !unit.symbol.trim().is_empty()
                    || !unit.formal_name.trim().is_empty()
                    || unit.decimal_places != 0
                {
                    return refuse(
                        what,
                        "a compound unit is named by its two units; leave the symbol, formal name and decimal places empty",
                    );
                }
                if c.first == c.second {
                    return refuse(what, "the first and second units must be different units");
                }
                for part in [c.first, c.second] {
                    match m.units.get(&part) {
                        None => {
                            return refuse(what, format!("there is no unit with id {}", part.0));
                        }
                        Some(u) if u.compound.is_some() || part == unit.id => {
                            return refuse(
                                what,
                                format!("unit {} is a compound unit; pick simple units", part.0),
                            );
                        }
                        Some(_) => {}
                    }
                }
                if c.conversion <= Decimal::ZERO {
                    return refuse(what, "the conversion must be more than zero");
                }
                let parts_of: Vec<String> = compound_users(&m, unit.id);
                if !parts_of.is_empty() {
                    return refuse(
                        what,
                        format!(
                            "the compound units {} are made of this unit",
                            parts_of.join(", ")
                        ),
                    );
                }
            }
        }
        if let Some(old) = before
            && old.compound.is_none()
            && (unit.compound.is_some() || old.symbol != unit.symbol)
        {
            let users = type_users(&m, &old.symbol);
            if !users.is_empty() {
                return refuse(
                    what,
                    format!(
                        "the symbol {} is used by the attendance/production types {}",
                        old.symbol,
                        users.join(", ")
                    ),
                );
            }
        }
        let key = format!("{UNIT_PREFIX}{}", unit.id.0);
        let value = to_json(&key, unit)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The id the next employee group takes: one more than the largest recorded, 1 with none.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn next_employee_group_id(&self) -> Result<Outcome<EmployeeGroupId>, ApiError> {
        let m = self.payroll_masters()?;
        Ok(
            next_id(m.groups.keys().next_back().map(|i| i.0), "employee group")
                .map(EmployeeGroupId),
        )
    }

    /// The id the next employee takes: one more than the largest recorded, 1 with none.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn next_employee_id(&self) -> Result<Outcome<EmployeeId>, ApiError> {
        let m = self.payroll_masters()?;
        Ok(next_id(m.employees.keys().next_back().map(|i| i.0), "employee").map(EmployeeId))
    }

    /// The id the next attendance or production type takes: one more than the largest
    /// recorded, 1 with none.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn next_attendance_type_id(&self) -> Result<Outcome<AttendanceTypeId>, ApiError> {
        let m = self.payroll_masters()?;
        Ok(next_id(
            m.attendance_types.keys().next_back().map(|i| i.0),
            "attendance/production type",
        )
        .map(AttendanceTypeId))
    }

    /// The id the next unit of work takes: one more than the largest recorded, 1 with none.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub fn next_payroll_unit_id(&self) -> Result<Outcome<PayrollUnitId>, ApiError> {
        let m = self.payroll_masters()?;
        Ok(next_id(m.units.keys().next_back().map(|i| i.0), "unit (work)").map(PayrollUnitId))
    }

    /// Makes a ledger a pay head, or alters its payroll settings. The ledger must exist; the
    /// attendance types and pay heads it refers to must exist.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn put_pay_head(&mut self, head: &PayHead) -> Result<Outcome<()>, ApiError> {
        if head.statutory.is_some()
            && let Outcome::Unsupported(u) = self.payroll_gate("Pay head", Needs::Statutory)?
        {
            return Ok(Outcome::Unsupported(u));
        }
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
        if let Outcome::Unsupported(u) = self.pay_head_references(head)? {
            return Ok(Outcome::Unsupported(u));
        }
        let key = format!("{PAY_HEAD_PREFIX}{}", head.ledger.0);
        let value = to_json(&key, head)?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Refuses changing what a pay head is while posted payroll vouchers hold it: the reports, the
    /// year's tax and the certificates read a posted amount by its type, its statutory pay type,
    /// its effect on net salary and, for an earning, whether it is taxed (round s111).
    fn posted_meaning(&self, m: &PayrollMasters, head: &PayHead) -> Result<Outcome<()>, ApiError> {
        if m.pay_heads.get(&head.ledger).is_none_or(|old| {
            (old.kind, old.statutory, old.affects_net, old.taxed())
                == (head.kind, head.statutory, head.affects_net, head.taxed())
        }) {
            return Ok(Outcome::Value(()));
        }
        let posted = match self.payroll_vouchers()? {
            Outcome::Value(posted) => posted,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let used: Vec<String> = posted
            .iter()
            .filter(|p| {
                let mut lines = p.record.workings.iter().flat_map(|w| &w.lines);
                lines.any(|l| l.pay_head == head.ledger)
            })
            .map(|p| p.number.clone().unwrap_or_else(|| p.voucher.0.to_string()))
            .collect();
        if used.is_empty() {
            return Ok(Outcome::Value(()));
        }
        refuse(
            "Pay head",
            format!(
                "its type, statutory pay type, effect on net salary and whether it is taxed cannot change while posted payroll vouchers hold it ({}); create another pay head",
                used.join(", ")
            ),
        )
    }

    /// The checks of a pay head that need the other payroll masters: the attendance, production
    /// and calendar types it is worked on exist and are of the right kind, a user-defined month
    /// has days, and a formula adds at least one other recorded pay head. `Value(())` when they
    /// pass.
    ///
    /// # Errors
    /// As [`Api::payroll_masters`].
    pub(super) fn pay_head_references(&self, head: &PayHead) -> Result<Outcome<()>, ApiError> {
        let what = "Pay head";
        let m = self.payroll_masters()?;
        if let Outcome::Unsupported(u) = self.posted_meaning(&m, head)? {
            return Ok(Outcome::Unsupported(u));
        }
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
                if let PerDayBasis::UserDefined { days } = per_day
                    && *days > 31
                {
                    return refuse(what, "a month has at most 31 days");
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
        Ok(Outcome::Value(()))
    }

    /// Saves salary details effective from a date (replacing a revision with the same date; a
    /// new date adds a revision). The owner and every pay head must exist; flat-rate,
    /// on-attendance and on-production heads need a rate and the others take none
    /// ([`Calculation::takes_rate`]).
    ///
    /// The lines are worked in their order, so the order is checked too:
    /// * a formula's pay heads, and a PF Account pay head for one worked on the PF gross, are
    ///   listed before it (the engine works only what comes earlier);
    /// * a pay head "As Computed Value" on the current earnings total comes before the
    ///   deduction and contribution pay heads, and the ESI contribution after every earning and
    ///   employee deduction
    ///   (<https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>,
    ///   read 2026-11-30, prerequisites 5 and 6). Pay heads themselves worked on the current
    ///   earnings total may follow one another in any order.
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
        let mut heads = Vec::new();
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
            match (head.calculation.takes_rate(), line.rate) {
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
            heads.push(head);
        }
        let names = self.ledger_names()?;
        if let Some((head, why)) = heads.iter().find_map(|h| Some((h, never_posted(h)?))) {
            return refuse(what, format!("{} {why}", ledger_name(&names, head.ledger)));
        }
        if let Some(reason) = order_refusal(&heads, &|id| ledger_name(&names, id)) {
            return refuse(what, reason);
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

    /// Deletes one revision of an owner's salary details: the help's "You can add, delete, or
    /// modify pay head components or values"
    /// (<https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>,
    /// read 2026-11-30). A posted payroll voucher does not record which revision it was worked
    /// from, so a revision is refused while a posted voucher pays an employee it covers (the
    /// employee, or one in the group or its sub-groups) for a month ending on or after its
    /// Effective From. Deleting the last revision removes the owner's salary details.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::BadSetting`] for a
    /// master or voucher this build cannot read.
    pub fn delete_salary_details(
        &mut self,
        owner: SalaryOwner,
        from: ledgerly_core::Date,
    ) -> Result<Outcome<()>, ApiError> {
        let m = self.payroll_masters()?;
        let what = "Salary details";
        let name = owner_name(&m, owner);
        if !m.salary.iter().any(|d| d.owner == owner && d.from == from) {
            return refuse(what, format!("{name} has no salary details from {from}"));
        }
        let uses = self.revision_uses(&m, owner, Some(from))?;
        if !uses.is_empty() {
            return refuse(
                what,
                format!("{name} from {from} is in use: {}", uses.join("; ")),
            );
        }
        let key = salary_key(owner);
        let rest: Vec<SalaryDetails> = m
            .salary
            .into_iter()
            .filter(|d| d.owner == owner && d.from != from)
            .collect();
        // An empty value removes the setting.
        let value = if rest.is_empty() {
            String::new()
        } else {
            to_json(&key, &rest)?
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The ledger names, by id; none when the books cannot be read.
    fn ledger_names(&self) -> Result<BTreeMap<LedgerId, String>, ApiError> {
        Ok(match self.books()? {
            Outcome::Value(b) => b
                .masters
                .ledgers
                .iter()
                .map(|(id, l)| (*id, l.name.clone()))
                .collect(),
            Outcome::Unsupported(_) => BTreeMap::new(),
        })
    }

    /// The posted payroll vouchers that may have used `owner`'s salary details: those paying an
    /// employee it covers for a month ending on or after `from` (any month for `None`, every
    /// revision).
    fn revision_uses(
        &self,
        m: &PayrollMasters,
        owner: SalaryOwner,
        from: Option<ledgerly_core::Date>,
    ) -> Result<Vec<String>, ApiError> {
        let covers = |employee: EmployeeId| match owner {
            SalaryOwner::Employee(e) => e == employee,
            SalaryOwner::Group(g) => m
                .employees
                .get(&employee)
                .is_some_and(|e| super::vouchers::in_group(e, &m.groups, Some(g))),
        };
        let mut uses = Vec::new();
        match self.payroll_vouchers()? {
            Outcome::Value(posted) => push_names(
                &mut uses,
                "payroll vouchers",
                posted
                    .iter()
                    .filter(|p| {
                        p.record
                            .workings
                            .iter()
                            .any(|w| from.is_none_or(|f| w.to >= f) && covers(w.employee))
                    })
                    .map(|p| p.number.clone().unwrap_or_else(|| p.voucher.0.to_string())),
            ),
            // Without the books it cannot be told whether a payroll voucher used the revision.
            Outcome::Unsupported(u) => {
                uses.push(format!("the payroll vouchers cannot be read: {}", u.reason));
            }
        }
        Ok(uses)
    }

    /// Removes a payroll master by its setting key (for example `payroll.employee.3`). A master
    /// the books still use is not removed, and the refusal says what uses it: a group with
    /// employees, sub-groups or salary details; an attendance or production type used by a pay
    /// head, a sub-type or an attendance voucher; a unit of work a type counts in or a compound
    /// unit is made of; an employee with salary details, attendance or payroll vouchers; a pay
    /// head listed in salary details, in another pay head's formula or in a posted payroll
    /// voucher. For a pay head this removes its payroll settings only and the ledger stays;
    /// [`Api::delete_pay_head`] deletes both.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::BadSetting`] for a
    /// master or voucher this build cannot read.
    pub fn remove_payroll_master(&mut self, key: &str) -> Result<Outcome<()>, ApiError> {
        if !key.starts_with("payroll.") || key == CONFIG_KEY {
            return refuse("Payroll master", format!("{key} is not a payroll master"));
        }
        if let Some((what, name, uses)) = self.uses_of(key)?
            && !uses.is_empty()
        {
            return refuse(what, format!("{name} is in use: {}", uses.join("; ")));
        }
        self.change_setting(key, "")?;
        Ok(Outcome::Value(()))
    }

    /// What uses the master under `key`: its kind, its name and one line per kind of use.
    /// `None` for a key naming no master.
    fn uses_of(&self, key: &str) -> Result<Option<Uses>, ApiError> {
        let m = self.payroll_masters()?;
        let id = |prefix: &str| key.strip_prefix(prefix).and_then(|r| r.parse::<u64>().ok());
        let found = if let Some(g) = id(GROUP_PREFIX) {
            Self::group_uses(&m, EmployeeGroupId(g))
        } else if let Some(t) = id(ATTENDANCE_TYPE_PREFIX) {
            self.type_uses(&m, AttendanceTypeId(t))?
        } else if let Some(u) = id(UNIT_PREFIX) {
            unit_uses(&m, PayrollUnitId(u))
        } else if let Some(e) = id(EMPLOYEE_PREFIX) {
            self.employee_uses(&m, EmployeeId(e))?
        } else if let Some(h) = id(PAY_HEAD_PREFIX) {
            self.pay_head_uses(&m, LedgerId(h))?
        } else if let Some(owner) = salary_owner_of(key) {
            if m.salary.iter().any(|d| d.owner == owner) {
                let uses = self.revision_uses(&m, owner, None)?;
                Some(("Salary details", owner_name(&m, owner), uses))
            } else {
                None
            }
        } else {
            None
        };
        Ok(found)
    }

    fn group_uses(m: &PayrollMasters, id: EmployeeGroupId) -> Option<Uses> {
        let group = m.groups.get(&id)?;
        let mut uses = Vec::new();
        push_names(
            &mut uses,
            "employees",
            m.employees
                .values()
                .filter(|e| e.group == Some(id))
                .map(|e| e.name.clone()),
        );
        push_names(
            &mut uses,
            "sub-groups",
            m.groups
                .values()
                .filter(|g| g.under == Some(id))
                .map(|g| g.name.clone()),
        );
        if m.salary.iter().any(|d| d.owner == SalaryOwner::Group(id)) {
            uses.push("salary details".to_owned());
        }
        Some(("Employee group", group.name.clone(), uses))
    }

    fn type_uses(
        &self,
        m: &PayrollMasters,
        id: AttendanceTypeId,
    ) -> Result<Option<Uses>, ApiError> {
        let Some(ty) = m.attendance_types.get(&id) else {
            return Ok(None);
        };
        let books = match self.books()? {
            Outcome::Value(b) => Some(b),
            Outcome::Unsupported(_) => None,
        };
        let ledger_name = |l: LedgerId| {
            books
                .as_ref()
                .and_then(|b| b.masters.ledgers.get(&l))
                .map_or_else(|| format!("ledger {}", l.0), |x| x.name.clone())
        };
        let mut uses = Vec::new();
        push_names(
            &mut uses,
            "pay heads",
            m.pay_heads
                .values()
                .filter(|h| calculation_uses(&h.calculation, id))
                .map(|h| ledger_name(h.ledger)),
        );
        push_names(
            &mut uses,
            "sub-types",
            m.attendance_types
                .values()
                .filter(|t| t.under == Some(id))
                .map(|t| t.name.clone()),
        );
        push_names(
            &mut uses,
            "attendance vouchers",
            self.attendance_vouchers()?
                .iter()
                .filter(|v| v.entries.iter().any(|e| e.attendance_type == id))
                .map(|v| v.number.to_string()),
        );
        Ok(Some(("Attendance/Production type", ty.name.clone(), uses)))
    }

    /// What uses the pay head `id`: salary details that list it, another pay head's formula
    /// that adds or subtracts it, and posted payroll vouchers that worked it.
    pub(super) fn pay_head_uses(
        &self,
        m: &PayrollMasters,
        id: LedgerId,
    ) -> Result<Option<Uses>, ApiError> {
        if !m.pay_heads.contains_key(&id) {
            return Ok(None);
        }
        let books = match self.books()? {
            Outcome::Value(b) => Some(b),
            Outcome::Unsupported(_) => None,
        };
        let ledger_name = |l: LedgerId| {
            books
                .as_ref()
                .and_then(|b| b.masters.ledgers.get(&l))
                .map_or_else(|| format!("ledger {}", l.0), |x| x.name.clone())
        };
        let mut uses = Vec::new();
        let mut owners: Vec<String> = Vec::new();
        // Groups first, then employees: the order of the masters screen's tabs.
        let using = m
            .salary
            .iter()
            .filter(|d| d.lines.iter().any(|l| l.pay_head == id));
        let (groups, employees): (Vec<_>, Vec<_>) =
            using.partition(|d| matches!(d.owner, SalaryOwner::Group(_)));
        for d in groups.into_iter().chain(employees) {
            let owner = match d.owner {
                SalaryOwner::Employee(e) => m
                    .employees
                    .get(&e)
                    .map_or_else(|| format!("employee {}", e.0), |x| x.name.clone()),
                SalaryOwner::Group(g) => m
                    .groups
                    .get(&g)
                    .map_or_else(|| format!("group {}", g.0), |x| x.name.clone()),
            };
            if !owners.contains(&owner) {
                owners.push(owner);
            }
        }
        push_names(&mut uses, "salary details of", owners.into_iter());
        push_names(
            &mut uses,
            "the formulas of",
            m.pay_heads
                .values()
                .filter(|h| h.ledger != id && formula_uses(&h.calculation, id))
                .map(|h| ledger_name(h.ledger)),
        );
        match self.payroll_vouchers()? {
            Outcome::Value(posted) => push_names(
                &mut uses,
                "payroll vouchers",
                posted
                    .iter()
                    .filter(|p| {
                        p.record
                            .workings
                            .iter()
                            .any(|w| w.lines.iter().any(|l| l.pay_head == id))
                    })
                    .map(|p| p.number.clone().unwrap_or_else(|| p.voucher.0.to_string())),
            ),
            // Without the books it cannot be told whether a payroll voucher worked the head.
            Outcome::Unsupported(u) => {
                uses.push(format!("the payroll vouchers cannot be read: {}", u.reason));
            }
        }
        Ok(Some(("Pay head", ledger_name(id), uses)))
    }

    fn employee_uses(&self, m: &PayrollMasters, id: EmployeeId) -> Result<Option<Uses>, ApiError> {
        let Some(employee) = m.employees.get(&id) else {
            return Ok(None);
        };
        let mut uses = Vec::new();
        if m.salary
            .iter()
            .any(|d| d.owner == SalaryOwner::Employee(id))
        {
            uses.push("salary details".to_owned());
        }
        push_names(
            &mut uses,
            "attendance vouchers",
            self.attendance_vouchers()?
                .iter()
                .filter(|v| v.entries.iter().any(|e| e.employee == id))
                .map(|v| v.number.to_string()),
        );
        match self.payroll_vouchers()? {
            Outcome::Value(posted) => push_names(
                &mut uses,
                "payroll vouchers",
                posted
                    .iter()
                    .filter(|p| p.record.workings.iter().any(|w| w.employee == id))
                    .map(|p| p.number.clone().unwrap_or_else(|| p.voucher.0.to_string())),
            ),
            // Without the books it cannot be told whether a payroll voucher pays the employee.
            Outcome::Unsupported(u) => {
                uses.push(format!("the payroll vouchers cannot be read: {}", u.reason));
            }
        }
        Ok(Some(("Employee", employee.name.clone(), uses)))
    }
}

/// What uses a master: its kind, its name and one line per kind of use.
pub(super) type Uses = (&'static str, String, Vec<String>);

/// Whether `group` can be stored beside the masters `m`: a name, unique in any case, and a
/// parent that exists without making a loop.
pub(super) fn group_check(m: &PayrollMasters, group: &EmployeeGroup) -> Outcome<()> {
    let what = "Employee group";
    if group.name.trim().is_empty() {
        return Outcome::unsupported(what, "enter a name");
    }
    if m.groups
        .values()
        .any(|g| g.id != group.id && g.name.eq_ignore_ascii_case(group.name.trim()))
    {
        return Outcome::unsupported(what, format!("a group named {} exists", group.name.trim()));
    }
    let mut parent = group.under;
    let mut seen = BTreeSet::from([group.id]);
    while let Some(p) = parent {
        if !seen.insert(p) {
            return Outcome::unsupported(what, "a group cannot be under itself");
        }
        let Some(found) = m.groups.get(&p) else {
            return Outcome::unsupported(
                what,
                format!("there is no employee group with id {}", p.0),
            );
        };
        parent = found.under;
    }
    Outcome::Value(())
}

/// Whether `employee`, already through `check_employee`, can be stored beside the masters `m`:
/// its group exists, its name is unique in any case, and nobody employed at the same time holds
/// its PF or ESI number.
pub(super) fn employee_check(m: &PayrollMasters, employee: &Employee) -> Outcome<()> {
    let what = "Employee";
    if let Some(g) = employee.group
        && !m.groups.contains_key(&g)
    {
        return Outcome::unsupported(what, format!("there is no employee group with id {}", g.0));
    }
    if m.employees
        .values()
        .any(|e| e.id != employee.id && e.name.eq_ignore_ascii_case(employee.name.trim()))
    {
        return Outcome::unsupported(
            what,
            format!("an employee named {} exists", employee.name.trim()),
        );
    }
    // One who left before the other joined may be the same person, employed again.
    let together = |e: &Employee| {
        e.resigned.is_none_or(|r| r >= employee.joined)
            && employee.resigned.is_none_or(|r| r >= e.joined)
    };
    for (label, number, of) in [
        (
            "PF number",
            employee.pf.pf_number.trim(),
            (|e: &Employee| e.pf.pf_number.trim()) as fn(&Employee) -> &str,
        ),
        ("ESI number", employee.esi.esi_number.trim(), |e| {
            e.esi.esi_number.trim()
        }),
    ] {
        if !number.is_empty()
            && let Some(other) = m
                .employees
                .values()
                .find(|e| e.id != employee.id && together(e) && of(e).eq_ignore_ascii_case(number))
        {
            return Outcome::unsupported(
                what,
                format!("{} already has the {label} {number}", other.name),
            );
        }
    }
    Outcome::Value(())
}

/// One more than `largest`, 1 when there is none; refused when no id is left.
pub(super) fn next_id(largest: Option<u64>, what: &str) -> Outcome<u64> {
    match largest {
        None => Outcome::Value(1),
        Some(last) => match last.checked_add(1) {
            Some(next) => Outcome::Value(next),
            None => Outcome::unsupported(
                format!("{what} id"),
                format!("the company file has no free {what} id left"),
            ),
        },
    }
}

/// The owner whose salary details `key` holds.
fn salary_owner_of(key: &str) -> Option<SalaryOwner> {
    let rest = key.strip_prefix(SALARY_PREFIX)?;
    if let Some(e) = rest.strip_prefix("employee.") {
        e.parse().ok().map(|e| SalaryOwner::Employee(EmployeeId(e)))
    } else {
        let g = rest.strip_prefix("group.")?;
        g.parse()
            .ok()
            .map(|g| SalaryOwner::Group(EmployeeGroupId(g)))
    }
}

/// The name of a salary details owner.
fn owner_name(m: &PayrollMasters, owner: SalaryOwner) -> String {
    match owner {
        SalaryOwner::Employee(e) => m
            .employees
            .get(&e)
            .map_or_else(|| format!("employee {}", e.0), |x| x.name.clone()),
        SalaryOwner::Group(g) => m
            .groups
            .get(&g)
            .map_or_else(|| format!("group {}", g.0), |x| x.name.clone()),
    }
}

/// A ledger's name, or "ledger <id>" when the books do not name it.
fn ledger_name(names: &BTreeMap<LedgerId, String>, id: LedgerId) -> String {
    names
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("ledger {}", id.0))
}

/// Why no payroll voucher would hold a pay head: its amount would be left out unseen.
fn never_posted(head: &PayHead) -> Option<&'static str> {
    match (head.kind, head.statutory) {
        (PayHeadType::Gratuity, _) => Some(
            "is a gratuity pay head: the gratuity calculation is not built, and no payroll voucher would hold it; provide for gratuity with a journal",
        ),
        (PayHeadType::EmployerStatutoryContributions | PayHeadType::EmployerOtherCharges, None) => {
            Some(
                "is the employer's and has no statutory pay type: no payroll voucher would hold it; enter it with a journal",
            )
        }
        (
            PayHeadType::Earnings
            | PayHeadType::Reimbursements
            | PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions
            | PayHeadType::EmployerStatutoryContributions
            | PayHeadType::EmployerOtherCharges
            | PayHeadType::NotApplicable,
            _,
        ) => None,
    }
}

/// What a salary details line's pay head is worked on, if it is computed or statutory.
fn compute_of(head: &PayHead) -> Option<&ComputeOn> {
    match &head.calculation {
        Calculation::Computed { compute, .. } | Calculation::Statutory { compute } => Some(compute),
        Calculation::FlatRate
        | Calculation::OnAttendance { .. }
        | Calculation::OnProduction { .. }
        | Calculation::UserDefined
        | Calculation::IncomeTaxSlab => None,
    }
}

/// Whether the pay head is worked on the current earnings total.
fn on_earnings_total(head: &PayHead) -> bool {
    matches!(compute_of(head), Some(ComputeOn::CurrentEarningsTotal))
}

/// Whether the pay head is a deduction or a contribution (the help's step 5).
fn deducts_or_contributes(kind: PayHeadType) -> bool {
    match kind {
        PayHeadType::Deductions
        | PayHeadType::EmployeeStatutoryDeductions
        | PayHeadType::EmployerStatutoryContributions => true,
        PayHeadType::Earnings
        | PayHeadType::Reimbursements
        | PayHeadType::LoansAndAdvances
        | PayHeadType::EmployerOtherCharges
        | PayHeadType::Gratuity
        | PayHeadType::NotApplicable => false,
    }
}

/// Whether the pay head is an earning or an employee deduction (the help's step 6).
fn earning_or_employee_deduction(kind: PayHeadType) -> bool {
    match kind {
        PayHeadType::Earnings
        | PayHeadType::Deductions
        | PayHeadType::EmployeeStatutoryDeductions => true,
        PayHeadType::Reimbursements
        | PayHeadType::LoansAndAdvances
        | PayHeadType::EmployerStatutoryContributions
        | PayHeadType::EmployerOtherCharges
        | PayHeadType::Gratuity
        | PayHeadType::NotApplicable => false,
    }
}

/// Why the salary details lines (their pay heads, in order) cannot be worked in that order; see
/// [`Api::put_salary_details`].
fn order_refusal(heads: &[&PayHead], name: &dyn Fn(LedgerId) -> String) -> Option<String> {
    for at in 0..heads.len() {
        let (before, rest) = heads.split_at(at);
        let Some((head, after)) = rest.split_first() else {
            break;
        };
        let listed_before = |id: LedgerId| before.iter().any(|h| h.ledger == id);
        match compute_of(head) {
            Some(ComputeOn::Formula { add, subtract }) => {
                let words = add.iter().map(|id| ("adds", id));
                let words = words.chain(subtract.iter().map(|id| ("subtracts", id)));
                for (verb, id) in words {
                    if !listed_before(*id) {
                        return Some(format!(
                            "{} {verb} {}, which must be listed before it",
                            name(head.ledger),
                            name(*id)
                        ));
                    }
                }
            }
            Some(ComputeOn::PfGross) => {
                let pf_account = before.iter().any(|h| {
                    h.statutory == Some(StatutoryType::PfAccount)
                        && matches!(h.calculation, Calculation::Statutory { .. })
                        && !matches!(compute_of(h), Some(ComputeOn::PfGross))
                });
                if !pf_account {
                    return Some(format!(
                        "{} is worked on the PF gross: list a PF Account pay head worked on another base before it",
                        name(head.ledger)
                    ));
                }
            }
            Some(ComputeOn::CurrentEarningsTotal) | None => {}
        }
        if matches!(
            head.calculation,
            Calculation::Computed {
                compute: ComputeOn::CurrentEarningsTotal,
                ..
            }
        ) && let Some(first) = before
            .iter()
            .find(|h| deducts_or_contributes(h.kind) && !on_earnings_total(h))
        {
            return Some(format!(
                "{} is computed on the current earnings total and must come before the deduction and contribution pay heads; move it above {}",
                name(head.ledger),
                name(first.ledger)
            ));
        }
        if head.kind == PayHeadType::EmployerStatutoryContributions
            && head.statutory == Some(StatutoryType::EmployeeStateInsurance)
            && let Some(last) = after
                .iter()
                .rev()
                .find(|h| earning_or_employee_deduction(h.kind))
        {
            return Some(format!(
                "{} is an ESI contribution and must come after every earning and employee deduction; move it below {}",
                name(head.ledger),
                name(last.ledger)
            ));
        }
    }
    None
}

/// Adds "`label` a, b" to `uses` when `names` is not empty.
fn push_names(uses: &mut Vec<String>, label: &str, names: impl Iterator<Item = String>) {
    let names: Vec<String> = names.collect();
    if !names.is_empty() {
        uses.push(format!("{label} {}", names.join(", ")));
    }
}

/// Whether a pay head's calculation refers to the attendance or production type `id`.
fn calculation_uses(calculation: &Calculation, id: AttendanceTypeId) -> bool {
    match calculation {
        Calculation::OnAttendance {
            attendance,
            per_day,
            ..
        } => {
            *attendance == id
                || match per_day {
                    PerDayBasis::UserDefinedCalendar { calendar } => *calendar == id,
                    PerDayBasis::CalendarPeriod | PerDayBasis::UserDefined { .. } => false,
                }
        }
        Calculation::OnProduction { production } => *production == id,
        Calculation::FlatRate
        | Calculation::UserDefined
        | Calculation::Computed { .. }
        | Calculation::Statutory { .. }
        | Calculation::IncomeTaxSlab => false,
    }
}

/// Whether a pay head's calculation adds or subtracts the pay head `id` in its formula.
fn formula_uses(calculation: &Calculation, id: LedgerId) -> bool {
    match calculation {
        Calculation::Computed { compute, .. } | Calculation::Statutory { compute } => match compute
        {
            ComputeOn::Formula { add, subtract } => add.contains(&id) || subtract.contains(&id),
            ComputeOn::CurrentEarningsTotal | ComputeOn::PfGross => false,
        },
        Calculation::FlatRate
        | Calculation::UserDefined
        | Calculation::OnAttendance { .. }
        | Calculation::OnProduction { .. }
        | Calculation::IncomeTaxSlab => false,
    }
}

/// The names of the production types that count in the unit with `symbol`.
fn type_users(m: &PayrollMasters, symbol: &str) -> Vec<String> {
    m.attendance_types
        .values()
        .filter(|t| t.kind == AttendanceKind::Production && t.unit == symbol)
        .map(|t| t.name.clone())
        .collect()
}

/// The ids of the compound units made of the unit `id`.
fn compound_users(m: &PayrollMasters, id: PayrollUnitId) -> Vec<String> {
    m.units
        .values()
        .filter(|u| {
            u.compound
                .as_ref()
                .is_some_and(|c| c.first == id || c.second == id)
        })
        .map(|u| u.id.0.to_string())
        .collect()
}

fn unit_uses(m: &PayrollMasters, id: PayrollUnitId) -> Option<Uses> {
    let unit = m.units.get(&id)?;
    let mut uses = Vec::new();
    let name = match &unit.compound {
        None => {
            push_names(
                &mut uses,
                "attendance/production types",
                type_users(m, &unit.symbol).into_iter(),
            );
            unit.symbol.clone()
        }
        Some(_) => format!("compound unit {}", id.0),
    };
    push_names(
        &mut uses,
        "compound units",
        compound_users(m, id).into_iter(),
    );
    Some(("Unit (work)", name, uses))
}
