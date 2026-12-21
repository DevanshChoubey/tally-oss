//! Employees' State Insurance: the employee's and the employer's contribution for one wage
//! month.
//!
//! Sources, all read 2026-11-30:
//! * Social Security (Central) Rules 2026, G.S.R. 344(E) of 8-5-2026, in force on publication:
//!   rule 19, employer 3.25% and employee 0.75% of wages, each rounded to the next higher rupee;
//!   rule 2(g), average daily wages.
//! * ESIC, "Coverage" (<https://esic.gov.in/coverage>): wage ceiling Rs 21,000 a month from
//!   1-1-2017 (Rs 25,000 for a person with disability), continued by Code on Social Security
//!   2020 s.164(2)(a).
//! * ESIC, "Contribution" (<https://esic.gov.in/contribution>): employees whose average daily
//!   wage is up to Rs 176 are exempt from their share; contribution periods April–September and
//!   October–March.
//!
//! Opened 2026-12-21, on the Ministry of Labour's site:
//! * Code on Social Security 2020
//!   (<https://www.labour.gov.in/static/uploads/2025/07/b0620548445580767b5c0d18c95c26f7.pdf>):
//!   s.2(26), for ESI an employee is one drawing wages up to the ceiling notified; s.2(31), an
//!   "exempted employee" is one whose wage the Central Government notifies and who is not liable
//!   to pay the employee's contribution.
//! * Social Security (Central) Rules 2026, G.S.R. 344(E)
//!   (<https://www.labour.gov.in/static/uploads/2026/05/49aa9b62c2125499c37399b90e969d67.pdf>):
//!   rule 2(h), average daily wages during a wage period: on a time rate, the wage for the complete
//!   wage period had every working day been worked, divided by 26 when monthly rated; on any other
//!   basis, the wages earned divided by the days worked; rule 19 as above.
//! * "Compilation of FAQs on Four Labour Codes & Central Rules (as on 25.10.2026)"
//!   (<https://www.labour.gov.in/static/uploads/2026/11/da640b1558a315e81e22ce5ac12f463f.pdf>):
//!   FAQ 124, does ESIC coverage continue when wages exceed Rs 21,000: "Contribution is payable
//!   till end of Contribution Period, once the wages exceed ceiling limit"; FAQ 123, contribution is
//!   payable on wages as the Code defines them (no limit to the ceiling is given).
//!
//! The Rs 176 of the exemption is ESIC's own page above; the notification under s.2(31) was not
//! opened (esic.gov.in refused the connection on 2026-12-21).
//!
//! Not built (Unsupported): wage months before June 2026 (the first whole month under the 2026
//! rules; the rounding rule in force before 8-5-2026 was not read); low wages whose average daily
//! wage cannot be told (piece rates, daily rates, part months); wages above the ceiling when
//! nothing shows whether they were within it at the start of the contribution period.

use ledgerly_core::{Date, Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};
use time::macros::date;

use crate::error::PayrollError;

/// First wage month Ledgerly works ESI for.
pub const ESI_FROM: Date = date!(2026 - 06 - 01);

/// The ESI wage ceiling a month, higher for a person with disability.
pub fn esi_ceiling(disabled: bool) -> Paise {
    if disabled {
        Paise::new(25_000_00)
    } else {
        Paise::new(21_000_00)
    }
}

/// First day of the contribution period holding `on` (April to September, October to March);
/// `None` for a date the calendar cannot hold.
pub fn contribution_period_start(on: Date) -> Option<Date> {
    let (year, month) = match u8::from(on.month()) {
        4..=9 => (on.year(), time::Month::April),
        10..=12 => (on.year(), time::Month::October),
        _ => (on.year().checked_sub(1)?, time::Month::October),
    };
    Date::from_calendar_date(year, month, 1).ok()
}

/// What the month's wages say about the employee's rate of pay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EsiPay {
    /// Fixed monthly rates, paid for the whole month.
    FullMonth,
    /// Fixed monthly rates, paid for part of the month.
    PartMonth,
    /// Anything else (piece rates, daily rates, typed or variable pay).
    Other,
}

/// One employee's ESI for one wage month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EsiShares {
    /// The wages it was worked on.
    pub wages: Paise,
    /// Whether the employee is covered this month.
    pub covered: bool,
    /// The employee's contribution.
    pub employee: Paise,
    /// The employer's contribution.
    pub employer: Paise,
    /// How it was worked out.
    pub working: String,
}

/// What [`esi_shares`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EsiInput {
    /// The ESI wages for the month.
    pub wages: Paise,
    /// First day of the wage month.
    pub from: Date,
    /// Days in the wage month (for the average daily wage).
    pub days: u8,
    /// A person with disability.
    pub disabled: bool,
    /// Whether the employee has an ESI number on record.
    pub registered: bool,
    /// What the wages say about the rate of pay.
    pub pay: EsiPay,
    /// Whether these rates of pay were in force, and the employee employed, on the first day of
    /// the month.
    pub from_first_day: bool,
    /// Whether the employee was covered in an earlier month of the contribution period; `None`
    /// when no earlier month is recorded.
    pub covered_earlier: Option<bool>,
}

fn overflow() -> PayrollError {
    PayrollError::Money(ledgerly_core::MoneyError::Overflow)
}

fn up_to_rupee(v: Decimal) -> Result<Paise, PayrollError> {
    let up = v.ceil();
    Ok(round_rupees_to_paise(up, RoundingRule::HalfUpToPaise)?)
}

/// Whether an employee whose wages are above the ceiling is covered, or why it cannot be said.
fn covered_above(input: &EsiInput) -> Result<bool, &'static str> {
    match input.covered_earlier {
        // Within the ceiling earlier in the period: covered to its end.
        Some(covered) => Ok(covered),
        None if !input.registered => Ok(false),
        // The period's first month at fixed rates in force from its first day: the wages were
        // above the ceiling at the beginning of the period, not after it.
        None if input.from_first_day
            && input.pay != EsiPay::Other
            && contribution_period_start(input.from) == Some(input.from) =>
        {
            Ok(false)
        }
        None => Err(
            "wages are above the ESI ceiling for an employee with an ESI number, and nothing recorded shows whether they were within it when the contribution period began; enter the period's earlier salary, or take the ESI number off an employee who is not covered",
        ),
    }
}

/// Whether the employee's own share is exempt, or why it cannot be said.
fn exempt(input: &EsiInput, wages: Decimal) -> Result<Result<bool, &'static str>, PayrollError> {
    let limit = Decimal::from(176_u8);
    let over = |days: u8| {
        limit
            .checked_mul(Decimal::from(days))
            .map(|most| wages > most)
            .ok_or_else(overflow)
    };
    if input.wages.is_zero() {
        return Ok(Ok(false));
    }
    match input.pay {
        EsiPay::FullMonth => Ok(Ok(!over(26)?)),
        // The whole month's wages are no less than these.
        EsiPay::PartMonth if over(26)? => Ok(Ok(false)),
        // No count of days worked is more than the month's.
        EsiPay::Other if over(input.days)? => Ok(Ok(false)),
        EsiPay::PartMonth | EsiPay::Other => Ok(Err(
            "the average daily wage may be Rs 176 or less, when the employee's share is exempt, and the month's pay does not show the wage for a complete month at a fixed rate",
        )),
    }
}

/// One employee's ESI for one wage month.
///
/// # Errors
/// [`PayrollError`] on overflow or negative wages.
pub fn esi_shares(input: &EsiInput) -> Result<Outcome<EsiShares>, PayrollError> {
    let what = "Employee State Insurance";
    if input.from < ESI_FROM {
        return Ok(Outcome::unsupported(
            what,
            "Ledgerly works ESI from the June 2026 wage month (Social Security (Central) Rules 2026, in force 8-5-2026)",
        ));
    }
    if input.wages.get() < 0 {
        return Err(PayrollError::invalid(
            "ESI wages",
            "wages cannot be negative",
        ));
    }
    if input.days == 0 {
        return Err(PayrollError::invalid("days", "a month has days"));
    }
    let ceiling = esi_ceiling(input.disabled);
    let above = input.wages > ceiling;
    if above {
        match covered_above(input) {
            Ok(true) => {}
            Ok(false) => {
                return Ok(Outcome::Value(EsiShares {
                    wages: input.wages,
                    covered: false,
                    employee: Paise::ZERO,
                    employer: Paise::ZERO,
                    working: format!(
                        "wages {} above the ceiling {}: not covered",
                        input.wages.to_rupees(),
                        ceiling.to_rupees()
                    ),
                }));
            }
            Err(reason) => return Ok(Outcome::unsupported(what, reason)),
        }
    }
    let wages = input.wages.to_rupees();
    let exempt = match exempt(input, wages)? {
        Ok(e) => e,
        Err(reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    let share = |rate: Decimal| {
        wages
            .checked_mul(rate)
            .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
            .ok_or_else(overflow)
    };
    let insured = if exempt {
        Paise::ZERO
    } else {
        up_to_rupee(share(Decimal::new(75, 2))?)?
    };
    let by_employer = up_to_rupee(share(Decimal::new(325, 2))?)?;
    Ok(Outcome::Value(EsiShares {
        wages: input.wages,
        covered: true,
        employee: insured,
        employer: by_employer,
        working: format!(
            "employee {} and employer 3.25% of {wages}, each to the next higher rupee{}",
            if exempt {
                "nil (average daily wage up to Rs 176)"
            } else {
                "0.75%"
            },
            if above {
                "; above the ceiling, covered to the end of the contribution period"
            } else {
                ""
            }
        ),
    }))
}
