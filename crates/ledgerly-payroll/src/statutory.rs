//! Statutory pay types: PF (EPF, EPS, EDLI, admin charges), ESI, professional tax and income
//! tax on salary, each worked from an effective-dated rule pack ([`crate::pf`],
//! [`crate::esi`], [`crate::pt`], [`crate::income_tax`]).
//!
//! A statutory pay head's amount is the law's, with the law's rounding; the pay head's own
//! rounding is not applied, except to income tax, where the Act fixes no rounding of the
//! month's deduction and the pay head's (upward to the rupee by default) is used.
//!
//! The EDLI and admin charges worked here are the member's share to the paisa; the
//! establishment's totals, rounded and with the admin minimum, are worked when the PF
//! contribution voucher is made ([`crate::pf::establishment_total`]).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, Rate};
use serde::{Deserialize, Serialize};

use crate::check::round;
use crate::compute::{PayInput, PayLine, days_in_month};
use crate::error::PayrollError;
use crate::esi::{EsiInput, EsiPay, esi_shares};
use crate::income_tax::{NpsInput, TaxInput, TaxWorking, monthly_tds_with, tax_year};
use crate::masters::{
    CalcPeriod, Calculation, ComputeOn, IncomeType, PayHead, PayHeadType, StatutoryType, TaxBasis,
    TaxComponent, TaxRegime,
};
use crate::pf::{PfInput, pf_shares};
use crate::projection::project;
use crate::pt::{PtInput, professional_tax};
use crate::tax_claims::{Relief, RentMonth, rent_exempt};

/// Income tax already accounted for this tax year, before the month being worked.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxToDate {
    /// Taxable salary paid in earlier months of the tax year.
    pub salary: Paise,
    /// Tax deducted in earlier months.
    pub tax_deducted: Paise,
    /// Professional tax deducted in earlier months.
    pub professional_tax: Paise,
    /// The employer's NPS (Tier I) contributions of earlier months.
    #[serde(default)]
    pub employer_nps: Paise,
    /// Basic pay and dearness allowance of earlier months ([`PayHead::nps_salary`]).
    #[serde(default)]
    pub nps_salary: Paise,
    /// The first month of the tax year without a posted salary after one that has it; the
    /// year's tax is refused then.
    #[serde(default)]
    pub skipped: Option<Date>,
    /// When no salary of the tax year is posted yet, the first earlier month the employee was
    /// employed in; the working names it.
    #[serde(default)]
    pub uncounted_from: Option<Date>,
    /// Whether the employer is the Central or a State Government, which the limit on the
    /// deduction for its NPS contribution turns on; `None` when the books do not record it.
    #[serde(default)]
    pub government_employer: Option<bool>,
    /// The house rent allowance of earlier months, with the salary its exemption is limited by.
    #[serde(default)]
    pub rent_months: Vec<RentMonth>,
}

/// What the statutory pay types need beyond the employee and the month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatutoryContext {
    /// The company's PF rate (10% or 12%); `None` when the company has not recorded it (payroll
    /// statutory off), and a PF pay head is then not worked.
    pub pf_rate: Option<Rate>,
    /// Income tax already accounted for this tax year.
    pub tax_to_date: TaxToDate,
    /// Whether the employee was covered by ESI in an earlier month of the contribution period;
    /// `None` when no earlier month is recorded.
    pub esi_covered_earlier: Option<bool>,
}

/// A statutory pay head's amount and the wages it was worked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatutoryAmount {
    /// The amount.
    pub amount: Paise,
    /// The wages (or income) it was worked on.
    pub wages: Paise,
    /// How it was worked out, in words.
    pub working: String,
}

fn employer(head: &PayHead) -> bool {
    match head.kind {
        PayHeadType::EmployerStatutoryContributions | PayHeadType::EmployerOtherCharges => true,
        PayHeadType::Earnings
        | PayHeadType::Reimbursements
        | PayHeadType::Deductions
        | PayHeadType::LoansAndAdvances
        | PayHeadType::EmployeeStatutoryDeductions
        | PayHeadType::Gratuity
        | PayHeadType::NotApplicable => false,
    }
}

/// Whether a pay head is the employer's contribution to the employee's NPS (Tier I) account.
pub fn employer_nps(head: &PayHead) -> bool {
    employer(head) && head.statutory == Some(StatutoryType::NpsTier1)
}

fn nil(base: Paise, why: &str) -> Outcome<StatutoryAmount> {
    Outcome::Value(StatutoryAmount {
        amount: Paise::ZERO,
        wages: base,
        working: why.to_owned(),
    })
}

/// The amount of a statutory pay head (other than income tax) on `base`. `full_base` is the base
/// at the full monthly rates of pay, before any absence (used for ESI).
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn amount(
    head: &PayHead,
    ty: StatutoryType,
    base: Paise,
    input: &PayInput<'_>,
    full_base: Paise,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    match ty {
        StatutoryType::PfAccount
        | StatutoryType::EpsAccount
        | StatutoryType::EdliContribution
        | StatutoryType::AdminCharges => pf_amount(head, ty, base, input),
        StatutoryType::EmployeeStateInsurance => esi_amount(head, base, full_base, input, worked),
        StatutoryType::ProfessionalTax => Ok(pt_amount(base, input)),
        StatutoryType::NpsTier1 | StatutoryType::NpsTier2 => Ok(Outcome::unsupported(
            ty.label(),
            "NPS has no statutory rate; give the pay head its own slabs (As Computed Value)",
        )),
        StatutoryType::IncomeTax => Ok(Outcome::unsupported(
            ty.label(),
            "income tax is worked As Per Income Tax Slab",
        )),
    }
}

fn pf_amount(
    head: &PayHead,
    ty: StatutoryType,
    base: Paise,
    input: &PayInput<'_>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let e = input.employee;
    let Some(joined) = e.pf.joined else {
        return Ok(Outcome::unsupported(
            ty.label(),
            format!(
                "{} has no PF date of joining; enter it, or take the PF pay heads out of the salary details",
                e.name
            ),
        ));
    };
    if joined > input.to || e.pf.relieved.is_some_and(|r| r < input.from) {
        return Ok(nil(base, "not a member of the fund this month"));
    }
    let Some(rate) = input.statutory.pf_rate else {
        return Ok(Outcome::unsupported(
            ty.label(),
            "the company's PF rate is not recorded; record the payroll settings first",
        ));
    };
    let shares = match pf_shares(&PfInput {
        wages: base,
        from: input.from,
        rate,
        eps_member: e.pf.eps_member,
        eps_joined: e.pf.eps_joined,
        outside_eps_confirmed: e.pf.outside_eps_confirmed,
        employed_from: e.joined,
        employed_to: e.resigned,
        joined: e.pf.joined,
        relieved: e.pf.relieved,
        date_of_birth: e.date_of_birth,
    })? {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let amount = match ty {
        StatutoryType::PfAccount if employer(head) => shares.employer_epf,
        StatutoryType::PfAccount => shares.employee,
        StatutoryType::EpsAccount => shares.eps,
        StatutoryType::EdliContribution => shares.edli,
        StatutoryType::AdminCharges => match shares.admin {
            Some(a) => a,
            None => {
                return Ok(Outcome::unsupported(
                    ty.label(),
                    "no source for the admin charges rate of this month was read",
                ));
            }
        },
        StatutoryType::EmployeeStateInsurance
        | StatutoryType::ProfessionalTax
        | StatutoryType::NpsTier1
        | StatutoryType::NpsTier2
        | StatutoryType::IncomeTax => {
            return Ok(Outcome::unsupported(ty.label(), "not a PF pay type"));
        }
    };
    Ok(Outcome::Value(StatutoryAmount {
        amount,
        wages: match ty {
            // Part of the month's wages for a member brought into EPS inside it.
            StatutoryType::EpsAccount => shares.eps_wages.unwrap_or(shares.wages),
            StatutoryType::PfAccount
            | StatutoryType::EdliContribution
            | StatutoryType::AdminCharges
            | StatutoryType::EmployeeStateInsurance
            | StatutoryType::ProfessionalTax
            | StatutoryType::NpsTier1
            | StatutoryType::NpsTier2
            | StatutoryType::IncomeTax => shares.wages,
        },
        working: shares.working,
    }))
}

/// How the employee is paid, from the earnings worked so far. `esi` is the ESI pay head, whose
/// wages a rate a day must be part of to say anything of the daily wage.
fn esi_pay(esi: &PayHead, input: &PayInput<'_>, worked: &BTreeMap<LedgerId, Paise>) -> EsiPay {
    let in_wages = |id: LedgerId| match &esi.calculation {
        Calculation::Statutory { compute } | Calculation::Computed { compute, .. } => match compute
        {
            ComputeOn::CurrentEarningsTotal => true,
            ComputeOn::Formula { add, .. } => add.contains(&id),
            ComputeOn::PfGross => false,
        },
        Calculation::FlatRate
        | Calculation::UserDefined
        | Calculation::OnAttendance { .. }
        | Calculation::OnProduction { .. }
        | Calculation::IncomeTaxSlab => false,
    };
    let mut other = false;
    // The least rate a day, while every day paid is paid by one that the wages count.
    let mut a_day: Option<Paise> = None;
    let mut by_the_day = true;
    for l in &input.details.lines {
        let Some(h) = input
            .heads
            .get(&l.pay_head)
            .filter(|h| h.kind == PayHeadType::Earnings)
        else {
            continue;
        };
        let monthly = match &h.calculation {
            Calculation::FlatRate
            | Calculation::Computed { .. }
            | Calculation::OnAttendance {
                period: CalcPeriod::Months,
                ..
            } => h.income == IncomeType::Fixed,
            Calculation::OnAttendance {
                period: CalcPeriod::Days,
                ..
            }
            | Calculation::UserDefined
            | Calculation::OnProduction { .. }
            | Calculation::Statutory { .. }
            | Calculation::IncomeTaxSlab => false,
        };
        // A head that is not a fixed monthly rate, or not worked yet, matters unless it paid
        // nothing.
        let paid = worked.get(&l.pay_head);
        other |= paid.is_none() || !monthly && paid.is_some_and(|a| !a.is_zero());
        if paid.is_some_and(|a| a.is_zero()) {
            continue;
        }
        match (&h.calculation, l.rate) {
            (
                Calculation::OnAttendance {
                    period: CalcPeriod::Days,
                    ..
                },
                Some(rate),
            ) if paid.is_some() && in_wages(l.pay_head) => {
                a_day = Some(a_day.map_or(rate, |least| least.min(rate)));
            }
            (Calculation::Computed { .. }, _) if paid.is_some() => {}
            (
                Calculation::OnAttendance { .. }
                | Calculation::Computed { .. }
                | Calculation::FlatRate
                | Calculation::UserDefined
                | Calculation::OnProduction { .. }
                | Calculation::Statutory { .. }
                | Calculation::IncomeTaxSlab,
                _,
            ) => by_the_day = false,
        }
    }
    match (other, a_day.filter(|_| by_the_day)) {
        (true, Some(rate)) => EsiPay::Daily(rate),
        (true, None) => EsiPay::Other,
        (false, _) => EsiPay::Monthly,
    }
}

fn esi_amount(
    head: &PayHead,
    base: Paise,
    full_base: Paise,
    input: &PayInput<'_>,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let e = input.employee;
    let s = match esi_shares(&EsiInput {
        wages: base,
        full_wages: full_base,
        from: input.from,
        days: days_in_month(input.from),
        disabled: e.esi.disabled,
        registered: !e.esi.esi_number.trim().is_empty(),
        pay: esi_pay(head, input, worked),
        rates_since: e.joined.max(input.details.from),
        covered_earlier: input.statutory.esi_covered_earlier,
    })? {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(Outcome::Value(StatutoryAmount {
        amount: if employer(head) {
            s.employer
        } else {
            s.employee
        },
        wages: s.wages,
        working: s.working,
    }))
}

fn pt_amount(base: Paise, input: &PayInput<'_>) -> Outcome<StatutoryAmount> {
    let e = input.employee;
    let whole_month = e.resigned.is_none_or(|r| r >= input.to);
    professional_tax(&PtInput {
        state: e.pt_state,
        wages: base,
        from: input.from,
        whole_month,
        gender: e.gender,
    })
    .map(|a| StatutoryAmount {
        amount: a.tax,
        wages: base,
        working: format!("slab {}", a.slab),
    })
}

/// The month's income tax on salary, worked when the income tax pay head is reached: every
/// earning must be worked before it.
///
/// # Errors
/// [`PayrollError`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "each refusal names the case the tax computation does not cover"
)]
pub fn income_tax(
    head: &PayHead,
    input: &PayInput<'_>,
    lines: &[PayLine],
    earnings: Paise,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let what = "Income Tax";
    let e = input.employee;
    let position = input
        .details
        .lines
        .iter()
        .position(|l| l.pay_head == head.ledger);
    for (i, l) in input.details.lines.iter().enumerate() {
        let Some(h) = input.heads.get(&l.pay_head) else {
            continue;
        };
        let after = position.is_some_and(|p| i > p);
        let problem = match h.kind {
            PayHeadType::Earnings | PayHeadType::Reimbursements
                if h.tax_component == TaxComponent::OnDuty && !after =>
            {
                None
            }
            PayHeadType::Earnings if !h.taxable => Some(
                "an earning marked not taxable (exemptions are not built); an allowance spent in full on travel or conveyance on duty has an income tax component of its own in the pay head",
            ),
            PayHeadType::Earnings if after => {
                Some("an earning listed after the income tax pay head; list income tax last")
            }
            PayHeadType::Reimbursements => Some(
                "a reimbursement (its tax treatment is not built); one of travel or conveyance on duty, listed before the income tax pay head, has an income tax component of its own in the pay head",
            ),
            PayHeadType::EmployerStatutoryContributions if after && employer_nps(h) => Some(
                "an employer NPS contribution listed after the income tax pay head; list income tax last",
            ),
            PayHeadType::EmployerStatutoryContributions
                if employer_nps(h) && h.calculation == Calculation::UserDefined =>
            {
                Some(
                    "an employer NPS contribution typed in its own voucher, which the salary's tax cannot see; give the pay head slabs",
                )
            }
            PayHeadType::EmployeeStatutoryDeductions
                if after && h.statutory == Some(StatutoryType::ProfessionalTax) =>
            {
                Some("professional tax listed after the income tax pay head; list income tax last")
            }
            PayHeadType::Earnings
            | PayHeadType::Deductions
            | PayHeadType::LoansAndAdvances
            | PayHeadType::EmployeeStatutoryDeductions
            | PayHeadType::EmployerStatutoryContributions
            | PayHeadType::EmployerOtherCharges
            | PayHeadType::Gratuity
            | PayHeadType::NotApplicable => None,
        };
        if let Some(p) = problem {
            return Ok(Outcome::unsupported(
                what,
                format!("the salary details hold {p}"),
            ));
        }
    }
    let to_date = &input.statutory.tax_to_date;
    if let Some(month) = to_date.skipped {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "no salary voucher is posted for {} for {} {}, after an earlier month that has one: the year's salary and tax would leave that month out; post it first",
                e.name,
                month.month(),
                month.year()
            ),
        ));
    }
    let projection = project(input, lines)?;
    let mut pt_this_month = Paise::ZERO;
    let mut nps = NpsInput {
        contribution_to_date: to_date.employer_nps,
        contribution_projected: projection.nps,
        salary_to_date: to_date.nps_salary,
        salary_projected: projection.nps_salary,
        employer_pf: input.details.lines.iter().any(|l| {
            input.heads.get(&l.pay_head).is_some_and(|h| {
                employer(h)
                    && matches!(
                        h.statutory,
                        Some(StatutoryType::PfAccount | StatutoryType::EpsAccount)
                    )
            })
        }),
        government: to_date.government_employer,
        ..NpsInput::default()
    };
    let mut on_duty = Paise::ZERO;
    // Earnings whose tax is deducted in the month they are paid.
    let mut in_month = Paise::ZERO;
    for l in lines {
        let Some(h) = input.heads.get(&l.pay_head) else {
            continue;
        };
        if employer_nps(h) {
            nps.contribution_this_month = nps.contribution_this_month.checked_add(l.amount)?;
        }
        if h.kind == PayHeadType::Earnings && h.nps_salary {
            nps.salary_this_month = nps.salary_this_month.checked_add(l.amount)?;
        }
        if h.kind.is_earning() && h.tax_component == TaxComponent::OnDuty {
            on_duty = on_duty.checked_add(l.amount)?;
        }
        if h.taxed() && h.tax_basis == TaxBasis::ActualInMonth {
            in_month = in_month.checked_add(l.amount)?;
        }
        if h.statutory == Some(StatutoryType::ProfessionalTax) {
            pt_this_month = pt_this_month.checked_add(l.amount)?;
        }
    }
    // What is spent on duty is not income.
    let earnings = earnings.checked_sub(on_duty)?;
    let year = tax_year(input.from);
    let (mut previous_salary, mut previous_tax) = (Paise::ZERO, Paise::ZERO);
    for p in e.previous_employment.iter().filter(|p| p.tax_year == year) {
        previous_salary = previous_salary.checked_add(p.salary)?;
        previous_tax = previous_tax.checked_add(p.tax_deducted)?;
    }
    let tax_input = TaxInput {
        regime: e.tax_regime,
        resident: e.resident,
        pan_furnished: e.pan.furnished(),
        date_of_birth: e.date_of_birth,
        month: input.from,
        salary_to_date: to_date.salary,
        salary_this_month: earnings,
        projected: projection.pay,
        leaving: e.resigned,
        previous_salary,
        professional_tax: to_date
            .professional_tax
            .checked_add(pt_this_month)?
            .checked_add(projection.professional_tax)?,
        tax_to_date: to_date.tax_deducted,
        previous_tax,
        nps,
    };
    let mut relief = Relief {
        rent_exempt: Paise::ZERO,
        declared: e.tax_claims.declared(year).copied().unwrap_or_default(),
    };
    if e.tax_regime == TaxRegime::Regular {
        let mut months = to_date.rent_months.clone();
        months.push(RentMonth::of(input.from, lines, input.heads)?);
        months.extend(projection.rent_months);
        relief.rent_exempt = match rent_exempt(e, &months)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
    }
    let w = match monthly_tds_with(&tax_input, &relief)? {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let deducted = to_date.tax_deducted.checked_add(previous_tax)?;
    let mut monthly = w.monthly;
    let mut working = tax_working(&w, deducted);
    if !in_month.is_zero() {
        let without = TaxInput {
            salary_this_month: earnings.checked_sub(in_month)?,
            ..tax_input
        };
        let without = match monthly_tds_with(&without, &relief)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let added = w.annual.checked_sub(without.annual)?;
        monthly = in_month_tax(&without, added, deducted)?;
        let _ = write!(
            working,
            "; of it {} is the tax on {} deducted in this month",
            added.to_rupees(),
            in_month.to_rupees()
        );
    }
    let amount = round(monthly, head.rounding)?;
    if projection.held_at_current {
        working.push_str(
            "; pay by the day, by production or typed in the voucher is taken at this month's amount for the months left",
        );
    }
    if let Some(month) = to_date.uncounted_from {
        let _ = write!(
            working,
            "; no salary is posted for the months from {} {}, which are not counted",
            month.month(),
            month.year()
        );
    }
    Ok(Outcome::Value(StatutoryAmount {
        amount,
        wages: w.total_income,
        working,
    }))
}

/// The month's deduction when `added` of the year's tax, on earnings paid this month, is deducted
/// in it: the rest of the year's tax less what is `deducted`, over this month and the months left,
/// and the added tax whole. A rest already over-deducted is set against the added tax first.
fn in_month_tax(
    without: &TaxWorking,
    added: Paise,
    deducted: Paise,
) -> Result<Decimal, PayrollError> {
    let rest = without.annual.checked_sub(deducted)?;
    if rest.get() < 0 {
        return Ok(rest.checked_add(added)?.max(Paise::ZERO).to_rupees());
    }
    // `without.monthly` is the rest over the months, worked by the same rule.
    without
        .monthly
        .checked_add(added.to_rupees())
        .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))
}

/// The year's computation in words.
fn tax_working(w: &TaxWorking, deducted: Paise) -> String {
    let part = |amount: Paise, before: &str, after: &str| {
        if amount.is_zero() {
            String::new()
        } else {
            format!("{before}{}{after}", amount.to_rupees())
        }
    };
    format!(
        "estimated salary {}{}{} less standard deduction {}{}{}{}{} = total income {}; tax {} less rebate {}{}{} plus cess {} = {} for the year; less {} deducted, over {} months",
        w.gross.to_rupees(),
        part(
            w.employer_nps,
            " (employer's NPS contribution ",
            " included)"
        ),
        part(w.rent_exempt, " less house rent allowance exempt ", ""),
        w.standard_deduction.to_rupees(),
        part(w.professional_tax, " and professional tax ", ""),
        part(w.house_property_loss, " and house property loss ", ""),
        part(w.nps_deduction, " and NPS deduction ", ""),
        part(w.declared_deductions, " and declared deductions ", ""),
        w.total_income.to_rupees(),
        w.tax.to_rupees(),
        w.rebate.to_rupees(),
        part(w.surcharge, " plus surcharge ", ""),
        part(w.marginal_relief, " (after marginal relief ", ")"),
        w.cess.to_rupees(),
        w.annual.to_rupees(),
        deducted.to_rupees(),
        u16::from(w.months_left) + 1
    )
}
