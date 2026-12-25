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
//! Read 2026-12-25:
//! * S.O. 2011(E) of 21-5-2018 (<https://indiacode.gov.in/handle/123456789/505402>): admin charges
//!   0.50% of pay from 1-6-2018, at least Rs 500 a month, Rs 75 for an establishment with no
//!   contributing member. Kept in force by Code s.164(2)(a); the FAQ gives the same in September 2026.
//! * S.O. 5109(E) and S.O. 2702(E) of 29-5-2026 (Rs 15,000), on the Ministry of Labour's site:
//!   <https://www.labour.gov.in/static/uploads/2026/09/2b0f1dbbd3769fc388416186ec145328.pdf>,
//!   <https://www.labour.gov.in/static/uploads/2026/06/1dbfa6f5ef9510c30fa6c32008d1f816.pdf>. Its
//!   press release of 16-9-2026
//!   (<https://www.labour.gov.in/static/uploads/2026/09/4f607a88c5342aeb980c6b999997caab.pdf>) says
//!   the ceiling "had remained unchanged since September 2014".
//! * Code s.164(2)(b)
//!   (<https://www.labour.gov.in/static/uploads/2025/07/b0620548445580767b5c0d18c95c26f7.pdf>): the
//!   schemes of 1952, 1976 and 1995 stay in force for a year from the Code's commencement on
//!   21-11-2025, so a month from December 2025 is worked as one of April 2026 is.
//! * G.S.R. 440(E) of 25-4-2016 (<https://indiacode.gov.in/handle/123456789/505408>), EPS 1995 para
//!   12(7B): a member past 58 who defers the pension may opt to go on contributing, up to 60.
//!
//! Not built (Unsupported): wage months before December 2025 (the first whole month under the
//! Code); a member of EPS who has reached 58, and the month in which anyone not shown to be
//! outside EPS reaches 58 or 60 (no text that says what ends the pension contribution was read on
//! a site whose certificate verifies); contributions on wages above the ceiling; in September 2026,
//! an existing employee who joins the fund or the pension scheme on the 17th and a joiner or
//! leaver whose wages may reach the ceiling (EPFO FAQ Q7 scenarios A and B); a month in which
//! membership of the fund or of the pension scheme starts or ends while the employment runs on.
//!
//! The pension scheme from 17-09-2026: G.S.R. 847(E) of 25-09-2026 is reported (search summaries
//! only; no official copy could be read on a site whose certificate verifies) to bring into
//! EPS, from 17-09-2026, members of the fund outside it whose wages are up to Rs 25,000. No figure
//! is worked from that report. A September 2026 month needs the member's date of joining EPS, and
//! a member recorded as outside EPS on wages up to the new ceiling is refused until that is
//! confirmed on the employee.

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
    if started == from && ended == to {
        Ok(Span::Whole)
    } else {
        Ok(Span::Service(started, ended))
    }
}

/// The capped wages for September 2026, in rupees, and a description; or why they are not worked.
fn september_wages(
    wages: Decimal,
    span: Span,
) -> Result<Result<(Decimal, String), &'static str>, PayrollError> {
    let (old, new) = (rs(15_000), rs(25_000));
    match span {
        Span::Whole => {
            // FAQ Q7: 1-16 September at Rs 15,000 and 17-30 September at Rs 25,000, each as a
            // share of 30 days.
            let first = thirtieths(wages.min(old), 16)?;
            let second = thirtieths(wages.min(new), 14)?;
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

/// Whether a pension contribution is due, or why that cannot be said.
fn pension(input: &PfInput, to: Date) -> Result<bool, &'static str> {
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
        if to >= NEW_CEILING_FROM && input.wages <= wage_ceiling(to) && !input.outside_eps_confirmed
        {
            return Err(
                "the member is recorded as outside EPS on wages up to Rs 25,000; such members are reported to be in EPS from 17-09-2026 (G.S.R. 847(E)); record the EPS membership, or confirm on the employee that the member stays outside EPS",
            );
        }
        return Ok(false);
    }
    if input.date_of_birth.is_none() {
        return Err("enter the date of birth: EPS needs to know whether the member has reached 58");
    }
    if reached(58).is_some_and(|d| d <= to) {
        return Err(
            "the pension scheme rule for a member who has reached 58 was not read; work this member's PF by hand",
        );
    }
    match input.eps_joined {
        None if is_september_2026(input.from) => Err(
            "enter the date of joining EPS: September 2026 differs for a member brought into EPS on 17-09-2026",
        ),
        Some(j) if j > input.employed_from.max(input.from) => Err(
            "the member's date of joining EPS is after this month's service began; the pension contribution for part of the wages is not built",
        ),
        None | Some(_) => Ok(true),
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
    let in_eps = match pension(input, to) {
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
    shares(input, wages, in_eps, &how).map(Outcome::Value)
}

/// The shares on the wages settled.
fn shares(
    input: &PfInput,
    wages: Decimal,
    in_eps: bool,
    how: &str,
) -> Result<PfShares, PayrollError> {
    let rate = input.rate.0;
    let each = to_rupee(pct(wages, rate)?)?;
    let eps = if in_eps {
        to_rupee(pct(wages, d(833, 2))?)?
    } else {
        Paise::ZERO
    };
    let half_percent = to_paisa(pct(wages, d(5, 1))?)?;
    Ok(PfShares {
        wages: to_paisa(wages)?,
        employee: each,
        eps,
        employer_epf: each.checked_sub(eps)?,
        edli: half_percent,
        admin: (input.from >= ADMIN_FROM).then_some(half_percent),
        working: format!(
            "{how}; employee {rate}%; EPS {}; employer EPF = employer {rate}% less EPS",
            if in_eps {
                "8.33%"
            } else {
                "nil (not a member)"
            },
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
