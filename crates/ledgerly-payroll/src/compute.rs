//! The pay of one employee for one month: every pay head in the salary details, in order.
//!
//! The calculation types follow the product's pay head help (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30). The help states what each type is worked on but
//! gives no formula for "On Attendance"; Ledgerly derives it as:
//! * by months, attendance with pay: rate × days ÷ the month's days (the per-day basis);
//! * by months, leave without pay: rate − rate × days ÷ the month's days;
//! * by days: rate × days (attendance with pay only).
//!
//! "On Production" is rate × units; "Flat Rate" is the month's rate regardless of attendance;
//! "As User Defined Value" is what the voucher holds (nothing entered is zero); "As Computed
//! Value" applies the slab whose range holds the base (no slab holding it is zero). Each pay
//! head's own rounding applies to its result. Statutory pay types are worked by
//! [`crate::statutory`] with the law's rates, ceilings and rounding.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, Rate};
use serde::{Deserialize, Serialize};
use time::Month;

use crate::check::round;
use crate::error::PayrollError;
use crate::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    EmployeeId, PayHead, PayHeadType, PerDayBasis, SalaryDetails, Slab, SlabValue, StatutoryType,
};
use crate::statutory::{self, StatutoryContext};

/// What a payroll voucher processes ("Process for" in the payroll auto-fill).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    /// Salary: earnings, reimbursements and deductions, with net salary to the payable ledger.
    Salary,
    /// The employer's PF contributions and admin charges.
    PfContribution,
    /// The employer's ESI contribution.
    EsiContribution,
    /// The employer's NPS contribution.
    NpsContribution,
}

impl Process {
    /// The label shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Process::Salary => "Salary",
            Process::PfContribution => "PF Contribution",
            Process::EsiContribution => "ESI Contribution",
            Process::NpsContribution => "NPS Contribution",
        }
    }

    /// Whether a pay head's amount goes into a voucher of this process.
    pub fn includes(self, head: &PayHead) -> bool {
        let employer = matches!(
            head.kind,
            PayHeadType::EmployerStatutoryContributions | PayHeadType::EmployerOtherCharges
        );
        match self {
            Process::Salary => head.kind.net_effect().is_some(),
            Process::PfContribution => {
                employer
                    && matches!(
                        head.statutory,
                        Some(
                            StatutoryType::PfAccount
                                | StatutoryType::EpsAccount
                                | StatutoryType::EdliContribution
                                | StatutoryType::AdminCharges
                        )
                    )
            }
            Process::EsiContribution => {
                employer && head.statutory == Some(StatutoryType::EmployeeStateInsurance)
            }
            Process::NpsContribution => {
                employer
                    && matches!(
                        head.statutory,
                        Some(StatutoryType::NpsTier1 | StatutoryType::NpsTier2)
                    )
            }
        }
    }
}

/// What [`compute_pay`] needs for one employee and one month.
#[derive(Debug, Clone, Copy)]
pub struct PayInput<'a> {
    /// The employee.
    pub employee: &'a Employee,
    /// Every pay head, by ledger.
    pub heads: &'a BTreeMap<LedgerId, PayHead>,
    /// Every attendance and production type.
    pub attendance_types: &'a BTreeMap<AttendanceTypeId, AttendanceType>,
    /// The salary details in force.
    pub details: &'a SalaryDetails,
    /// The first day of the month.
    pub from: Date,
    /// The last day of the month.
    pub to: Date,
    /// The month's attendance and production by type.
    pub attendance: &'a BTreeMap<AttendanceTypeId, Decimal>,
    /// Values typed for "As User Defined Value" heads.
    pub user_values: &'a BTreeMap<LedgerId, Paise>,
    /// What the statutory pay types need.
    pub statutory: &'a StatutoryContext,
    /// The process; heads outside it are still worked when others depend on them.
    pub process: Process,
}

/// One pay head's amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayLine {
    /// The pay head.
    pub pay_head: LedgerId,
    /// The amount.
    pub amount: Paise,
    /// The base it was worked on, for computed and statutory heads.
    pub base: Option<Paise>,
    /// How it was worked out, in words.
    pub working: String,
    /// Whether it goes into this process's voucher.
    pub included: bool,
}

/// One employee's pay for the month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayWorking {
    /// The employee.
    pub employee: EmployeeId,
    /// First day of the month.
    pub from: Date,
    /// Last day of the month.
    pub to: Date,
    /// Every pay head worked, in the order of the salary details.
    pub lines: Vec<PayLine>,
    /// Earnings that affect net salary (the gross). An earning that does not is only in `lines`.
    pub earnings: Paise,
    /// What the employee is paid on top of earnings (reimbursements).
    pub reimbursements: Paise,
    /// Deductions from net salary.
    pub deductions: Paise,
    /// Net salary.
    pub net: Paise,
    /// The attendance and production used.
    pub attendance: BTreeMap<AttendanceTypeId, Decimal>,
}

impl PayWorking {
    /// The amount of a pay head, if it was worked.
    pub fn amount_of(&self, pay_head: LedgerId) -> Option<Paise> {
        self.lines
            .iter()
            .find(|l| l.pay_head == pay_head)
            .map(|l| l.amount)
    }
}

/// The number of days in the month of `date`.
pub fn days_in_month(date: Date) -> u8 {
    date.month().length(date.year())
}

/// Whether `from`..=`to` is one whole calendar month.
pub fn is_calendar_month(from: Date, to: Date) -> bool {
    from.day() == 1
        && to.year() == from.year()
        && to.month() == from.month()
        && to.day() == days_in_month(from)
}

/// The first and last day of a month.
///
/// # Errors
/// [`PayrollError::Invalid`] for a date the calendar cannot hold.
pub fn month_bounds(year: i32, month: Month) -> Result<(Date, Date), PayrollError> {
    let from = Date::from_calendar_date(year, month, 1)
        .map_err(|e| PayrollError::invalid("month", e.to_string()))?;
    let to = Date::from_calendar_date(year, month, days_in_month(from))
        .map_err(|e| PayrollError::invalid("month", e.to_string()))?;
    Ok((from, to))
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "keeps every refusal a one-line return"
)]
fn unsupported<T>(what: &str, reason: impl Into<String>) -> Result<Outcome<T>, PayrollError> {
    Ok(Outcome::unsupported(what, reason))
}

fn rupees(p: Paise) -> Decimal {
    p.to_rupees()
}

pub(crate) fn mul(a: Decimal, b: Decimal) -> Result<Decimal, PayrollError> {
    a.checked_mul(b)
        .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))
}

pub(crate) fn div(a: Decimal, b: Decimal) -> Result<Decimal, PayrollError> {
    a.checked_div(b)
        .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))
}

/// The slab holding `base`, among the revision in force on `on`.
pub(crate) fn slab_for(
    revisions: &[crate::masters::SlabRevision],
    on: Date,
    base: Paise,
) -> Option<Slab> {
    let revision = revisions
        .iter()
        .filter(|r| r.from <= on)
        .max_by_key(|r| r.from)?;
    revision
        .slabs
        .iter()
        .find(|s| base > s.greater_than && s.up_to.is_none_or(|u| base <= u))
        .copied()
}

pub(crate) struct Worked {
    /// Amounts so far, by pay head.
    pub(crate) amounts: BTreeMap<LedgerId, Paise>,
    /// Earnings so far.
    pub(crate) earnings: Paise,
    /// The wages the PF Account head was worked on, after the ceiling.
    pub(crate) pf_gross: Option<Paise>,
    /// The same wages before the ceiling: what the other PF heads are worked on, each putting the
    /// ceiling on itself (September 2026 would otherwise be split between the ceilings twice).
    pub(crate) pf_wages: Option<Paise>,
}

pub(crate) fn base_of(
    compute: &ComputeOn,
    worked: &Worked,
) -> Result<Outcome<Paise>, PayrollError> {
    match compute {
        ComputeOn::CurrentEarningsTotal => Ok(Outcome::Value(worked.earnings)),
        ComputeOn::PfGross => match worked.pf_gross {
            Some(p) => Ok(Outcome::Value(p)),
            None => unsupported(
                "On PF Gross",
                "no PF Account pay head is worked before this one in the salary details",
            ),
        },
        ComputeOn::Formula { add, subtract } => {
            let mut total = Paise::ZERO;
            for (ids, sign) in [(add, true), (subtract, false)] {
                for id in ids {
                    let Some(a) = worked.amounts.get(id) else {
                        return unsupported(
                            "On Specified Formula",
                            format!(
                                "pay head ledger {} in the formula is not worked before this one; list it earlier in the salary details",
                                id.0
                            ),
                        );
                    };
                    total = if sign {
                        total.checked_add(*a)?
                    } else {
                        total.checked_sub(*a)?
                    };
                }
            }
            Ok(Outcome::Value(total))
        }
    }
}

/// The days a month's rate is divided by, and the basis in words.
fn per_day_divisor(input: &PayInput<'_>, per_day: PerDayBasis) -> (Decimal, String) {
    match per_day {
        PerDayBasis::CalendarPeriod => (
            Decimal::from(days_in_month(input.from)),
            "the month's days".to_owned(),
        ),
        PerDayBasis::UserDefined { days } => (Decimal::from(days), format!("{days} days a month")),
        PerDayBasis::UserDefinedCalendar { calendar } => {
            let d = input
                .attendance
                .get(&calendar)
                .copied()
                .unwrap_or(Decimal::ZERO);
            (d, "the user-defined calendar's days".to_owned())
        }
    }
}

/// The amount of an "On Attendance" head before rounding, in rupees.
fn on_attendance(
    input: &PayInput<'_>,
    rate: Paise,
    attendance: AttendanceTypeId,
    period: CalcPeriod,
    per_day: PerDayBasis,
) -> Result<Outcome<(Decimal, String)>, PayrollError> {
    let what = "On Attendance";
    let Some(ty) = input.attendance_types.get(&attendance) else {
        return unsupported(
            what,
            format!("attendance type {} does not exist", attendance.0),
        );
    };
    let days = input
        .attendance
        .get(&attendance)
        .copied()
        .unwrap_or(Decimal::ZERO);
    let rate_rs = rupees(rate);
    match period {
        CalcPeriod::Days => match ty.kind {
            AttendanceKind::AttendanceWithPay => Ok(Outcome::Value((
                mul(rate_rs, days)?,
                format!("{rate_rs} a day × {days} days of {}", ty.name),
            ))),
            AttendanceKind::LeaveWithoutPay
            | AttendanceKind::Production
            | AttendanceKind::UserDefinedCalendar => {
                unsupported(what, "a rate per day is worked on attendance with pay only")
            }
        },
        CalcPeriod::Months => {
            let (divisor, basis) = per_day_divisor(input, per_day);
            if divisor <= Decimal::ZERO {
                return unsupported(
                    what,
                    format!("the per-day basis ({basis}) has no days this month"),
                );
            }
            if days > divisor {
                return unsupported(
                    what,
                    format!(
                        "{days} days of {} is more than {divisor} ({basis})",
                        ty.name
                    ),
                );
            }
            let share = div(mul(rate_rs, days)?, divisor)?;
            match ty.kind {
                AttendanceKind::AttendanceWithPay => Ok(Outcome::Value((
                    share,
                    format!("{rate_rs} × {days} ÷ {divisor} days ({basis})"),
                ))),
                AttendanceKind::LeaveWithoutPay => {
                    let paid = rate_rs
                        .checked_sub(share)
                        .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))?;
                    Ok(Outcome::Value((
                        paid,
                        format!(
                            "{rate_rs} − {rate_rs} × {days} days of {} ÷ {divisor} ({basis})",
                            ty.name
                        ),
                    )))
                }
                AttendanceKind::Production | AttendanceKind::UserDefinedCalendar => {
                    unsupported(what, format!("{} is not an attendance type", ty.name))
                }
            }
        }
    }
}

/// Works out one employee's pay for one calendar month.
///
/// Unsupported: a period that is not one calendar month; an employee who has not joined by the
/// month's end or left before it starts; attendance or production that is negative; a formula
/// naming a pay head not worked earlier; a pay head missing from the masters; and every case
/// the statutory rules refuse.
///
/// # Errors
/// [`PayrollError`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "one match arm per calculation type, in the order of the help"
)]
pub fn compute_pay(input: &PayInput<'_>) -> Result<Outcome<PayWorking>, PayrollError> {
    let what = "Payroll";
    if !is_calendar_month(input.from, input.to) {
        return unsupported(
            what,
            "Ledgerly processes payroll one calendar month at a time",
        );
    }
    let e = input.employee;
    if e.joined > input.to || e.resigned.is_some_and(|r| r < input.from) {
        return unsupported(what, format!("{} is not employed in this month", e.name));
    }
    if let Some((t, v)) = input.attendance.iter().find(|(_, v)| **v < Decimal::ZERO) {
        return unsupported(
            what,
            format!("attendance type {} has a negative value {v}", t.0),
        );
    }
    let mut worked = Worked {
        amounts: BTreeMap::new(),
        earnings: Paise::ZERO,
        pf_gross: None,
        pf_wages: None,
    };
    let mut esi_wages: Vec<Paise> = Vec::new();
    let mut lines = Vec::new();
    let mut reimbursements = Paise::ZERO;
    let mut deductions = Paise::ZERO;
    let mut not_in_net = Paise::ZERO;
    for line in &input.details.lines {
        let Some(head) = input.heads.get(&line.pay_head) else {
            return unsupported(
                what,
                format!("ledger {} is not a pay head", line.pay_head.0),
            );
        };
        let included = input.process.includes(head);
        let rate = line.rate.unwrap_or(Paise::ZERO);
        let (amount, base, working) = match &head.calculation {
            Calculation::FlatRate => (
                round(rupees(rate), head.rounding)?,
                None,
                format!("flat rate {}", rupees(rate)),
            ),
            Calculation::UserDefined => {
                let v = input
                    .user_values
                    .get(&head.ledger)
                    .copied()
                    .unwrap_or(Paise::ZERO);
                (v, None, "entered in the voucher".to_owned())
            }
            Calculation::OnAttendance {
                attendance,
                period,
                per_day,
            } => match on_attendance(input, rate, *attendance, *period, *per_day)? {
                Outcome::Value((rs, w)) => (round(rs, head.rounding)?, None, w),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            },
            Calculation::OnProduction { production } => {
                let units = input
                    .attendance
                    .get(production)
                    .copied()
                    .unwrap_or(Decimal::ZERO);
                let unit = input
                    .attendance_types
                    .get(production)
                    .map_or("units", |t| t.unit.as_str());
                (
                    round(mul(rupees(rate), units)?, head.rounding)?,
                    None,
                    format!("{} × {units} {unit}", rupees(rate)),
                )
            }
            Calculation::Computed { compute, revisions } => {
                match computed(head, compute, revisions, &worked, input)? {
                    Outcome::Value((amount, base, w)) => (amount, Some(base), w),
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                }
            }
            Calculation::Statutory { compute } => {
                let Some(ty) = head.statutory else {
                    return unsupported(what, "a statutory calculation needs a statutory pay type");
                };
                let base = match (base_of(compute, &worked)?, worked.pf_wages) {
                    (Outcome::Value(_), Some(whole))
                        if *compute == ComputeOn::PfGross && is_pf(ty) =>
                    {
                        whole
                    }
                    (Outcome::Value(b), _) => b,
                    (Outcome::Unsupported(u), _) => return Ok(Outcome::Unsupported(u)),
                };
                if !needed(input.process, head, ty) {
                    continue;
                }
                let full_base = if ty == StatutoryType::EmployeeStateInsurance {
                    match full_month_base(input, head.ledger, compute, &worked)? {
                        Outcome::Value(b) => b,
                        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                    }
                } else {
                    base
                };
                match statutory::amount(head, ty, base, input, full_base, &worked.amounts)? {
                    Outcome::Value(s) => {
                        // For an employee not covered, more wages change nothing.
                        if ty == StatutoryType::EmployeeStateInsurance
                            && crate::esi::was_covered(base, s.amount, e.esi.disabled)
                                != Some(false)
                        {
                            esi_wages.push(base);
                        }
                        if ty == StatutoryType::PfAccount && worked.pf_gross.is_none() {
                            worked.pf_gross = Some(s.wages);
                            worked.pf_wages = Some(base);
                        }
                        (s.amount, Some(s.wages), s.working)
                    }
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                }
            }
            Calculation::IncomeTaxSlab => {
                if input.process != Process::Salary {
                    continue;
                }
                match statutory::income_tax(head, input, &lines, worked.earnings)? {
                    Outcome::Value(s) => (s.amount, Some(s.wages), s.working),
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                }
            }
        };
        worked.amounts.insert(head.ledger, amount);
        match head.kind {
            PayHeadType::Earnings => {
                worked.earnings = worked.earnings.checked_add(amount)?;
                if !head.affects_net {
                    not_in_net = not_in_net.checked_add(amount)?;
                }
            }
            PayHeadType::Reimbursements => {
                if head.affects_net {
                    reimbursements = reimbursements.checked_add(amount)?;
                }
            }
            PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions => {
                if head.affects_net {
                    deductions = deductions.checked_add(amount)?;
                }
            }
            PayHeadType::EmployerStatutoryContributions
            | PayHeadType::EmployerOtherCharges
            | PayHeadType::Gratuity
            | PayHeadType::NotApplicable => {}
        }
        lines.push(PayLine {
            pay_head: head.ledger,
            amount,
            base,
            working,
            included,
        });
    }
    if let Some(reason) = wages_added_to(input, &worked, &esi_wages, reimbursements)? {
        return unsupported(what, reason);
    }
    let earnings = worked.earnings.checked_sub(not_in_net)?;
    let net = earnings
        .checked_add(reimbursements)?
        .checked_sub(deductions)?;
    if net.get() < 0 && input.process == Process::Salary {
        return unsupported(
            what,
            format!(
                "{}'s deductions ({}) are more than the pay ({})",
                e.name,
                rupees(deductions),
                rupees(earnings.checked_add(reimbursements)?)
            ),
        );
    }
    Ok(Outcome::Value(PayWorking {
        employee: e.id,
        from: input.from,
        to: input.to,
        lines,
        earnings,
        reimbursements,
        deductions,
        net,
        attendance: input.attendance.clone(),
    }))
}

/// Why the month's PF or ESI wages cannot be used: the half-of-remuneration test
/// ([`crate::wage_test`]) adds to them. `None` when it does not.
fn wages_added_to(
    input: &PayInput<'_>,
    worked: &Worked,
    esi_wages: &[Paise],
    reimbursements: Paise,
) -> Result<Option<String>, PayrollError> {
    let e = input.employee;
    let pay = worked.earnings.checked_add(reimbursements)?;
    let member =
        e.pf.joined.is_some_and(|j| j <= input.to) && e.pf.relieved.is_none_or(|r| r >= input.from);
    let rate = input.statutory.pf_rate.filter(|_| member);
    // At or above the ceiling more wages change nothing.
    let pf = worked
        .pf_wages
        .filter(|w| member && *w < crate::pf::wage_ceiling(input.to))
        .map(|w| ("PF", w));
    let esi = esi_wages.iter().map(|w| ("ESI", *w));
    for (name, wages) in pf.into_iter().chain(esi) {
        if crate::wage_test::exceeds_half(wages, pay, rate)? {
            return Ok(Some(format!(
                "{}'s {name} wages ({}) are too small a part of the pay ({}): the Code on Social Security 2020, s.2(88), adds to the wages the allowances above half of all remuneration, which Ledgerly does not work; count more of the pay as {name} wages, or work this employee's {name} by hand",
                e.name,
                rupees(wages),
                rupees(pay)
            )));
        }
    }
    Ok(None)
}

/// The amount of an "As Computed Value" head, its base and the working.
fn computed(
    head: &PayHead,
    compute: &ComputeOn,
    revisions: &[crate::masters::SlabRevision],
    worked: &Worked,
    input: &PayInput<'_>,
) -> Result<Outcome<(Paise, Paise, String)>, PayrollError> {
    // As for salary details: the month's total does not say what was earned on each side.
    let first = input.from.max(input.employee.joined);
    let last = input
        .employee
        .resigned
        .map_or(input.to, |r| r.min(input.to));
    let in_force = |on: Date| {
        revisions
            .iter()
            .filter(|r| r.from <= on)
            .max_by_key(|r| r.from)
            .map(|r| (r.from, &r.slabs))
    };
    if let Some((from, slabs)) = in_force(last)
        && from > first
        && in_force(first).map(|(_, s)| s) != Some(slabs)
    {
        return unsupported(
            "As Computed Value",
            format!(
                "the slabs of a pay head (ledger {}) change on {from}, inside the month: how much was earned at each is not known. Make the change effective from the first of a month",
                head.ledger.0
            ),
        );
    }
    let base = match base_of(compute, worked)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let (amount, working) = match slab_for(revisions, last, base) {
        None => (Paise::ZERO, "no slab holds the base".to_owned()),
        Some(s) => match s.value {
            SlabValue::Percent(Rate(p)) => (
                round(
                    div(mul(rupees(base), p)?, Decimal::ONE_HUNDRED)?,
                    head.rounding,
                )?,
                format!("{p}% of {}", rupees(base)),
            ),
            SlabValue::Amount(a) => (a, format!("{} for the slab", rupees(a))),
        },
    };
    Ok(Outcome::Value((amount, base, working)))
}

/// The base of the ESI head `esi` at the full monthly rates of pay: heads on attendance by the
/// month take their whole rate, computed earnings follow them, and the others stay as worked.
fn full_month_base(
    input: &PayInput<'_>,
    esi: LedgerId,
    compute: &ComputeOn,
    worked: &Worked,
) -> Result<Outcome<Paise>, PayrollError> {
    let mut full = Worked {
        amounts: BTreeMap::new(),
        earnings: Paise::ZERO,
        pf_gross: worked.pf_gross,
        pf_wages: worked.pf_wages,
    };
    for line in input.details.lines.iter().take_while(|l| l.pay_head != esi) {
        let (Some(head), Some(actual)) = (
            input.heads.get(&line.pay_head),
            worked.amounts.get(&line.pay_head),
        ) else {
            continue;
        };
        let earning = head.kind == PayHeadType::Earnings;
        let amount = match &head.calculation {
            Calculation::OnAttendance {
                period: CalcPeriod::Months,
                ..
            } if earning => round(rupees(line.rate.unwrap_or(Paise::ZERO)), head.rounding)?,
            Calculation::Computed { compute, revisions } if earning => {
                match computed(head, compute, revisions, &full, input)? {
                    Outcome::Value((amount, _, _)) => amount,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                }
            }
            Calculation::FlatRate
            | Calculation::UserDefined
            | Calculation::OnAttendance { .. }
            | Calculation::OnProduction { .. }
            | Calculation::Computed { .. }
            | Calculation::Statutory { .. }
            | Calculation::IncomeTaxSlab => *actual,
        };
        full.amounts.insert(head.ledger, amount);
        if earning {
            full.earnings = full.earnings.checked_add(amount)?;
        }
    }
    base_of(compute, &full)
}

/// Whether a statutory pay type is worked by the PF rule pack.
fn is_pf(ty: StatutoryType) -> bool {
    match ty {
        StatutoryType::PfAccount
        | StatutoryType::EpsAccount
        | StatutoryType::EdliContribution
        | StatutoryType::AdminCharges => true,
        StatutoryType::EmployeeStateInsurance
        | StatutoryType::ProfessionalTax
        | StatutoryType::NpsTier1
        | StatutoryType::NpsTier2
        | StatutoryType::IncomeTax => false,
    }
}

/// Whether a statutory head must be worked for this process: for the salary, the heads that
/// affect net salary (the employer's heads are left to their own processes); for an employer
/// process, the heads it includes plus the employee's PF Account (whose wages the others use).
fn needed(process: Process, head: &PayHead, ty: StatutoryType) -> bool {
    match process {
        Process::Salary => head.kind.net_effect().is_some(),
        Process::PfContribution | Process::EsiContribution | Process::NpsContribution => {
            process.includes(head)
                || ty == StatutoryType::PfAccount
                    && head.kind == PayHeadType::EmployeeStatutoryDeductions
        }
    }
}
