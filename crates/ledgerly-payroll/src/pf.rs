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
//!
//! Read 2026-12-25, the Gazette itself:
//! * S.O. 2011(E) of 21-5-2018 (<https://indiacode.gov.in/handle/123456789/505402>): admin charges
//!   0.50% of pay from 1-6-2018, at least Rs 500 a month, Rs 75 for an establishment with no
//!   contributing member. Kept in force by Code s.164(2)(a); the FAQ gives the same in September 2026.
//! * Code s.164(2)(b): the schemes of 1952, 1976 and 1995 stay in force for a year from 21-11-2025,
//!   so a month from December 2025 is worked as one of April 2026 is.
//! * Employees' Provident Funds Scheme 2026, G.S.R. 525(E) of 29-6-2026
//!   (<https://egazette.gov.in/WriteReadData/2026/273957.pdf>): para 9(3), an excluded employee
//!   becomes a member on ceasing to be one; para 18(2) to (5), 12% or 10% each, limited to the
//!   ceiling, to the nearest rupee with 50 paise up.
//! * Employees' Pension Scheme 2026, G.S.R. 527(E) of 29-6-2026
//!   (<https://egazette.gov.in/WriteReadData/2026/273951.pdf>): para 4(1), 8.33% of wages up to the
//!   notified ceiling out of the employer's share; para 4(3), to the nearest rupee; para 7,
//!   membership ends on reaching the age of superannuation, 58 by Code s.2(82); para 12(9)(b)(ii),
//!   a member who defers the pension may opt to go on contributing, but not beyond 60.
//! * G.S.R. 847(E) of 25-9-2026 (<https://egazette.gov.in/WriteReadData/2026/276595.pdf>): from
//!   17-9-2026 the scheme also applies to a member of the fund outside it whose wages on the date
//!   of notification of the new ceiling are up to that ceiling (para 7(1)(iii)).
//! * G.S.R. 890(E) of 15-10-2026 (<https://egazette.gov.in/WriteReadData/2026/277193.pdf>), from
//!   17-9-2026: Rs 15,000 is the limit of the Central Government's 1.16% alone. The employer's 8.33%
//!   stays on wages up to the notified ceiling, Rs 25,000.
//!
//! September 2026 for one who enters the fund, or the pension scheme, on the 17th: the FAQ's split
//! gives the days from the 17th 14/30 of the month's wages, up to 14/30 of Rs 25,000, and the
//! contributions of that membership are worked on that part alone.
//!
//! Not built (Unsupported): wage months before December 2025 (the first whole month under the
//! Code); contributions on wages above the ceiling; the month in which a member reaches 58 or 60,
//! and contributions on a deferred pension between them; in September 2026, a joiner or leaver whose
//! wages may reach the ceiling; any other month in which membership of the fund or of the pension
//! scheme starts or ends while the employment runs on. A September 2026 month needs the member's
//! date of joining EPS, and a member recorded as outside EPS on wages up to the new ceiling is
//! refused until that is confirmed on the employee.

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};
use time::macros::date;

use crate::error::PayrollError;

/// First wage month Ledgerly works PF for.
pub const PF_FROM: Date = date!(2025 - 12 - 01);
/// First day of the Rs 25,000 wage ceiling: S.O. 5109(E), in force from its publication in
/// the Gazette on 17-09-2026 (EPFO circular E-1345653, listed as of 28.09.2026).
pub const NEW_CEILING_FROM: Date = date!(2026 - 09 - 17);
/// First wage month of the 0.50% admin charges (S.O. 2011(E) of 21-5-2018).
pub const ADMIN_FROM: Date = date!(2018 - 06 - 01);
/// First whole wage month under the Employees' Pension Scheme 2026 (in force 29-6-2026).
const EPS_2026_FROM: Date = date!(2026 - 07 - 01);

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
    /// The wages the EPS share was worked on, when one is due (part of `wages` for a member
    /// brought into the pension scheme inside the month).
    #[serde(default)]
    pub eps_wages: Option<Paise>,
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

/// `amount` × `days` / 30, the FAQ's share of September 2026.
fn thirtieths(amount: Decimal, days: i64) -> Result<Decimal, PayrollError> {
    amount
        .checked_mul(rs(days))
        .and_then(|v| v.checked_div(rs(30)))
        .ok_or_else(overflow)
}

/// The part of a month a member's wages and membership cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// Employed and in the fund all month.
    Whole,
    /// Employed for part of the month and in the fund throughout: first and last day.
    Service(Date, Date),
    /// Employed all September 2026 and in the fund from the 17th, the day the ceiling rose.
    FromNewCeiling,
}

/// The wages a pension contribution is due on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pension {
    /// No contribution.
    Nil,
    /// The wages the fund's contributions are worked on.
    OnFundWages,
    /// The wages of 17 to 30 September 2026, for a member brought into the scheme on the 17th.
    FromNewCeiling,
}

fn is_september_2026(from: Date) -> bool {
    from.year() == 2026 && from.month() == time::Month::September
}

/// The part of the month covered, or why it is not worked.
fn span(input: &PfInput, to: Date) -> Result<Span, &'static str> {
    let from = input.from;
    let started = input.employed_from.max(from);
    let ended = input.employed_to.map_or(to, |d| d.min(to));
    if started > to {
        return Err("the employment begins after this month");
    }
    let joined = input.joined.filter(|d| *d > started && *d <= to);
    let whole = started == from && ended == to;
    if joined == Some(NEW_CEILING_FROM) && whole && input.relieved.is_none_or(|r| r >= to) {
        return Ok(Span::FromNewCeiling);
    }
    if joined.is_some() {
        return Err(
            "the member joined the fund after the employment began, inside this month; the wages from the PF date of joining cannot be told from the month's wages",
        );
    }
    if input.relieved.is_some_and(|r| r < ended) {
        return Err(
            "the member left the fund inside this month and the employment runs on; enter the date of resignation, or work this member's PF by hand",
        );
    }
    if whole {
        Ok(Span::Whole)
    } else {
        Ok(Span::Service(started, ended))
    }
}

/// The wages of 17 to 30 September 2026 within the new ceiling: 14/30 of the month's (FAQ Q7).
fn wages_from_the_17th(wages: Decimal) -> Result<Decimal, PayrollError> {
    thirtieths(wages.min(rs(25_000)), 14)
}

/// The capped wages for September 2026, in rupees, and a description; or why they are not worked.
fn september_wages(
    wages: Decimal,
    span: Span,
) -> Result<Result<(Decimal, String), &'static str>, PayrollError> {
    let old = rs(15_000);
    match span {
        Span::FromNewCeiling => Ok(Ok((
            wages_from_the_17th(wages)?,
            format!(
                "September 2026: in the fund from the 17th, wages {wages} × 14/30 capped at 25,000 × 14/30"
            ),
        ))),
        Span::Whole => {
            // FAQ Q7: 1-16 September at Rs 15,000 and 17-30 September at Rs 25,000, each as a
            // share of 30 days.
            let first = thirtieths(wages.min(old), 16)?;
            let second = wages_from_the_17th(wages)?;
            let total = first.checked_add(second).ok_or_else(overflow)?;
            Ok(Ok((
                total,
                format!(
                    "September 2026: wages {wages} × 16/30 capped at 15,000 × 16/30, plus × 14/30 capped at 25,000 × 14/30"
                ),
            )))
        }
        Span::Service(first, last) => {
            // The FAQ does not say how the ceiling applies to a joiner or leaver. Taken for the
            // days of service alone, at the lower of the ceilings in force on them, it is the
            // lowest any reading gives; wages within that are contributed on whole.
            let days = i64::from(last.day()) - i64::from(first.day()) + 1;
            let ceiling = wage_ceiling(first).to_rupees();
            if wages > thirtieths(ceiling, days)? {
                return Ok(Err(
                    "the member joined or left service inside September 2026 and the wages may reach the ceiling, which EPFO's FAQ does not work for part of that month",
                ));
            }
            Ok(Ok((
                wages,
                format!("wages {wages} for {days} days of September 2026, within the ceiling"),
            )))
        }
    }
}

/// What [`pf_shares`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PfInput {
    /// The PF wages for the month (the pay heads the PF Account head is worked on), before any
    /// ceiling.
    pub wages: Paise,
    /// First day of the wage month.
    pub from: Date,
    /// The company's PF rate (10% or 12%).
    pub rate: Rate,
    /// Whether the member is in the pension scheme.
    pub eps_member: bool,
    /// The date the member joined the pension scheme, if recorded.
    pub eps_joined: Option<Date>,
    /// Whether the user has confirmed that a member outside the pension scheme stays outside it
    /// under the rule of 17-09-2026.
    pub outside_eps_confirmed: bool,
    /// The date the employment began.
    pub employed_from: Date,
    /// The date the employment ended, if it has.
    pub employed_to: Option<Date>,
    /// The date the member joined the fund, if recorded.
    pub joined: Option<Date>,
    /// The PF date of relieving, if any.
    pub relieved: Option<Date>,
    /// The member's date of birth, if recorded.
    pub date_of_birth: Option<Date>,
}

/// The day a person born on `born` reaches `age`.
fn birthday(born: Date, age: i32) -> Option<Date> {
    let year = born.year().checked_add(age)?;
    // A birth on 29 February in a year without one: the 28th, the earlier reading.
    let day = born.day().min(born.month().length(year));
    Date::from_calendar_date(year, born.month(), day).ok()
}

/// The pension contribution due, or why that cannot be said.
fn pension(input: &PfInput, span: Span, to: Date) -> Result<Pension, &'static str> {
    let reached = |age: i32| input.date_of_birth.and_then(|b| birthday(b, age));
    // A member who joins the scheme after this month is outside it now.
    let member = input.eps_member && input.eps_joined.is_none_or(|j| j <= to);
    if !member {
        // A mark of being outside EPS may have been set after the birthday, for a person who was a
        // member up to it. Only a confirmation of staying outside after 17-09-2026 shows otherwise,
        // for a birthday in a later month.
        let shown_outside = input.outside_eps_confirmed && input.from > NEW_CEILING_FROM;
        let inside = |age: i32| reached(age).is_some_and(|d| d > input.from && d <= to);
        if !shown_outside && inside(58) {
            return Err(
                "the employee reaches 58 inside this month, and nothing recorded shows whether the days before it were in EPS; the pension contribution for part of the wages is not built; work this member's PF by hand",
            );
        }
        if !shown_outside && inside(60) {
            return Err(
                "the employee reaches 60 inside this month, up to which day a member may go on contributing to EPS, and nothing recorded shows whether this one did; work this member's PF by hand",
            );
        }
        // Para 7 of the 2026 Scheme: no member from the age of 58.
        if input.from >= EPS_2026_FROM && reached(58).is_some_and(|d| d <= input.from) {
            return Ok(Pension::Nil);
        }
        if to >= NEW_CEILING_FROM && input.wages <= wage_ceiling(to) && !input.outside_eps_confirmed
        {
            return Err(
                "the member is recorded as outside EPS on wages up to Rs 25,000; G.S.R. 847(E) brings such members into EPS from 17-09-2026; record the EPS membership, or confirm on the employee that the member stays outside EPS",
            );
        }
        return Ok(Pension::Nil);
    }
    if input.date_of_birth.is_none() {
        return Err("enter the date of birth: EPS needs to know whether the member has reached 58");
    }
    if reached(58).is_some_and(|d| d <= to) {
        // Para 12(9)(b)(ii): no contribution beyond 60, whatever was opted.
        if input.from >= EPS_2026_FROM && reached(60).is_some_and(|d| d <= input.from) {
            return Ok(Pension::Nil);
        }
        return Err(
            "membership of EPS ends at 58: from the month after, take the EPS membership off the employee and the employer's whole share goes to EPF; the month of the birthday, and contributions on a pension the member chose to defer, are not built and are to be worked by hand",
        );
    }
    let begins = input.employed_from.max(input.from);
    match (input.eps_joined, span) {
        (None, _) if is_september_2026(input.from) => Err(
            "enter the date of joining EPS: September 2026 differs for a member brought into EPS on 17-09-2026",
        ),
        (Some(j), Span::FromNewCeiling) if j < NEW_CEILING_FROM => Err(
            "the member's date of joining EPS is before the date of joining the fund; correct one of them",
        ),
        (Some(j), Span::FromNewCeiling | Span::Whole)
            if j == NEW_CEILING_FROM && is_september_2026(input.from) =>
        {
            if input.wages > wage_ceiling(to) {
                Err(
                    "the member is recorded as joining EPS on 17-09-2026 on wages above Rs 25,000, which G.S.R. 847(E) does not bring into EPS; correct the EPS details",
                )
            } else {
                Ok(Pension::FromNewCeiling)
            }
        }
        (Some(j), _) if j > begins => Err(
            "the member's date of joining EPS is after this month's service began; the pension contribution for part of the wages is not built",
        ),
        (None | Some(_), _) => Ok(Pension::OnFundWages),
    }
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
            "Ledgerly works PF from the December 2025 wage month, the first whole month under the Code on Social Security 2020 (in force 21-11-2025)",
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
    let span = match span(input, to) {
        Ok(s) => s,
        Err(reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    let pension = match pension(input, span, to) {
        Ok(p) => p,
        Err(reason) => return Ok(Outcome::unsupported(what, reason)),
    };
    let whole = input.wages.to_rupees();
    let (wages, how) = if is_september_2026(input.from) {
        match september_wages(whole, span)? {
            Ok(w) => w,
            Err(reason) => return Ok(Outcome::unsupported(what, reason)),
        }
    } else {
        let ceiling = wage_ceiling(input.from).to_rupees();
        (
            whole.min(ceiling),
            format!("wages {whole} capped at {ceiling}"),
        )
    };
    let eps_wages = match pension {
        Pension::Nil => None,
        Pension::OnFundWages => Some(wages),
        Pension::FromNewCeiling => Some(wages_from_the_17th(whole)?),
    };
    shares(input, wages, eps_wages, &how).map(Outcome::Value)
}

/// The shares on the wages settled.
fn shares(
    input: &PfInput,
    wages: Decimal,
    eps_wages: Option<Decimal>,
    how: &str,
) -> Result<PfShares, PayrollError> {
    let rate = input.rate.0;
    let each = to_rupee(pct(wages, rate)?)?;
    let eps = match eps_wages {
        Some(w) => to_rupee(pct(w, d(833, 2))?)?,
        None => Paise::ZERO,
    };
    let eps_wages = eps_wages.map(to_paisa).transpose()?;
    let fund_wages = to_paisa(wages)?;
    let eps_how = match eps_wages {
        None => "nil (not a member)".to_owned(),
        Some(w) if w == fund_wages => "8.33%".to_owned(),
        Some(w) => format!("8.33% of {} (from 17 September)", w.to_rupees()),
    };
    let half_percent = to_paisa(pct(wages, d(5, 1))?)?;
    Ok(PfShares {
        wages: fund_wages,
        eps_wages,
        employee: each,
        eps,
        employer_epf: each.checked_sub(eps)?,
        edli: half_percent,
        admin: (input.from >= ADMIN_FROM).then_some(half_percent),
        working: format!(
            "{how}; employee {rate}%; EPS {eps_how}; employer EPF = employer {rate}% less EPS"
        ),
    })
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
