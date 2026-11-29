//! Provident fund: the employee's share, the employer's EPF and EPS shares, EDLI and admin
//! charges, for one member and one wage month.
//!
//! Sources, all read 2026-11-30:
//! * Code on Social Security 2020 (in force 21-11-2025 by S.O. 5319(E)); s.16(1)(a): the
//!   contribution is 10% of wages, or 12% for the establishments the proviso notifies; s.164
//!   repeals the EPF Act and keeps its schemes and notifications in force.
//! * S.O. 5109(E) of 17-09-2026 (Gazette CG-DL-E-17092026-276299): wage ceiling Rs 25,000 a
//!   month from 17-09-2026, superseding S.O. 2702(E); Rs 15,000 until 16-09-2026.
//!   The notification takes effect "from the date of publication ... in the Official
//!   Gazette", and the Gazette issue (No. 4918) is dated Thursday, 17 September 2026.
//! * EPFO, "Wage Ceiling Circular 28.09.2026"
//!   (<https://www.epfo.gov.in/notices/wage-ceiling-circular-28-09-2026/>, PDF
//!   <https://pmvbry-cdn.epfindia.gov.in/wp-content/uploads/2026/09/Wage-Ceiling-Circular-28.09.2026.pdf>):
//!   circular No. Compliance/Enhancement of wage ceiling/2026/E-1345653. The letter is dated
//!   25.09.2026, though the listing says 28.09.2026. It circulates S.O. 5109(E) of 17-09-2026
//!   (Rs 15,000 to Rs 25,000) with the Gazette pages attached.
//! * EPFO, "FAQs on the revised EPF wage ceiling"
//!   (<https://pmvbry-cdn.epfindia.gov.in/wp-content/uploads/2026/09/EPFO_Wage_Ceiling_FAQs.pdf>):
//!   Q13 rates (employee 12%, EPS 8.33%, employer EPF 3.67% = 12% − EPS, EDLI 0.5%, admin
//!   0.5%, admin at least Rs 500 a month for an establishment with a contributing member);
//!   Q7 September 2026 worked as 16/30 of the month at the old ceiling and 14/30 at the new;
//!   the Q13 note that EPS is only for members whose wages did not exceed the ceiling.
//! * EPF Scheme 1952 para 29 (<https://epfo.gov.in/employees-provident-funds-scheme/>):
//!   contributions are rounded to the nearest rupee, 50 paise counting as the next rupee.
//!
//! Not built (Unsupported): wage months before April 2026; admin charges for wage months before
//! September 2026 (no source for the rate in force then was read); a member who joins or leaves
//! the fund, or the pension scheme, inside September 2026 (FAQ Q7 scenarios A and B); members
//! who have reached 58 (the EPS rule for them was not read); contributions on wages above the
//! ceiling.

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};
use time::macros::date;

use crate::error::PayrollError;

/// First wage month Ledgerly works PF for.
pub const PF_FROM: Date = date!(2026 - 04 - 01);
/// First day of the Rs 25,000 wage ceiling: S.O. 5109(E), in force from its publication in
/// the Gazette on 17-09-2026 (EPFO circular E-1345653, listed as of 28.09.2026).
pub const NEW_CEILING_FROM: Date = date!(2026 - 09 - 17);
/// First wage month with a sourced admin charges rate (EPFO FAQ Q7, September 2026).
pub const ADMIN_FROM: Date = date!(2026 - 09 - 01);

fn rs(r: i64) -> Decimal {
    Decimal::from(r)
}

fn d(units: i64, scale: u32) -> Decimal {
    Decimal::new(units, scale)
}

/// The wage ceiling a month for a day.
pub fn wage_ceiling(on: Date) -> Paise {
    if on >= NEW_CEILING_FROM {
        Paise::new(25_000_00)
    } else {
        Paise::new(15_000_00)
    }
}

/// One member's PF for one wage month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PfShares {
    /// The wages contributions are worked on, after the ceiling (to the paisa).
    pub wages: Paise,
    /// The employee's share.
    pub employee: Paise,
    /// The employer's EPS share.
    pub eps: Paise,
    /// The employer's EPF share (the employer's rate less EPS).
    pub employer_epf: Paise,
    /// The member's EDLI contribution before the establishment's rounding.
    pub edli: Paise,
    /// The member's admin charges before the establishment's rounding and minimum, when a
    /// source covers the month.
    pub admin: Option<Paise>,
    /// How it was worked out.
    pub working: String,
}

fn overflow() -> PayrollError {
    PayrollError::Money(ledgerly_core::MoneyError::Overflow)
}

fn pct(base: Decimal, rate: Decimal) -> Result<Decimal, PayrollError> {
    base.checked_mul(rate)
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
        .ok_or_else(overflow)
}

fn to_rupee(v: Decimal) -> Result<Paise, PayrollError> {
    Ok(round_rupees_to_paise(v, RoundingRule::HalfUpToRupee)?)
}

fn to_paisa(v: Decimal) -> Result<Paise, PayrollError> {
    Ok(round_rupees_to_paise(v, RoundingRule::HalfUpToPaise)?)
}

/// The capped wages for the month, in rupees, and a description.
fn capped_wages(wages: Decimal, from: Date) -> Result<(Decimal, String), PayrollError> {
    let month_has_split = from.year() == 2026 && from.month() == time::Month::September;
    if !month_has_split {
        let ceiling = wage_ceiling(from).to_rupees();
        let w = wages.min(ceiling);
        return Ok((w, format!("wages {wages} capped at {ceiling}")));
    }
    // FAQ Q7: 1-16 September at Rs 15,000 and 17-30 September at Rs 25,000, each as a share of
    // 30 days.
    let thirty = rs(30);
    let part = |w: Decimal, days: i64| {
        w.checked_mul(rs(days))
            .and_then(|v| v.checked_div(thirty))
            .ok_or_else(overflow)
    };
    let first = part(wages, 16)?.min(part(rs(15_000), 16)?);
    let second = part(wages, 14)?.min(part(rs(25_000), 14)?);
    let total = first.checked_add(second).ok_or_else(overflow)?;
    Ok((
        total,
        format!(
            "September 2026: wages {wages} × 16/30 capped at 15,000 × 16/30, plus × 14/30 capped at 25,000 × 14/30"
        ),
    ))
}

/// What [`pf_shares`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PfInput {
    /// The PF wages for the month (the pay heads the PF Account head is worked on).
    pub wages: Paise,
    /// First day of the wage month.
    pub from: Date,
    /// The company's PF rate (10% or 12%).
    pub rate: Rate,
    /// Whether the member is in the pension scheme.
    pub eps_member: bool,
    /// The date the member joined the fund, if recorded.
    pub joined: Option<Date>,
    /// The PF date of relieving, if any.
    pub relieved: Option<Date>,
    /// The member's date of birth, if recorded.
    pub date_of_birth: Option<Date>,
}

/// One member's PF for one wage month.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn pf_shares(input: &PfInput) -> Result<Outcome<PfShares>, PayrollError> {
    let what = "Provident fund";
    if input.from < PF_FROM {
        return Ok(Outcome::unsupported(
            what,
            "Ledgerly works PF from the April 2026 wage month",
        ));
    }
    if input.wages.get() < 0 {
        return Err(PayrollError::invalid(
            "PF wages",
            "wages cannot be negative",
        ));
    }
    let to = input
        .from
        .replace_day(input.from.month().length(input.from.year()))
        .map_err(|e| PayrollError::invalid("wage month", e.to_string()))?;
    let september_2026 = input.from.year() == 2026 && input.from.month() == time::Month::September;
    let mid_month = |d: Option<Date>| d.is_some_and(|d| d > input.from && d <= to);
    if september_2026 && (mid_month(input.joined) || mid_month(input.relieved)) {
        return Ok(Outcome::unsupported(
            what,
            "a member who joins or leaves the fund inside September 2026 (EPFO FAQ Q7 scenarios A and B) is not built",
        ));
    }
    if input.eps_member {
        let Some(born) = input.date_of_birth else {
            return Ok(Outcome::unsupported(
                what,
                "enter the date of birth: EPS needs to know whether the member has reached 58",
            ));
        };
        let fifty_eight = born
            .replace_year(born.year().saturating_add(58))
            .unwrap_or(born);
        if fifty_eight <= to {
            return Ok(Outcome::unsupported(
                what,
                "the pension scheme rule for a member who has reached 58 was not read; work this member's PF by hand",
            ));
        }
    }
    let (wages, how) = capped_wages(input.wages.to_rupees(), input.from)?;
    let employee = to_rupee(pct(wages, input.rate.0)?)?;
    let eps = if input.eps_member {
        to_rupee(pct(wages, d(833, 2))?)?
    } else {
        Paise::ZERO
    };
    let employer_total = to_rupee(pct(wages, input.rate.0)?)?;
    let employer_epf = employer_total.checked_sub(eps)?;
    let edli = to_paisa(pct(wages, d(5, 1))?)?;
    let admin = if input.from >= ADMIN_FROM {
        Some(to_paisa(pct(wages, d(5, 1))?)?)
    } else {
        None
    };
    Ok(Outcome::Value(PfShares {
        wages: to_paisa(wages)?,
        employee,
        eps,
        employer_epf,
        edli,
        admin,
        working: format!(
            "{how}; employee {}%; EPS {}; employer EPF = employer {}% less EPS",
            input.rate.0,
            if input.eps_member {
                "8.33%"
            } else {
                "nil (not a member)"
            },
            input.rate.0
        ),
    }))
}

/// The establishment's EDLI or admin charges for a month: the members' shares totalled and
/// rounded to the rupee, with the admin minimum (EPFO FAQ Q13): Rs 500 when at least one
/// member contributes, Rs 75 when the establishment has members but none contributes.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn establishment_total(shares: &[Paise], admin: bool) -> Result<Paise, PayrollError> {
    let mut total = Paise::ZERO;
    for s in shares {
        total = total.checked_add(*s)?;
    }
    let rounded = to_rupee(total.to_rupees())?;
    if !admin || shares.is_empty() {
        return Ok(rounded);
    }
    if shares.iter().any(|s| !s.is_zero()) {
        Ok(rounded.max(Paise::new(500_00)))
    } else {
        Ok(Paise::new(75_00))
    }
}
