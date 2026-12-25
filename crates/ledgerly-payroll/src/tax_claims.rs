//! What an employee in the regular regime claims against the tax on salary: the rent paid, for
//! the exemption of house rent allowance, and the year's deductions and house property loss.
//!
//! The employer estimates the income with the claims it holds evidence of (Income-tax Act 2025
//! s.392(5)(b)) and takes a loss from house property into account (s.392(4)(a)(iii) and (b)(i)).
//! None of them counts under s.202(1) (s.202(2)(a)(i) and (xii), and (b)(ii)).
//!
//! * House rent allowance (Schedule III Table Sl. 11, Rule 279): exempt to the least of the
//!   allowance received, the rent paid less 10% of salary, and 50% of salary for a home in
//!   Mumbai, Kolkata, Delhi, Chennai, Hyderabad, Pune, Ahmedabad or Bengaluru, else 40%, for the
//!   relevant period. Salary is basic pay with the dearness allowance the terms of employment
//!   count ([`crate::masters::PayHead::nps_salary`]). It is worked month by month, as ICAI's
//!   worked example splits the year wherever a figure changes. For 2025-26 the 1962 Rules' list
//!   of cities was not read, so the exemption is refused.
//! * s.123: the sums in Schedule XV up to 1,50,000 (the 1961 Act's s.80C with s.80CCE).
//! * s.124(3): the employee's own NPS contribution up to 50,000, not counted in s.123 too
//!   (s.80CCD(1B)).
//! * s.126: health insurance of the family up to 25,000 and of the parents up to 25,000, each
//!   50,000 where a senior citizen is insured or treated (s.80D).
//! * s.129: interest on an education loan, without a limit (s.80E).
//! * s.109(1)(b): a loss from house property up to 2,00,000 (s.71(3A)).
//!
//! Sources, read 2026-12-25: the Gazette print of the Act as enacted
//! (resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf); for Rule 279, ICAI's unit on
//! salaries for 2026-27 (resource.cdn.icai.org/93396bos-aps5909-ch3u1.pdf, 3.26 to 3.27 and
//! 3.133 to 3.134); for 2025-26 ICAI's chapters 7 and 8
//! (resource.cdn.icai.org/88217bos-aps2299-m1-ch7.pdf and 88218bos-aps2299-m1-ch8.pdf).

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};

use crate::compute::{PayLine, days_in_month, div, mul};
use crate::error::PayrollError;
use crate::income_tax::tax_year;
use crate::masters::{Employee, PayHead, TaxComponent};

/// Where the rented home is: Rule 279 names eight cities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RentCity {
    /// Mumbai.
    Mumbai,
    /// Kolkata.
    Kolkata,
    /// Delhi.
    Delhi,
    /// Chennai.
    Chennai,
    /// Hyderabad.
    Hyderabad,
    /// Pune.
    Pune,
    /// Ahmedabad.
    Ahmedabad,
    /// Bengaluru.
    Bengaluru,
    /// Any other place.
    Other,
}

impl RentCity {
    /// The percentage of salary the exemption is limited to (Rule 279).
    fn percent(self) -> i64 {
        match self {
            Self::Mumbai
            | Self::Kolkata
            | Self::Delhi
            | Self::Chennai
            | Self::Hyderabad
            | Self::Pune
            | Self::Ahmedabad
            | Self::Bengaluru => 50,
            Self::Other => 40,
        }
    }
}

/// The rent paid each month from a date, until the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentPaid {
    /// The first of the month it is paid from.
    pub from: Date,
    /// The rent of a month; zero ends an earlier rent.
    pub monthly: Paise,
    /// Where the home is.
    pub city: RentCity,
}

/// A tax year's deductions and house property loss, as the employer accepts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxDeclaration {
    /// The tax year, by the calendar year it starts in (2026 for 2026-27).
    pub tax_year: i32,
    /// Sums under s.123, the employee's provident fund deducted here included.
    pub investments: Paise,
    /// The employee's own NPS contribution under s.124(3), not counted in `investments`.
    pub own_nps: Paise,
    /// Health insurance of the employee, spouse and dependent children (s.126).
    pub health_family: Paise,
    /// Whether a senior citizen is among them.
    pub family_senior: bool,
    /// Health insurance of the parents (s.126).
    pub health_parents: Paise,
    /// Whether a parent is a senior citizen.
    pub parents_senior: bool,
    /// Interest paid on an education loan (s.129).
    pub education_loan: Paise,
    /// The loss from house property, a positive amount.
    pub house_property_loss: Paise,
}

/// Everything an employee claims.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxClaims {
    /// One for each tax year.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declarations: Vec<TaxDeclaration>,
    /// The rents, each from its date.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rents: Vec<RentPaid>,
}

impl TaxClaims {
    /// Whether nothing is claimed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty() && self.rents.is_empty()
    }

    /// The declaration for a tax year.
    #[must_use]
    pub fn declared(&self, tax_year: i32) -> Option<&TaxDeclaration> {
        self.declarations.iter().find(|d| d.tax_year == tax_year)
    }

    /// The rent paid in the month that starts on `month`.
    fn rent(&self, month: Date) -> Option<&RentPaid> {
        self.rents
            .iter()
            .filter(|r| r.from <= month)
            .max_by_key(|r| r.from)
            .filter(|r| !r.monthly.is_zero())
    }

    /// Why the claims cannot be stored; `None` when they can.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        for (i, d) in self.declarations.iter().enumerate() {
            if self
                .declarations
                .iter()
                .skip(i + 1)
                .any(|o| o.tax_year == d.tax_year)
            {
                return Some(format!(
                    "the deductions of the tax year that starts in {} are declared twice",
                    d.tax_year
                ));
            }
            let amounts = [
                d.investments,
                d.own_nps,
                d.health_family,
                d.health_parents,
                d.education_loan,
                d.house_property_loss,
            ];
            if amounts.iter().any(|a| a.get() < 0) {
                return Some("a declared deduction or loss cannot be negative".to_owned());
            }
        }
        for (i, r) in self.rents.iter().enumerate() {
            if r.from.day() != 1 {
                return Some(format!(
                    "the rent from {} does not start on the first of a month; a part month's rent is not built",
                    r.from
                ));
            }
            if r.monthly.get() < 0 {
                return Some("the rent cannot be negative".to_owned());
            }
            if self.rents.iter().skip(i + 1).any(|o| o.from == r.from) {
                return Some(format!("two rents start on {}", r.from));
            }
        }
        None
    }
}

/// A month's house rent allowance and the salary its exemption is limited by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentMonth {
    /// The first of the month.
    pub month: Date,
    /// House rent allowance received.
    pub received: Paise,
    /// Basic pay and dearness allowance.
    pub salary: Paise,
}

impl RentMonth {
    /// The month's figures from the pay heads worked.
    ///
    /// # Errors
    /// [`PayrollError`] on overflow.
    pub fn of(
        month: Date,
        lines: &[PayLine],
        heads: &BTreeMap<LedgerId, PayHead>,
    ) -> Result<Self, PayrollError> {
        let mut out = Self {
            month,
            received: Paise::ZERO,
            salary: Paise::ZERO,
        };
        for l in lines {
            let Some(h) = heads.get(&l.pay_head).filter(|h| h.kind.is_earning()) else {
                continue;
            };
            if h.tax_component == TaxComponent::HouseRent {
                out.received = out.received.checked_add(l.amount)?;
            }
            if h.nps_salary {
                out.salary = out.salary.checked_add(l.amount)?;
            }
        }
        Ok(out)
    }
}

fn percent(of: Decimal, rate: i64) -> Result<Decimal, PayrollError> {
    div(mul(of, Decimal::from(rate))?, Decimal::ONE_HUNDRED)
}

/// The part of the month the employee is employed in, by days.
fn employed_part(e: &Employee, month: Date) -> Result<Decimal, PayrollError> {
    let days = days_in_month(month);
    let same_month = |d: Date| (d.year(), d.month()) == (month.year(), month.month());
    let first = if same_month(e.joined) {
        e.joined.day()
    } else {
        1
    };
    let last = e
        .resigned
        .filter(|r| same_month(*r))
        .map_or(days, |r| r.day());
    div(
        Decimal::from((last + 1).saturating_sub(first)),
        Decimal::from(days),
    )
}

/// The house rent allowance exempt over `months` for an employee in the regular regime.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn rent_exempt(e: &Employee, months: &[RentMonth]) -> Result<Outcome<Paise>, PayrollError> {
    let what = "Income Tax";
    let mut exempt = Paise::ZERO;
    for m in months.iter().filter(|m| m.received.get() > 0) {
        let Some(rent) = e.tax_claims.rent(m.month) else {
            continue;
        };
        if tax_year(m.month) != 2026 {
            return Ok(Outcome::unsupported(
                what,
                "the exemption of house rent allowance is worked for the tax year 2026-27 only; the list of cities of the earlier rule was not read",
            ));
        }
        if m.salary.is_zero() {
            return Ok(Outcome::unsupported(
                what,
                "the exemption of house rent allowance is limited by basic pay and dearness allowance, and no earning is marked as one; mark them in their pay heads",
            ));
        }
        let salary = m.salary.to_rupees();
        let paid = mul(rent.monthly.to_rupees(), employed_part(e, m.month)?)?;
        let above_tenth = paid
            .checked_sub(percent(salary, 10)?)
            .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))?;
        let least = m
            .received
            .to_rupees()
            .min(above_tenth)
            .min(percent(salary, rent.city.percent())?)
            .max(Decimal::ZERO);
        exempt = exempt.checked_add(round_rupees_to_paise(least, RoundingRule::HalfUpToPaise)?)?;
    }
    Ok(Outcome::Value(exempt))
}

/// What is claimed against the year's income, before the law's limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Relief {
    /// House rent allowance exempt ([`rent_exempt`]).
    pub rent_exempt: Paise,
    /// The year's declaration.
    pub declared: TaxDeclaration,
}

impl Relief {
    /// The deductions of Chapter VIII within their limits.
    ///
    /// # Errors
    /// [`PayrollError`] on overflow.
    pub fn deductions(&self) -> Result<Paise, PayrollError> {
        let d = &self.declared;
        let up_to = |a: Paise, rupees: i64| a.min(Paise::new(rupees * 100));
        let health = |senior: bool| if senior { 50_000 } else { 25_000 };
        let mut total = d.education_loan;
        for part in [
            up_to(d.investments, 1_50_000),
            up_to(d.own_nps, 50_000),
            up_to(d.health_family, health(d.family_senior)),
            up_to(d.health_parents, health(d.parents_senior)),
        ] {
            total = total.checked_add(part)?;
        }
        Ok(total)
    }

    /// The loss from house property set off against salary.
    #[must_use]
    pub fn house_loss(&self) -> Paise {
        self.declared
            .house_property_loss
            .min(Paise::new(2_00_000_00))
    }
}
