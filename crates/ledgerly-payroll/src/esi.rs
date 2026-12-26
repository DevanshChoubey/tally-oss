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
//!   s.2(88), wages are what would be payable "if the terms of employment, express or implied,
//!   were fulfilled", so the ceiling is tested on the monthly rate and not on pay after absence;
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
//! The Rs 176 of the exemption is ESIC's own page above, as it stood on 2026-11-30. An exempted
//! employee is one whose wage the Central Government notifies (s.2(31)). The 1950 Rules, which held
//! the exemption, are superseded by the Rules of 8-5-2026, which have none. The Ministry's
//! "Additional FAQs on Four Labour Codes & Central Rules"
//! (<https://www.labour.gov.in/static/uploads/2026/12/c04cb2d8b2c5c0cf867ffa37f23f7f43.pdf>, FAQ 3,
//! read 2026-12-26) name a notification of 20-11-2026 for the ceiling, and search summaries one of
//! the same day for the exemption, in force the day after. Neither was found on labour.gov.in, and
//! no official text read says that the exemption held from 8-5-2026 to 20-11-2026. So those months
//! are refused for pay that may be up to Rs 176 a day.
//!
//! Read 2026-12-25: S.O. 2351(E) of 8-5-2026
//! (<https://www.labour.gov.in/static/uploads/2026/05/e10c5bf2f9ba640316b5190a6e7d9300.pdf>), an
//! employee whose wages pass the ceiling after, and not before, the contribution period began stays
//! one for the remainder of it.
//!
//! Not built (Unsupported): wage months before June 2026 (the first whole month under the 2026
//! rules. The 1950 Rules on India Code, <https://indiacode.gov.in/handle/123456789/550565>, round
//! each share to the next higher rupee, but that copy is older than the amendments of 2019, whose
//! words were not read); pay of up to Rs 176 a day before December 2026; low wages whose average daily
//! wage cannot be told (piece rates, daily rates, variable pay); wages above the ceiling when
//! nothing shows whether they were within it at the start of the contribution period.

use ledgerly_core::{Date, Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};
use time::macros::date;

use crate::error::PayrollError;

/// First wage month Ledgerly works ESI for.
pub const ESI_FROM: Date = date!(2026 - 06 - 01);

/// First whole wage month after the exemption of the lowest paid was notified under the Code.
const EXEMPT_FROM: Date = date!(2026 - 12 - 01);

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

/// How the employee is paid, for the average daily wage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EsiPay {
    /// Fixed monthly rates.
    Monthly,
    /// Rates a day, and no pay but what is computed on them: the least of the rates, which the
    /// daily wage is not below.
    Daily(Paise),
    /// Anything else (piece rates, typed or variable pay).
    Other,
}

/// Whether the figures of an earlier month show that the employee was covered in it: `None` when
/// a nil share may be either the exemption or a month mostly absent above the ceiling.
pub fn was_covered(wages: Paise, share: Paise, disabled: bool) -> Option<bool> {
    if !share.is_zero() {
        Some(true)
    } else if wages.is_zero() {
        None
    } else if wages > esi_ceiling(disabled) || wages > Paise::new(176_00 * 31) {
        // Too much for the exemption, so the nil share is an employee not covered.
        Some(false)
    } else {
        None
    }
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
    /// The same wages at the full monthly rates, before any absence: what is payable "if the terms
    /// of employment ... were fulfilled" (s.2(88)).
    pub full_wages: Paise,
    /// First day of the wage month.
    pub from: Date,
    /// Days in the wage month (for the average daily wage).
    pub days: u8,
    /// A person with disability.
    pub disabled: bool,
    /// Whether the employee has an ESI number on record.
    pub registered: bool,
    /// How the employee is paid.
    pub pay: EsiPay,
    /// The day from which the employee has been employed at these rates of pay.
    pub rates_since: Date,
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
    // Fixed rates above the ceiling since the contribution period began: the wages were never
    // within it.
    if input.pay == EsiPay::Monthly
        && contribution_period_start(input.from).is_some_and(|start| input.rates_since <= start)
    {
        return Ok(false);
    }
    match input.covered_earlier {
        // Within the ceiling earlier in the period: covered to its end.
        Some(covered) => Ok(covered),
        None if !input.registered => Ok(false),
        None => Err(
            "wages are above the ESI ceiling for an employee with an ESI number, and nothing recorded shows whether they were within it when the contribution period began; enter the period's earlier salary, or take the ESI number off an employee who is not covered",
        ),
    }
}

/// Whether the employee's own share is exempt, or why it cannot be said.
fn exempt(input: &EsiInput) -> Result<Result<bool, &'static str>, PayrollError> {
    let limit = |days: u8| {
        Decimal::from(176_u8)
            .checked_mul(Decimal::from(days))
            .ok_or_else(overflow)
    };
    match input.pay {
        // Rule 2(h)(i): the wages of the complete month, divided by 26.
        EsiPay::Monthly => Ok(Ok(input.full_wages.to_rupees() <= limit(26)?)),
        EsiPay::Daily(rate) if rate.to_rupees() > limit(1)? => Ok(Ok(false)),
        // Rule 2(h)(ii) divides by the days worked, which are no more than the month's. A monthly
        // rate counts whole: a part of the month pays it for no more than the same part of the
        // days, so its daily wage is no less than the whole rate over the month's days.
        EsiPay::Daily(_) | EsiPay::Other
            if input.full_wages.max(input.wages).to_rupees() > limit(input.days)? =>
        {
            Ok(Ok(false))
        }
        EsiPay::Daily(_) | EsiPay::Other => Ok(Err(
            "the average daily wage may be Rs 176 or less, when the employee's share is exempt; it cannot be told for pay that is not at fixed monthly rates",
        )),
    }
}

/// No contribution on `wages`, for the reason in `working`.
fn nil(wages: Paise, working: String) -> EsiShares {
    EsiShares {
        wages,
        covered: false,
        employee: Paise::ZERO,
        employer: Paise::ZERO,
        working,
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
    if input.wages.is_zero() {
        return Ok(Outcome::Value(nil(
            Paise::ZERO,
            "no wages this month".to_owned(),
        )));
    }
    let ceiling = esi_ceiling(input.disabled);
    let above = input.full_wages > ceiling;
    if above {
        match covered_above(input) {
            Ok(true) => {}
            Ok(false) => {
                let working = format!(
                    "wages {} a month above the ceiling {}: not covered",
                    input.full_wages.to_rupees(),
                    ceiling.to_rupees()
                );
                return Ok(Outcome::Value(nil(input.wages, working)));
            }
            Err(reason) => return Ok(Outcome::unsupported(what, reason)),
        }
    }
    let wages = input.wages.to_rupees();
    let exempt = match exempt(input)? {
        Ok(e) => e,
        Err(reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    if exempt && input.from < EXEMPT_FROM {
        return Ok(Outcome::unsupported(
            what,
            "the average daily wage is Rs 176 or less, and whether such an employee pays a share of their own is not settled for June to November 2026: the Rules of 8-5-2026 have no exemption, and it is reported to have been notified again on 20-11-2026; work this employee's ESI by hand",
        ));
    }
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
