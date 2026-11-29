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
//! Not built (Unsupported): wage months before June 2026 (the first whole month under the 2026
//! rules; the rounding rule in force before 8-5-2026 was not read); an employee whose average
//! daily wage is Rs 176 or less (the exemption is on the ESIC page but not in the rules read);
//! an employee with an ESI number whose wages are above the ceiling (the repealed ESI Act s.2(9)
//! kept such employees covered to the end of the contribution period; the Code's equivalent was
//! not found).

use ledgerly_core::{Date, Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};
use time::macros::date;

use crate::error::PayrollError;

/// First wage month Ledgerly works ESI for.
pub const ESI_FROM: Date = date!(2026 - 06 - 01);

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
}

fn overflow() -> PayrollError {
    PayrollError::Money(ledgerly_core::MoneyError::Overflow)
}

fn up_to_rupee(v: Decimal) -> Result<Paise, PayrollError> {
    let up = v.ceil();
    Ok(round_rupees_to_paise(up, RoundingRule::HalfUpToPaise)?)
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
    let ceiling = if input.disabled {
        Paise::new(25_000_00)
    } else {
        Paise::new(21_000_00)
    };
    if input.wages > ceiling {
        if input.registered {
            return Ok(Outcome::unsupported(
                what,
                "wages are above the ESI ceiling for an employee with an ESI number; the rule on staying covered to the end of the contribution period was not found in the Code",
            ));
        }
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
    let wages = input.wages.to_rupees();
    if input.days == 0 {
        return Err(PayrollError::invalid("days", "a month has days"));
    }
    let daily = wages
        .checked_div(Decimal::from(input.days))
        .ok_or_else(overflow)?;
    if input.wages.get() > 0 && daily <= Decimal::from(176_u8) {
        return Ok(Outcome::unsupported(
            what,
            "the average daily wage is Rs 176 or less; the exemption from the employee's share is on ESIC's page but not in the rules read",
        ));
    }
    let share = |rate: Decimal| {
        wages
            .checked_mul(rate)
            .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
            .ok_or_else(overflow)
    };
    let insured = up_to_rupee(share(Decimal::new(75, 2))?)?;
    let by_employer = up_to_rupee(share(Decimal::new(325, 2))?)?;
    Ok(Outcome::Value(EsiShares {
        wages: input.wages,
        covered: true,
        employee: insured,
        employer: by_employer,
        working: format!(
            "employee 0.75% and employer 3.25% of {wages}, each to the next higher rupee (rule 19)"
        ),
    }))
}
