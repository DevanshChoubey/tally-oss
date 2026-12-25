//! The employer's contribution to the employee's National Pension System account (Tier I).
//!
//! The contribution is salary (Income-tax Act 2025 s.16), and is deducted within a percentage of
//! the year's salary, which "includes dearness allowance, if the terms of employment so provide,
//! but excludes all other allowances and perquisites" (s.124(13)(b)). The limit is 14% for a
//! contribution by the Central or a State Government and 10% by any other employer (s.124(1)),
//! the 10% read as 14% under s.202(1) (s.124(2)), where the deduction stays allowed. Which the
//! employer is comes from the deductor's details (round s111); while they do not say, a
//! regular-regime contribution above 10% is refused; up to 10% the answer is the same. 2025-26: 1961 Act s.80CCD(2), the same limits.
//!
//! An employer's contributions to provident fund, NPS and superannuation above 7,50,000 in the
//! year are a perquisite, with the year's accretion on them (s.17(1)(h) and (i)). The accretion
//! is not in the books, so contributions that may pass the limit are refused, the employer's
//! provident fund share being taken at its most, 12% of pay.
//!
//! Sources, read 2026-12-21: the Gazette print of the Act as enacted, s.16, s.17 and s.124
//! (resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf); ICAI's chapter 9 on the Act
//! as amended by the Finance Act 2026, step 7 (resource.cdn.icai.org/93405bos-aps5909-ch9.pdf:
//! s.124(1)/(2) is available under s.202(1)); for 2025-26 ICAI's chapter 8
//! (resource.cdn.icai.org/88218bos-aps2299-m1-ch8.pdf, notes on s.80CCD(2)).

use ledgerly_core::{Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};

use super::{add, overflow, rs};
use crate::error::PayrollError;
use crate::masters::TaxRegime;

/// The employer's NPS contributions and the pay their limit is worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NpsInput {
    /// Contributions of earlier months this tax year.
    pub contribution_to_date: Paise,
    /// This month's contribution.
    pub contribution_this_month: Paise,
    /// The estimated contributions of all the months left.
    pub contribution_projected: Paise,
    /// Basic pay and dearness allowance of earlier months this tax year.
    pub salary_to_date: Paise,
    /// This month's basic pay and dearness allowance.
    pub salary_this_month: Paise,
    /// The estimated basic pay and dearness allowance of all the months left.
    pub salary_projected: Paise,
    /// Whether the employer also contributes to the employee's provident fund.
    pub employer_pf: bool,
    /// Whether the employer is the Central or a State Government; `None` when the books do not
    /// record it.
    pub government: Option<bool>,
}

/// The year's contribution and the deduction for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct NpsYear {
    /// The contribution, part of the salary.
    pub contribution: Paise,
    /// The deduction allowed for it.
    pub deduction: Paise,
}

const PERQUISITE_ABOVE: i64 = 7_50_000;

fn percent(of: Paise, rate: i64) -> Result<Decimal, PayrollError> {
    of.to_rupees()
        .checked_mul(rs(rate))
        .and_then(|v| v.checked_div(rs(100)))
        .ok_or_else(overflow)
}

/// The year's figures; `pay` is the year's estimated salary before the contribution.
pub(super) fn year(
    n: &NpsInput,
    pay: Paise,
    regime: TaxRegime,
) -> Result<Outcome<NpsYear>, PayrollError> {
    let what = "Income Tax";
    let total =
        |to_date: Paise, month: Paise, projected: Paise| add(add(to_date, month)?, projected);
    let contribution = total(
        n.contribution_to_date,
        n.contribution_this_month,
        n.contribution_projected,
    )?;
    if contribution.is_zero() {
        return Ok(Outcome::Value(NpsYear::default()));
    }
    let salary = total(n.salary_to_date, n.salary_this_month, n.salary_projected)?;
    if salary.is_zero() {
        return Ok(Outcome::unsupported(
            what,
            "the deduction for the employer's NPS contribution is a percentage of basic pay and dearness allowance, and no earning is marked as one; mark them in their pay heads",
        ));
    }
    let given = contribution.to_rupees();
    let fund = if n.employer_pf {
        percent(pay, 12)?
    } else {
        Decimal::ZERO
    };
    if given.checked_add(fund).ok_or_else(overflow)? > rs(PERQUISITE_ABOVE) {
        return Ok(Outcome::unsupported(
            what,
            "the employer's NPS and provident fund contributions may pass 7,50,000 for the year: the excess is a perquisite with the year's accretion on it, which the books do not hold",
        ));
    }
    let limit = match regime {
        TaxRegime::Section202 => percent(salary, 14)?,
        TaxRegime::Regular => {
            let ten = percent(salary, 10)?;
            match n.government {
                Some(true) => percent(salary, 14)?,
                Some(false) => ten,
                None if given > ten => {
                    return Ok(Outcome::unsupported(
                        what,
                        "the employer's NPS contribution is above 10% of basic pay and dearness allowance: in the regular regime the limit is 14% for a Government employer and 10% for any other, and the books do not record which this is; enter the deductor type (and the category of a Government office) in the TDS details",
                    ));
                }
                None => ten,
            }
        }
    };
    Ok(Outcome::Value(NpsYear {
        contribution,
        deduction: round_rupees_to_paise(given.min(limit), RoundingRule::HalfUpToPaise)?,
    }))
}
