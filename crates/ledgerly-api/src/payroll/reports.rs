//! Payroll reports over the posted payroll vouchers: the pay slip, the pay sheet, the
//! attendance sheet, the payroll statement, the PF, ESI and professional tax statements, and
//! the income tax data for Form 24Q (Form 138 under the 2025 Act) and Form 16 (Form 130).
//!
//! The reports follow the product's payroll report help (help.tallysolutions.com: Single Pay
//! Slip, Pay Sheet, Payroll Statement, Attendance Sheet, Monthly Statement - PF, Monthly
//! Statement - ESI, Professional Tax Statement; read 2026-11-30). Every figure is a payroll
//! voucher's working ([`super::vouchers::PayrollRecord`]) added up, or the income tax engine's
//! ([`ledgerly_payroll::income_tax`]); nothing is worked again here.
//!
//! Not built: employee categories, the VPF column of the PF statement (Ledgerly has no
//! voluntary PF pay type), the ESI statement's "Fixed Wages" column (the help does not define
//! which pay heads it holds), and the challan columns of Form 24Q (Ledgerly does not record TDS
//! challans for salary).

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise};
use ledgerly_payroll::PayWorking;
use ledgerly_payroll::income_tax::{NpsInput, TAX_YEAR, TaxInput, TaxWorking, monthly_tds_with};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceTypeId, Employee, EmployeeGroupId, EmployeeId, PayHeadType,
    StatutoryType, TaxRegime,
};
use ledgerly_payroll::statutory::employer_nps;
use ledgerly_payroll::tax_claims::{Relief, RentMonth, rent_exempt};
use ledgerly_payroll::{PayrollError, Process};
use serde::Serialize;

use super::masters::{Needs, PayrollMasters};
use super::vouchers::{PostedPayroll, in_group, tax_year_start};
use crate::error::ApiError;
use crate::facade::Api;

pub(crate) fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    a.checked_add(b)
        .map_err(|e| ApiError::from(PayrollError::from(e)))
}

fn add_days(a: Decimal, b: Decimal) -> Result<Decimal, ApiError> {
    a.checked_add(b)
        .ok_or(ApiError::Payroll(PayrollError::Money(
            ledgerly_core::MoneyError::Overflow,
        )))
}

/// The workings of `process` vouchers whose month lies within `from` to `to`.
fn workings(
    posted: &[PostedPayroll],
    process: Process,
    from: Date,
    to: Date,
) -> impl Iterator<Item = &PayWorking> {
    posted
        .iter()
        .filter(move |p| p.record.process == process && p.record.from >= from && p.record.to <= to)
        .flat_map(|p| p.record.workings.iter())
}

/// The paid days in a working: its attendance of the "Attendance / Leave with Pay" types.
fn worked_days(m: &PayrollMasters, w: &PayWorking) -> Result<Decimal, ApiError> {
    let mut days = Decimal::ZERO;
    for (ty, value) in &w.attendance {
        let paid = match m.attendance_types.get(ty).map(|t| t.kind) {
            Some(AttendanceKind::AttendanceWithPay) => true,
            Some(
                AttendanceKind::LeaveWithoutPay
                | AttendanceKind::Production
                | AttendanceKind::UserDefinedCalendar,
            )
            | None => false,
        };
        if paid {
            days = add_days(days, *value)?;
        }
    }
    Ok(days)
}

fn employees_in(
    m: &PayrollMasters,
    group: Option<EmployeeGroupId>,
) -> impl Iterator<Item = &Employee> {
    m.employees
        .values()
        .filter(move |e| in_group(e, &m.groups, group))
}

/// One pay head on a pay slip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SlipLine {
    /// The pay head.
    pub pay_head: LedgerId,
    /// Earning, reimbursement or deduction.
    pub kind: PayHeadType,
    /// The amount for the period.
    pub amount: Paise,
    /// The amount from the start of the tax year to the end of the period.
    pub year_to_date: Paise,
}

/// A pay slip: one employee's salary for a period, with the year to date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaySlip {
    /// The employee.
    pub employee: EmployeeId,
    /// First day of the period.
    pub from: Date,
    /// Last day of the period.
    pub to: Date,
    /// Attendance and production for the period, by type.
    pub attendance: BTreeMap<AttendanceTypeId, Decimal>,
    /// Attendance and production from the start of the tax year.
    pub attendance_year_to_date: BTreeMap<AttendanceTypeId, Decimal>,
    /// The pay heads that affect net salary, in the order of the salary details, then those paid
    /// only earlier in the year (with a nil amount).
    pub lines: Vec<SlipLine>,
    /// Earnings and reimbursements.
    pub earnings: Paise,
    /// Deductions.
    pub deductions: Paise,
    /// Net salary.
    pub net: Paise,
}

/// One employee's row on the pay sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaySheetRow {
    /// The employee.
    pub employee: EmployeeId,
    /// The amount of each of the sheet's pay heads, in [`PaySheet::pay_heads`] order (`None`
    /// where the employee's salary has no such head).
    pub amounts: Vec<Option<Paise>>,
    /// Earnings and reimbursements.
    pub earnings: Paise,
    /// Deductions.
    pub deductions: Paise,
    /// Net salary.
    pub net: Paise,
}

/// The pay sheet: employees by pay heads for a period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaySheet {
    /// The columns: earnings and reimbursements, then deductions, each in the order first met.
    pub pay_heads: Vec<LedgerId>,
    /// One row per employee whose salary was processed.
    pub rows: Vec<PaySheetRow>,
    /// The column totals.
    pub totals: Vec<Paise>,
    /// Total earnings.
    pub earnings: Paise,
    /// Total deductions.
    pub deductions: Paise,
    /// Total net salary.
    pub net: Paise,
}

/// The attendance sheet: employees by attendance and production types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttendanceSheet {
    /// The columns.
    pub types: Vec<AttendanceTypeId>,
    /// Each employee with attendance in the period, with a value per column.
    pub rows: Vec<(EmployeeId, Vec<Decimal>)>,
    /// The column totals.
    pub totals: Vec<Decimal>,
}

/// One employee's amount of a pay head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatementRow {
    /// The employee.
    pub employee: EmployeeId,
    /// The amount for the period.
    pub amount: Paise,
}

/// The payroll statement of one pay head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PayrollStatement {
    /// The pay head.
    pub pay_head: LedgerId,
    /// Each employee with an amount.
    pub rows: Vec<StatementRow>,
    /// The total.
    pub total: Paise,
}

/// One employee on the PF monthly statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PfRow {
    /// The employee.
    pub employee: EmployeeId,
    /// Employee number.
    pub number: String,
    /// PF account number.
    pub pf_number: String,
    /// Paid days.
    pub worked_days: Decimal,
    /// The PF wages.
    pub earned_wages: Paise,
    /// The employee's contribution.
    pub employee_share: Paise,
    /// The employer's EPS share; `None` until the PF contribution is posted.
    pub eps: Option<Paise>,
    /// The employer's EPF share; `None` until the PF contribution is posted.
    pub epf: Option<Paise>,
}

/// One employee on the ESI monthly statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EsiRow {
    /// The employee.
    pub employee: EmployeeId,
    /// Employee number.
    pub number: String,
    /// ESI number.
    pub esi_number: String,
    /// Paid days.
    pub worked_days: Decimal,
    /// The ESI wages.
    pub earned_wages: Paise,
    /// The employee's contribution.
    pub employee_share: Paise,
    /// The employer's contribution; `None` until the ESI contribution is posted.
    pub employer_share: Option<Paise>,
}

/// One employee on the professional tax statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PtRow {
    /// The employee.
    pub employee: EmployeeId,
    /// Employee number.
    pub number: String,
    /// Paid days.
    pub worked_days: Decimal,
    /// The wages the tax was worked on.
    pub gross_wages: Paise,
    /// The tax.
    pub value: Paise,
}

/// One salary payment in a Form 24Q quarter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TdsRow {
    /// The employee.
    pub employee: EmployeeId,
    /// PAN.
    pub pan: String,
    /// The payroll voucher's date (the date of payment or credit).
    pub date: Date,
    /// Taxable salary paid or credited.
    pub amount_paid: Paise,
    /// Income tax deducted.
    pub tax_deducted: Paise,
}

/// Form 16 (Form 130 under the 2025 Act) data for one employee and the tax year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Form16 {
    /// The employee.
    pub employee: EmployeeId,
    /// Part A: per quarter (1 to 4), taxable salary paid and tax deducted.
    pub quarters: Vec<(u8, Paise, Paise)>,
    /// Part B: the year's tax on the salary paid, from the income tax engine.
    pub computation: TaxWorking,
    /// Tax deducted in the year (here and by earlier employers).
    pub deducted: Paise,
}

fn salary_heads_in_order(m: &PayrollMasters, ws: &[&PayWorking]) -> (Vec<LedgerId>, Vec<LedgerId>) {
    let (mut plus, mut minus) = (Vec::new(), Vec::new());
    for w in ws {
        for l in w.lines.iter().filter(|l| l.included) {
            let Some(h) = m.pay_heads.get(&l.pay_head).filter(|h| h.affects_net) else {
                continue;
            };
            let list = match h.kind.net_effect() {
                Some(true) => &mut plus,
                Some(false) => &mut minus,
                None => continue,
            };
            if !list.contains(&l.pay_head) {
                list.push(l.pay_head);
            }
        }
    }
    (plus, minus)
}

fn totals_of(ws: &[&PayWorking]) -> Result<(Paise, Paise, Paise), ApiError> {
    let (mut e, mut d, mut n) = (Paise::ZERO, Paise::ZERO, Paise::ZERO);
    for w in ws {
        e = add(add(e, w.earnings)?, w.reimbursements)?;
        d = add(d, w.deductions)?;
        n = add(n, w.net)?;
    }
    Ok((e, d, n))
}

fn head_total(ws: &[&PayWorking], head: LedgerId) -> Result<Option<Paise>, ApiError> {
    let mut total: Option<Paise> = None;
    for w in ws {
        for l in w.lines.iter().filter(|l| l.included && l.pay_head == head) {
            total = Some(add(total.unwrap_or(Paise::ZERO), l.amount)?);
        }
    }
    Ok(total)
}

fn sum_attendance(ws: &[&PayWorking]) -> Result<BTreeMap<AttendanceTypeId, Decimal>, ApiError> {
    let mut out: BTreeMap<AttendanceTypeId, Decimal> = BTreeMap::new();
    for w in ws {
        for (t, v) in &w.attendance {
            let slot = out.entry(*t).or_insert(Decimal::ZERO);
            *slot = add_days(*slot, *v)?;
        }
    }
    Ok(out)
}

/// The statutory pay head lines of `ty` in a working: (base, amount), employee or employer.
fn statutory_line(
    m: &PayrollMasters,
    w: &PayWorking,
    ty: StatutoryType,
    employer: bool,
) -> Option<(Paise, Paise)> {
    w.lines.iter().filter(|l| l.included).find_map(|l| {
        let h = m.pay_heads.get(&l.pay_head)?;
        let is_employer = match h.kind {
            PayHeadType::EmployerStatutoryContributions | PayHeadType::EmployerOtherCharges => true,
            PayHeadType::Earnings
            | PayHeadType::Reimbursements
            | PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions
            | PayHeadType::Gratuity
            | PayHeadType::NotApplicable => false,
        };
        (h.statutory == Some(ty) && is_employer == employer)
            .then(|| (l.base.unwrap_or(Paise::ZERO), l.amount))
    })
}

fn quarter_of(month: Date) -> u8 {
    match u8::from(month.month()) {
        4..=6 => 1,
        7..=9 => 2,
        10..=12 => 3,
        _ => 4,
    }
}

/// Whether the working holds an employer's NPS contribution: it is salary for the tax, and
/// whether the salary paid that the statement and the certificate ask for counts it was not
/// read, so they are refused.
pub(crate) fn holds_employer_nps(m: &PayrollMasters, w: &PayWorking) -> bool {
    w.lines
        .iter()
        .any(|l| !l.amount.is_zero() && m.pay_heads.get(&l.pay_head).is_some_and(employer_nps))
}

/// Why a statement or certificate with such a working is refused.
pub(crate) fn employer_nps_unsettled(name: &str) -> String {
    format!(
        "{name} has an employer NPS contribution, which is salary for income tax; whether the salary paid counts it here is not settled by the texts read"
    )
}

pub(crate) fn taxable_paid(m: &PayrollMasters, w: &PayWorking) -> Result<(Paise, Paise), ApiError> {
    let (mut paid, mut tax) = (Paise::ZERO, Paise::ZERO);
    for l in &w.lines {
        let Some(h) = m.pay_heads.get(&l.pay_head) else {
            continue;
        };
        if h.statutory == Some(StatutoryType::IncomeTax) {
            tax = add(tax, l.amount)?;
        } else if h.statutory.is_none() && h.taxed() {
            paid = add(paid, l.amount)?;
        }
    }
    Ok((paid, tax))
}

impl Api {
    pub(crate) fn payroll_report_data(
        &self,
    ) -> Result<Outcome<(PayrollMasters, Vec<PostedPayroll>)>, ApiError> {
        let posted = match self.payroll_vouchers()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value((self.payroll_masters()?, posted)))
    }

    /// The pay slip of `employee` for `from` to `to` (whole months), from the salary vouchers,
    /// with the year to date from 1 April.
    ///
    /// Unsupported: no salary voucher holds the employee's pay for the period.
    ///
    /// # Errors
    /// As [`Api::payroll_vouchers`]; [`ApiError::Payroll`] on overflow.
    pub fn pay_slip(
        &self,
        employee: EmployeeId,
        from: Date,
        to: Date,
    ) -> Result<Outcome<PaySlip>, ApiError> {
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mine = |a: Date, b: Date| -> Vec<&PayWorking> {
            workings(&posted, Process::Salary, a, b)
                .filter(|w| w.employee == employee)
                .collect()
        };
        let period = mine(from, to);
        if period.is_empty() {
            return Ok(Outcome::unsupported(
                "Pay Slip",
                "no salary voucher holds this employee's pay for the period; process the salary first",
            ));
        }
        let year = mine(tax_year_start(from).unwrap_or(from), to);
        // Then the pay heads of earlier months only, which the year to date counts.
        let shown: Vec<&PayWorking> = period.iter().chain(&year).copied().collect();
        let (plus, minus) = salary_heads_in_order(&m, &shown);
        let mut lines = Vec::new();
        for head in plus.into_iter().chain(minus) {
            let Some(h) = m.pay_heads.get(&head) else {
                continue;
            };
            lines.push(SlipLine {
                pay_head: head,
                kind: h.kind,
                amount: head_total(&period, head)?.unwrap_or(Paise::ZERO),
                year_to_date: head_total(&year, head)?.unwrap_or(Paise::ZERO),
            });
        }
        let (earnings, deductions, net) = totals_of(&period)?;
        Ok(Outcome::Value(PaySlip {
            employee,
            from,
            to,
            attendance: sum_attendance(&period)?,
            attendance_year_to_date: sum_attendance(&year)?,
            lines,
            earnings,
            deductions,
            net,
        }))
    }

    /// The pay sheet for `from` to `to` and an employee group (`None` is every employee).
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn pay_sheet(
        &self,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<PaySheet>, ApiError> {
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let all: Vec<&PayWorking> = workings(&posted, Process::Salary, from, to)
            .filter(|w| {
                m.employees
                    .get(&w.employee)
                    .is_some_and(|e| in_group(e, &m.groups, group))
            })
            .collect();
        let (plus, minus) = salary_heads_in_order(&m, &all);
        let pay_heads: Vec<LedgerId> = plus.into_iter().chain(minus).collect();
        let mut rows = Vec::new();
        for e in employees_in(&m, group) {
            let ws: Vec<&PayWorking> = all.iter().copied().filter(|w| w.employee == e.id).collect();
            if ws.is_empty() {
                continue;
            }
            let mut amounts = Vec::new();
            for h in &pay_heads {
                amounts.push(head_total(&ws, *h)?);
            }
            let (earnings, deductions, net) = totals_of(&ws)?;
            rows.push(PaySheetRow {
                employee: e.id,
                amounts,
                earnings,
                deductions,
                net,
            });
        }
        let mut totals = Vec::new();
        for h in &pay_heads {
            totals.push(head_total(&all, *h)?.unwrap_or(Paise::ZERO));
        }
        let (earnings, deductions, net) = totals_of(&all)?;
        Ok(Outcome::Value(PaySheet {
            pay_heads,
            rows,
            totals,
            earnings,
            deductions,
            net,
        }))
    }

    /// The attendance sheet: each employee's attendance and production from the attendance
    /// vouchers dated `from` to `to`.
    ///
    /// # Errors
    /// As [`Api::attendance_between`].
    pub fn attendance_sheet(
        &self,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<AttendanceSheet, ApiError> {
        let m = self.payroll_masters()?;
        let got = self.attendance_between(from, to)?;
        let types: Vec<AttendanceTypeId> = m.attendance_types.keys().copied().collect();
        let mut totals = vec![Decimal::ZERO; types.len()];
        let mut rows = Vec::new();
        for e in employees_in(&m, group) {
            let Some(values) = got.get(&e.id) else {
                continue;
            };
            let mut row = Vec::new();
            for (t, total) in types.iter().zip(totals.iter_mut()) {
                let v = values.get(t).copied().unwrap_or(Decimal::ZERO);
                *total = add_days(*total, v)?;
                row.push(v);
            }
            rows.push((e.id, row));
        }
        Ok(AttendanceSheet {
            types,
            rows,
            totals,
        })
    }

    /// The payroll statement of one pay head for `from` to `to`: each employee's amount from
    /// the payroll vouchers that hold the head.
    ///
    /// Unsupported: EDLI and admin charges, which are the establishment's (rounded and with
    /// the admin minimum) and not the sum of the employees' shares; see the PF contribution
    /// voucher.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn payroll_statement(
        &self,
        pay_head: LedgerId,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<PayrollStatement>, ApiError> {
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(head) = m.pay_heads.get(&pay_head) else {
            return Ok(Outcome::unsupported(
                "Payroll Statement",
                format!("ledger {} is not a pay head", pay_head.0),
            ));
        };
        if matches!(
            head.statutory,
            Some(StatutoryType::EdliContribution | StatutoryType::AdminCharges)
        ) {
            return Ok(Outcome::unsupported(
                "Payroll Statement",
                "EDLI and admin charges are the establishment's, rounded and with the admin minimum; they are not split by employee",
            ));
        }
        let mut by_employee: BTreeMap<EmployeeId, Paise> = BTreeMap::new();
        for p in posted
            .iter()
            .filter(|p| p.record.from >= from && p.record.to <= to)
        {
            for w in &p.record.workings {
                for l in w
                    .lines
                    .iter()
                    .filter(|l| l.included && l.pay_head == pay_head)
                {
                    let slot = by_employee.entry(w.employee).or_insert(Paise::ZERO);
                    *slot = add(*slot, l.amount)?;
                }
            }
        }
        let mut rows = Vec::new();
        let mut total = Paise::ZERO;
        for e in employees_in(&m, group) {
            if let Some(a) = by_employee.get(&e.id) {
                total = add(total, *a)?;
                rows.push(StatementRow {
                    employee: e.id,
                    amount: *a,
                });
            }
        }
        Ok(Outcome::Value(PayrollStatement {
            pay_head,
            rows,
            total,
        }))
    }
}

/// Months (by first day) of `process` vouchers holding `employee`'s pay within the period.
fn months_with(
    posted: &[PostedPayroll],
    process: Process,
    employee: EmployeeId,
    from: Date,
    to: Date,
) -> Vec<Date> {
    let mut out: Vec<Date> = posted
        .iter()
        .filter(|p| p.record.process == process && p.record.from >= from && p.record.to <= to)
        .filter(|p| p.record.workings.iter().any(|w| w.employee == employee))
        .map(|p| p.record.from)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The employer's `ty` shares from the `process` vouchers, or `None` when a month of the
/// employee's salary has no such voucher.
fn employer_shares(
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    process: Process,
    ty: StatutoryType,
    employee: EmployeeId,
    salary_months: &[Date],
    period: (Date, Date),
) -> Result<Option<Paise>, ApiError> {
    if months_with(posted, process, employee, period.0, period.1) != salary_months {
        return Ok(None);
    }
    let mut total = Paise::ZERO;
    for w in workings(posted, process, period.0, period.1).filter(|w| w.employee == employee) {
        if let Some((_, a)) = statutory_line(m, w, ty, true) {
            total = add(total, a)?;
        }
    }
    Ok(Some(total))
}

/// An employee's salary workings with an employee `ty` line: (paid days, wages, amount).
fn employee_statutory(
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    ty: StatutoryType,
    employee: EmployeeId,
    period: (Date, Date),
) -> Result<Option<(Decimal, Paise, Paise)>, ApiError> {
    let mut found: Option<(Decimal, Paise, Paise)> = None;
    for w in
        workings(posted, Process::Salary, period.0, period.1).filter(|w| w.employee == employee)
    {
        let Some((base, amount)) = statutory_line(m, w, ty, false) else {
            continue;
        };
        let (d, b, a) = found.unwrap_or((Decimal::ZERO, Paise::ZERO, Paise::ZERO));
        found = Some((
            add_days(d, worked_days(m, w)?)?,
            add(b, base)?,
            add(a, amount)?,
        ));
    }
    Ok(found)
}

/// The column totals of the PF monthly statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PfTotals {
    /// PF wages.
    pub earned_wages: Paise,
    /// The employee's share.
    pub employee_share: Paise,
    /// The employer's EPS share; `None` when a row has none.
    pub eps: Option<Paise>,
    /// The employer's EPF share; `None` when a row has none.
    pub epf: Option<Paise>,
}

/// The column totals of the ESI monthly statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EsiTotals {
    /// ESI wages.
    pub earned_wages: Paise,
    /// The employee's share.
    pub employee_share: Paise,
    /// The employer's share; `None` when a row has none.
    pub employer_share: Option<Paise>,
}

/// The column totals of the professional tax statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PtTotals {
    /// Gross wages.
    pub gross_wages: Paise,
    /// Tax.
    pub value: Paise,
}

/// The column totals of a Form 24Q quarter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TdsTotals {
    /// Amount paid.
    pub amount_paid: Paise,
    /// Tax deducted.
    pub tax_deducted: Paise,
}

/// Adds a column of amounts.
fn column(mut amounts: impl Iterator<Item = Paise>) -> Result<Paise, ApiError> {
    amounts.try_fold(Paise::ZERO, add)
}

/// Adds a column in which a row may have no figure: `None` when any row has none.
fn optional_column(
    amounts: impl Iterator<Item = Option<Paise>>,
) -> Result<Option<Paise>, ApiError> {
    let mut total = Paise::ZERO;
    for a in amounts {
        let Some(a) = a else { return Ok(None) };
        total = add(total, a)?;
    }
    Ok(Some(total))
}

/// The totals of the PF monthly statement's rows.
///
/// # Errors
/// [`ApiError::Payroll`] when a total overflows.
pub fn pf_totals(rows: &[PfRow]) -> Result<PfTotals, ApiError> {
    Ok(PfTotals {
        earned_wages: column(rows.iter().map(|r| r.earned_wages))?,
        employee_share: column(rows.iter().map(|r| r.employee_share))?,
        eps: optional_column(rows.iter().map(|r| r.eps))?,
        epf: optional_column(rows.iter().map(|r| r.epf))?,
    })
}

/// The totals of the ESI monthly statement's rows.
///
/// # Errors
/// [`ApiError::Payroll`] when a total overflows.
pub fn esi_totals(rows: &[EsiRow]) -> Result<EsiTotals, ApiError> {
    Ok(EsiTotals {
        earned_wages: column(rows.iter().map(|r| r.earned_wages))?,
        employee_share: column(rows.iter().map(|r| r.employee_share))?,
        employer_share: optional_column(rows.iter().map(|r| r.employer_share))?,
    })
}

/// The totals of the professional tax statement's rows.
///
/// # Errors
/// [`ApiError::Payroll`] when a total overflows.
pub fn pt_totals(rows: &[PtRow]) -> Result<PtTotals, ApiError> {
    Ok(PtTotals {
        gross_wages: column(rows.iter().map(|r| r.gross_wages))?,
        value: column(rows.iter().map(|r| r.value))?,
    })
}

/// The totals of a Form 24Q quarter's rows.
///
/// # Errors
/// [`ApiError::Payroll`] when a total overflows.
pub fn tds_totals(rows: &[TdsRow]) -> Result<TdsTotals, ApiError> {
    Ok(TdsTotals {
        amount_paid: column(rows.iter().map(|r| r.amount_paid))?,
        tax_deducted: column(rows.iter().map(|r| r.tax_deducted))?,
    })
}

/// An employee's salary paid in the tax year.
struct YearPaid {
    /// Per quarter (1 to 4), taxable salary and tax deducted.
    quarters: Vec<(u8, Paise, Paise)>,
    /// Taxable salary.
    salary: Paise,
    /// Tax deducted.
    tax: Paise,
    /// Professional tax deducted.
    pt: Paise,
    /// House rent allowance, month by month.
    rent_months: Vec<RentMonth>,
}

/// The salary and tax of the year's other employers.
fn previous_employers(e: &Employee) -> Result<(Paise, Paise), ApiError> {
    let (mut salary, mut tax) = (Paise::ZERO, Paise::ZERO);
    for p in e
        .previous_employment
        .iter()
        .filter(|p| p.tax_year == TAX_YEAR.0.year())
    {
        salary = add(salary, p.salary)?;
        tax = add(tax, p.tax_deducted)?;
    }
    Ok((salary, tax))
}

/// What the employee claims against the tax of the year, on the year's house rent allowance.
fn claimed(e: &Employee, months: &[RentMonth]) -> Result<Outcome<Relief>, ApiError> {
    let declared = e.tax_claims.declared(TAX_YEAR.0.year());
    let exempt = match e.tax_regime {
        TaxRegime::Section202 => Outcome::Value(Paise::ZERO),
        TaxRegime::Regular => rent_exempt(e, months)?,
    };
    Ok(exempt.map(|rent_exempt| Relief {
        rent_exempt,
        declared: declared.copied().unwrap_or_default(),
    }))
}

/// The salary of the tax year's months, each in the quarter of its voucher date.
fn year_paid(
    m: &PayrollMasters,
    posted: &[PostedPayroll],
    e: &Employee,
) -> Result<Outcome<YearPaid>, ApiError> {
    let what = "Form 16";
    let mut quarters: Vec<(u8, Paise, Paise)> =
        (1..=4).map(|q| (q, Paise::ZERO, Paise::ZERO)).collect();
    let (mut salary, mut tax, mut pt) = (Paise::ZERO, Paise::ZERO, Paise::ZERO);
    let mut rent_months = Vec::new();
    let paid_in_year = posted
        .iter()
        .filter(|p| {
            p.record.process == Process::Salary
                && p.record.from >= TAX_YEAR.0
                && p.record.to <= TAX_YEAR.1
        })
        .flat_map(|p| p.record.workings.iter().map(move |w| (p.date, w)))
        .filter(|(_, w)| w.employee == e.id);
    for (on, w) in paid_in_year {
        if !(TAX_YEAR.0..=TAX_YEAR.1).contains(&on) {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "the salary for {} {} is dated {on}, outside the tax year: its deduction falls in no quarter of the year's certificate",
                    w.from.month(),
                    w.from.year()
                ),
            ));
        }
        if holds_employer_nps(m, w) {
            return Ok(Outcome::unsupported(what, employer_nps_unsettled(&e.name)));
        }
        rent_months.push(RentMonth::of(w.from, &w.lines, &m.pay_heads)?);
        let (paid, deducted) = taxable_paid(m, w)?;
        if let Some(slot) = quarters.get_mut(usize::from(quarter_of(on) - 1)) {
            slot.1 = add(slot.1, paid)?;
            slot.2 = add(slot.2, deducted)?;
        }
        salary = add(salary, paid)?;
        tax = add(tax, deducted)?;
        if let Some((_, a)) = statutory_line(m, w, StatutoryType::ProfessionalTax, false) {
            pt = add(pt, a)?;
        }
    }
    Ok(Outcome::Value(YearPaid {
        quarters,
        salary,
        tax,
        pt,
        rent_months,
    }))
}

impl Api {
    /// The PF monthly statement for `from` to `to`: each PF member's wages and the employee's
    /// and employer's shares, from the salary and PF contribution vouchers.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn pf_statement(
        &self,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<Vec<PfRow>>, ApiError> {
        if let Outcome::Unsupported(u) = self.payroll_gate("PF statement", Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows = Vec::new();
        for e in employees_in(&m, group) {
            let Some((days, wages, share)) =
                employee_statutory(&m, &posted, StatutoryType::PfAccount, e.id, (from, to))?
            else {
                continue;
            };
            let months = months_with(&posted, Process::Salary, e.id, from, to);
            let er = |ty| {
                employer_shares(
                    &m,
                    &posted,
                    Process::PfContribution,
                    ty,
                    e.id,
                    &months,
                    (from, to),
                )
            };
            rows.push(PfRow {
                employee: e.id,
                number: e.number.clone(),
                pf_number: e.pf.pf_number.clone(),
                worked_days: days,
                earned_wages: wages,
                employee_share: share,
                eps: er(StatutoryType::EpsAccount)?,
                epf: er(StatutoryType::PfAccount)?,
            });
        }
        Ok(Outcome::Value(rows))
    }

    /// The ESI monthly statement for `from` to `to`.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn esi_statement(
        &self,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<Vec<EsiRow>>, ApiError> {
        if let Outcome::Unsupported(u) = self.payroll_gate("ESI statement", Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let ty = StatutoryType::EmployeeStateInsurance;
        let mut rows = Vec::new();
        for e in employees_in(&m, group) {
            let Some((days, wages, share)) = employee_statutory(&m, &posted, ty, e.id, (from, to))?
            else {
                continue;
            };
            let months = months_with(&posted, Process::Salary, e.id, from, to);
            rows.push(EsiRow {
                employee: e.id,
                number: e.number.clone(),
                esi_number: e.esi.esi_number.clone(),
                worked_days: days,
                earned_wages: wages,
                employee_share: share,
                employer_share: employer_shares(
                    &m,
                    &posted,
                    Process::EsiContribution,
                    ty,
                    e.id,
                    &months,
                    (from, to),
                )?,
            });
        }
        Ok(Outcome::Value(rows))
    }

    /// The professional tax statement for `from` to `to`.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn pt_statement(
        &self,
        from: Date,
        to: Date,
        group: Option<EmployeeGroupId>,
    ) -> Result<Outcome<Vec<PtRow>>, ApiError> {
        if let Outcome::Unsupported(u) =
            self.payroll_gate("Professional tax statement", Needs::Statutory)?
        {
            return Ok(Outcome::Unsupported(u));
        }
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows = Vec::new();
        for e in employees_in(&m, group) {
            if let Some((days, wages, value)) = employee_statutory(
                &m,
                &posted,
                StatutoryType::ProfessionalTax,
                e.id,
                (from, to),
            )? {
                rows.push(PtRow {
                    employee: e.id,
                    number: e.number.clone(),
                    worked_days: days,
                    gross_wages: wages,
                    value,
                });
            }
        }
        Ok(Outcome::Value(rows))
    }

    /// Form 24Q (Form 138) data for a quarter (1 to 4) of the 2026-27 tax year: each salary
    /// payment with the employee's PAN, the taxable salary and the tax deducted. A payment
    /// belongs to the quarter of its voucher date, the date of deduction, as in the statement
    /// file ([`Api::form_138_file`]).
    ///
    /// Unsupported: a quarter outside 1 to 4; an employer's NPS contribution in the quarter.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn form_24q(&self, quarter: u8) -> Result<Outcome<Vec<TdsRow>>, ApiError> {
        if let Outcome::Unsupported(u) = self.payroll_gate("Form 24Q", Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        if !(1..=4).contains(&quarter) {
            return Ok(Outcome::unsupported("Form 24Q", "a quarter is 1 to 4"));
        }
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows = Vec::new();
        for p in posted.iter().filter(|p| {
            p.record.process == Process::Salary
                // The quarter of the date of deduction, the voucher date, as the statement
                // file places the row (Form 138 DD field 19), whichever month the salary is for.
                && p.date >= TAX_YEAR.0
                && p.date <= TAX_YEAR.1
                && quarter_of(p.date) == quarter
        }) {
            for w in &p.record.workings {
                let Some(e) = m.employees.get(&w.employee) else {
                    continue;
                };
                if holds_employer_nps(&m, w) {
                    return Ok(Outcome::unsupported(
                        "Form 24Q",
                        employer_nps_unsettled(&e.name),
                    ));
                }
                let (amount_paid, tax_deducted) = taxable_paid(&m, w)?;
                rows.push(TdsRow {
                    employee: w.employee,
                    pan: e.pan.shown().to_owned(),
                    date: p.date,
                    amount_paid,
                    tax_deducted,
                });
            }
        }
        Ok(Outcome::Value(rows))
    }

    /// Form 16 (Form 130) data for an employee and the 2026-27 tax year: Part A's quarterly
    /// salary and tax, and Part B's computation on the salary paid in the year.
    ///
    /// Unsupported: the year is not complete for the employee (no salary voucher for March
    /// 2027, or, for an employee who has left, for the month of leaving; or a month between
    /// without one); a salary voucher dated outside the year; an employer's NPS contribution; any case the income
    /// tax engine refuses.
    ///
    /// # Errors
    /// As [`Api::pay_slip`].
    pub fn form_16(&self, employee: EmployeeId) -> Result<Outcome<Form16>, ApiError> {
        if let Outcome::Unsupported(u) = self.payroll_gate("Form 16", Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        let what = "Form 16";
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(e) = m.employees.get(&employee) else {
            return Ok(Outcome::unsupported(what, "no such employee"));
        };
        let months = months_with(&posted, Process::Salary, employee, TAX_YEAR.0, TAX_YEAR.1);
        let last = match e.resigned {
            Some(r) if r <= TAX_YEAR.1 => r,
            Some(_) | None => TAX_YEAR.1,
        };
        let complete = months
            .last()
            .is_some_and(|d| d.year() == last.year() && d.month() == last.month());
        if !complete {
            return Ok(Outcome::unsupported(
                what,
                "the tax year is not complete for this employee: post the salary up to March 2027, or up to the month the employee left",
            ));
        }
        if let Some(month) =
            super::month_checks::first_unposted(self, &m, &posted, e, (TAX_YEAR.0, last))?
        {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "no salary voucher is posted for {} {}, and the year's salary and tax would leave it out; post it first",
                    month.month(),
                    month.year()
                ),
            ));
        }
        let YearPaid {
            quarters,
            salary,
            tax,
            pt,
            rent_months,
        } = match year_paid(&m, &posted, e)? {
            Outcome::Value(y) => y,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (previous_salary, previous_tax) = previous_employers(e)?;
        let relief = match claimed(e, &rent_months)? {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let year = TaxInput {
            regime: e.tax_regime,
            resident: e.resident,
            pan_furnished: e.pan.furnished(),
            date_of_birth: e.date_of_birth,
            month: time::macros::date!(2027 - 03 - 01),
            salary_to_date: salary,
            salary_this_month: Paise::ZERO,
            projected: Paise::ZERO,
            leaving: e.resigned,
            previous_salary,
            professional_tax: pt,
            tax_to_date: tax,
            previous_tax,
            nps: NpsInput::default(),
        };
        let computation = match monthly_tds_with(&year, &relief)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(Form16 {
            employee,
            quarters,
            computation,
            deducted: add(tax, previous_tax)?,
        }))
    }
}
