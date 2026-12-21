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

use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Rate};
use serde::{Deserialize, Serialize};

use crate::check::round;
use crate::compute::{PayInput, PayLine, days_in_month};
use crate::error::PayrollError;
use crate::esi::{EsiInput, EsiPay, esi_shares};
use crate::income_tax::{TaxInput, monthly_tds};
use crate::masters::{CalcPeriod, Calculation, IncomeType, PayHead, PayHeadType, StatutoryType};
use crate::pf::{PfInput, pf_shares};
use crate::pt::{PtInput, professional_tax};

/// Income tax already accounted for this tax year, before the month being worked.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxToDate {
    /// Taxable salary paid in earlier months of the tax year.
    pub salary: Paise,
    /// Tax deducted in earlier months.
    pub tax_deducted: Paise,
    /// Professional tax deducted in earlier months.
    pub professional_tax: Paise,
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

fn nil(base: Paise, why: &str) -> Outcome<StatutoryAmount> {
    Outcome::Value(StatutoryAmount {
        amount: Paise::ZERO,
        wages: base,
        working: why.to_owned(),
    })
}

/// The amount of a statutory pay head (other than income tax) on `base`.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn amount(
    head: &PayHead,
    ty: StatutoryType,
    base: Paise,
    input: &PayInput<'_>,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    match ty {
        StatutoryType::PfAccount
        | StatutoryType::EpsAccount
        | StatutoryType::EdliContribution
        | StatutoryType::AdminCharges => pf_amount(head, ty, base, input),
        StatutoryType::EmployeeStateInsurance => esi_amount(head, base, input, worked),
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
                    "no source for the admin charges rate before September 2026 was read",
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
        wages: shares.wages,
        working: shares.working,
    }))
}

/// What the earnings worked so far say about the employee's rate of pay.
fn esi_pay(
    input: &PayInput<'_>,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<EsiPay, PayrollError> {
    let mut pay = EsiPay::FullMonth;
    for l in &input.details.lines {
        let Some(h) = input.heads.get(&l.pay_head) else {
            continue;
        };
        if h.kind != PayHeadType::Earnings {
            continue;
        }
        let Some(amount) = worked.get(&l.pay_head) else {
            return Ok(EsiPay::Other);
        };
        if amount.is_zero() && h.income == IncomeType::Variable {
            continue;
        }
        if h.income != IncomeType::Fixed {
            return Ok(EsiPay::Other);
        }
        match &h.calculation {
            Calculation::FlatRate | Calculation::Computed { .. } => {}
            Calculation::OnAttendance {
                period: CalcPeriod::Months,
                ..
            } => {
                let rate = l.rate.map_or(Decimal::ZERO, Paise::to_rupees);
                let full = round(rate, h.rounding)?;
                if *amount > full {
                    return Ok(EsiPay::Other);
                }
                if *amount < full {
                    pay = EsiPay::PartMonth;
                }
            }
            Calculation::OnAttendance {
                period: CalcPeriod::Days,
                ..
            }
            | Calculation::UserDefined
            | Calculation::OnProduction { .. }
            | Calculation::Statutory { .. }
            | Calculation::IncomeTaxSlab => return Ok(EsiPay::Other),
        }
    }
    let e = input.employee;
    if e.joined > input.from || e.resigned.is_some_and(|r| r < input.to) {
        pay = EsiPay::PartMonth;
    }
    Ok(pay)
}

fn esi_amount(
    head: &PayHead,
    base: Paise,
    input: &PayInput<'_>,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let e = input.employee;
    let s = match esi_shares(&EsiInput {
        wages: base,
        from: input.from,
        days: days_in_month(input.from),
        disabled: e.esi.disabled,
        registered: !e.esi.esi_number.trim().is_empty(),
        pay: esi_pay(input, worked)?,
        from_first_day: e.joined <= input.from && input.details.from <= input.from,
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
    let whole_month = e.joined <= input.from && e.resigned.is_none_or(|r| r >= input.to);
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
    if !e.pan.furnished() {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "{} has not furnished a PAN; the higher rate of deduction without a PAN was not read",
                e.name
            ),
        ));
    }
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
            PayHeadType::Earnings if !h.taxable => {
                Some("an earning marked not taxable (exemptions are not built)")
            }
            PayHeadType::Earnings if after => {
                Some("an earning listed after the income tax pay head; list income tax last")
            }
            PayHeadType::Reimbursements => Some("a reimbursement (its tax treatment is not built)"),
            PayHeadType::EmployerStatutoryContributions
                if matches!(
                    h.statutory,
                    Some(StatutoryType::NpsTier1 | StatutoryType::NpsTier2)
                ) =>
            {
                Some("an employer NPS contribution (its taxation and deduction are not built)")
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
    let mut fixed = Paise::ZERO;
    let mut pt_this_month = Paise::ZERO;
    for l in lines {
        let Some(h) = input.heads.get(&l.pay_head) else {
            continue;
        };
        if h.kind == PayHeadType::Earnings && h.income == IncomeType::Fixed {
            fixed = fixed.checked_add(l.amount)?;
        }
        if h.statutory == Some(StatutoryType::ProfessionalTax) {
            pt_this_month = pt_this_month.checked_add(l.amount)?;
        }
    }
    let year = crate::income_tax::TAX_YEAR.0.year();
    let (mut previous_salary, mut previous_tax) = (Paise::ZERO, Paise::ZERO);
    for p in e.previous_employment.iter().filter(|p| p.tax_year == year) {
        previous_salary = previous_salary.checked_add(p.salary)?;
        previous_tax = previous_tax.checked_add(p.tax_deducted)?;
    }
    let to_date = &input.statutory.tax_to_date;
    let w = match monthly_tds(&TaxInput {
        regime: e.tax_regime,
        resident: e.resident,
        date_of_birth: e.date_of_birth,
        month: input.from,
        salary_to_date: to_date.salary,
        salary_this_month: earnings,
        fixed_this_month: fixed,
        previous_salary,
        professional_tax: to_date.professional_tax.checked_add(pt_this_month)?,
        tax_to_date: to_date.tax_deducted,
        previous_tax,
    })? {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let amount = round(w.monthly, head.rounding)?;
    Ok(Outcome::Value(StatutoryAmount {
        amount,
        wages: w.total_income,
        working: format!(
            "estimated salary {} less standard deduction {}{} = total income {}; tax {} less rebate {} plus cess {} = {} for the year; less {} deducted, over {} months",
            w.gross.to_rupees(),
            w.standard_deduction.to_rupees(),
            if w.professional_tax.is_zero() {
                String::new()
            } else {
                format!(" and professional tax {}", w.professional_tax.to_rupees())
            },
            w.total_income.to_rupees(),
            w.tax.to_rupees(),
            w.rebate.to_rupees(),
            w.cess.to_rupees(),
            w.annual.to_rupees(),
            to_date.tax_deducted.checked_add(previous_tax)?.to_rupees(),
            u16::from(w.months_left) + 1
        ),
    }))
}
