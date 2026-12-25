//! Income tax on salary for the tax years 2025-26 (Income-tax Act 1961) and 2026-27 (Income-tax
//! Act 2025): the year's tax on the estimated salary income and the month's deduction at source.
//!
//! Sources, read 2026-11-30:
//! * Income-tax Act 2025 as amended to 25-08-2026
//!   (incometaxindia.gov.in, `Income-tax-Act-2025_2026_2026-08-25` PDF):
//!   - s.392(1): tax is deducted at the average rate on the estimated income of the year;
//!     s.392(4): salary and tax from another employer in the year are taken into account;
//!     s.392(5): an earlier excess or shortfall is adjusted in later deductions.
//!   - s.202(1): the rates for an individual who has not opted out: up to 4,00,000 nil; to
//!     8,00,000 5%; to 12,00,000 10%; to 16,00,000 15%; to 20,00,000 20%; to 24,00,000 25%;
//!     above 30%. s.202(2)(a)(iv): no deduction under s.19(1) Table Sl.1 (tax on employment).
//!   - s.19(1) Table Sl.1: tax on employment is deducted; Sl.2: standard deduction 75,000 or the
//!     salary, whichever is less, under s.202(1), else 50,000 or the salary.
//!   - s.156(1): a resident individual with total income up to 5,00,000 gets a rebate of the
//!     tax or 12,500, whichever is less; s.156(2): under s.202(1), total income up to
//!     12,00,000, the tax or 60,000; above 12,00,000, the tax above (income − 12,00,000).
//!   - s.516: total income and tax rounded to the nearest ten rupees.
//! * Finance Bill 2026 as introduced, Part III Para A (the rates for an individual under the
//!   regular provisions): under 60, up to 2,50,000 nil, to 5,00,000 5%, to 10,00,000 20%,
//!   above 30%; 60 to under 80, nil to 3,00,000; 80 and over, nil to 5,00,000, then 20% to
//!   10,00,000 and 30% above. Clause 3(16): health and education cess 4%. The surcharge table
//!   begins above 50,00,000. The Finance Act as enacted was not read.
//! * 2025-26, the 1961 Act: the same figures, read 2026-12-21 in ICAI's chapter for A.Y.
//!   2026-27 (resource.cdn.icai.org/88211bos-aps2299-m1-ch1.pdf): s.115BAC(1A) slabs nil to
//!   4,00,000, then 5, 10, 15, 20, 25 and 30% at the same steps as s.202(1); s.87A rebate of
//!   60,000 up to 12,00,000 with marginal relief above it, 12,500 up to 5,00,000 in the regular
//!   regime; the regular slabs by age; standard deduction 75,000 and 50,000; cess 4%.
//!   Rounding to ten rupees: s.288A and s.288B.
//! * Age: CBDT Circular 28/2016 of 27-7-2016, as applied to 2026-27 in ICAI's chapter 1
//!   (resource.cdn.icai.org/93394bos-aps5909-ch1.pdf, read 2026-12-21): a person born on
//!   1 April attains an age on 31 March, the day before the birthday.
//! * Surcharge with marginal relief, an employee without a PAN, and the employer's NPS
//!   contribution: the sources are in the modules `surcharge`, `no_pan` and `nps`.
//!
//! The estimate ("Projected" in the product's help): the taxable salary of earlier months,
//! this month's, the fixed pay of each month left in the year or up to the leaving date
//! (`projection.rs`), and salary from other employers. The month's tax is the year's tax less what was deducted (here and by other
//! employers), spread evenly over this month and the months left, and never below nil.
//!
//! Not built (Unsupported): tax years before 2025-26 and after 2026-27; non-residents (what part
//! of the pay is taxed in India turns on where the work is done and the pay received, and on any
//! treaty claimed, which the books do not hold); the regular regime without a date of birth when
//! the slab tax depends on age; exemptions and Chapter VIII deductions other than the employer's
//! NPS contribution and those of [`crate::tax_claims`] (leave travel, for one); reimbursements and
//! earnings marked not taxable; and the cases the modules name.

mod no_pan;
mod nps;
mod surcharge;

use ledgerly_core::{Date, Decimal, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};

use crate::error::PayrollError;
use crate::masters::TaxRegime;
use crate::tax_claims::Relief;

pub use nps::NpsInput;

/// First and last day of the tax year Ledgerly's payroll reports and forms are made for;
/// [`tax_year`] gives the years the month's tax is worked for.
pub const TAX_YEAR: (Date, Date) = (
    time::macros::date!(2026 - 04 - 01),
    time::macros::date!(2027 - 03 - 31),
);

/// Months left in the tax year after the month of `on`, up to the month of `leaving`.
pub fn months_left_until(on: Date, leaving: Option<Date>) -> u8 {
    let to_march = months_left(on);
    let Some(leaving) = leaving else {
        return to_march;
    };
    let index = |d: Date| i64::from(d.year()) * 12 + i64::from(u8::from(d.month()));
    let to_leaving = index(leaving) - index(on);
    // Not negative after `max`, and past `to_march` only for a leaving date beyond the year.
    u8::try_from(to_leaving.max(0)).map_or(to_march, |m| m.min(to_march))
}

/// The tax year of `on`, by the calendar year it starts in (2026 for 2026-27).
pub fn tax_year(on: Date) -> i32 {
    if u8::from(on.month()) >= 4 {
        on.year()
    } else {
        on.year() - 1
    }
}

/// What [`monthly_tds`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxInput {
    /// The tax regime.
    pub regime: TaxRegime,
    /// Whether the employee is resident.
    pub resident: bool,
    /// Whether the employee has furnished a valid PAN.
    pub pan_furnished: bool,
    /// Date of birth.
    pub date_of_birth: Option<Date>,
    /// First day of the month being worked.
    pub month: Date,
    /// Taxable salary of earlier months this tax year.
    pub salary_to_date: Paise,
    /// This month's taxable salary.
    pub salary_this_month: Paise,
    /// The estimated taxable pay of all the months left after this one
    /// ([`months_left_until`] counts them).
    pub projected: Paise,
    /// The date the employee leaves, when that is on record.
    pub leaving: Option<Date>,
    /// Salary from other employers this tax year.
    pub previous_salary: Paise,
    /// Professional tax of the tax year: deducted, this month's, and the months left.
    pub professional_tax: Paise,
    /// Tax deducted in earlier months.
    pub tax_to_date: Paise,
    /// Tax deducted by other employers this tax year.
    pub previous_tax: Paise,
    /// The employer's NPS contributions, not in the salary figures above.
    pub nps: NpsInput,
}

/// The year's tax and the month's deduction, with the working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxWorking {
    /// Estimated gross salary for the year, the employer's NPS contribution included.
    pub gross: Paise,
    /// The employer's NPS contribution in it.
    #[serde(default)]
    pub employer_nps: Paise,
    /// The deduction for that contribution.
    #[serde(default)]
    pub nps_deduction: Paise,
    /// House rent allowance exempt.
    #[serde(default)]
    pub rent_exempt: Paise,
    /// The loss from house property set off.
    #[serde(default)]
    pub house_property_loss: Paise,
    /// The deductions declared, within their limits.
    #[serde(default)]
    pub declared_deductions: Paise,
    /// Standard deduction.
    pub standard_deduction: Paise,
    /// Professional tax deducted (regular regime only).
    pub professional_tax: Paise,
    /// Total income, rounded to the nearest ten rupees.
    pub total_income: Paise,
    /// Tax on total income at the slab rates.
    pub tax: Paise,
    /// Rebate under s.156.
    pub rebate: Paise,
    /// Surcharge, after marginal relief.
    #[serde(default)]
    pub surcharge: Paise,
    /// The marginal relief taken off the surcharge.
    #[serde(default)]
    pub marginal_relief: Paise,
    /// Health and education cess.
    pub cess: Paise,
    /// The year's tax, rounded to the nearest ten rupees.
    pub annual: Paise,
    /// Months left after this one.
    pub months_left: u8,
    /// This month's deduction before the pay head's rounding, in rupees.
    pub monthly: Decimal,
}

fn overflow() -> PayrollError {
    PayrollError::Money(ledgerly_core::MoneyError::Overflow)
}

fn rs(r: i64) -> Decimal {
    Decimal::from(r)
}

fn add(a: Paise, b: Paise) -> Result<Paise, PayrollError> {
    Ok(a.checked_add(b)?)
}

/// Rounds to the nearest ten rupees, five or more rupees going up (s.516).
fn nearest_ten(v: Decimal) -> Result<Paise, PayrollError> {
    let rupees = v.trunc();
    let tens = rupees
        .checked_div(rs(10))
        .ok_or_else(overflow)?
        .round_dp_with_strategy(0, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    let r = tens.checked_mul(rs(10)).ok_or_else(overflow)?;
    Ok(round_rupees_to_paise(r, RoundingRule::HalfUpToPaise)?)
}

/// Tax on `income` at the slabs `(upper limit, rate %)`, the last slab without a limit.
fn slab_tax(income: Decimal, slabs: &[Slab]) -> Result<Decimal, PayrollError> {
    let mut tax = Decimal::ZERO;
    let mut lower = Decimal::ZERO;
    for (upper, rate) in slabs {
        let top = upper.map_or(income, |u| income.min(rs(u)));
        if top > lower {
            let part = top
                .checked_sub(lower)
                .and_then(|p| p.checked_mul(rs(*rate)))
                .and_then(|p| p.checked_div(rs(100)))
                .ok_or_else(overflow)?;
            tax = tax.checked_add(part).ok_or_else(overflow)?;
        }
        match upper {
            Some(u) => lower = rs(*u),
            None => break,
        }
    }
    Ok(tax)
}

/// Months left in the tax year after the month of `on` (0 in March).
pub fn months_left(on: Date) -> u8 {
    let index = (u8::from(on.month()) + 8) % 12;
    11 - index
}

/// Age attained by 31 March of `end_year`, the last day of the tax year; a birthday on 1 April
/// counts, the age being attained the day before it (CBDT Circular 28/2016).
fn age_at_year_end(born: Date, end_year: i32) -> i32 {
    let age = end_year - born.year();
    if (u8::from(born.month()), born.day()) > (4, 1) {
        age - 1
    } else {
        age
    }
}

/// `(upper limit, rate %)`; the last slab has no limit.
type Slab = (Option<i64>, i64);

const NEW_REGIME: [Slab; 7] = [
    (Some(4_00_000), 0),
    (Some(8_00_000), 5),
    (Some(12_00_000), 10),
    (Some(16_00_000), 15),
    (Some(20_00_000), 20),
    (Some(24_00_000), 25),
    (None, 30),
];
const REGULAR_UNDER_60: [Slab; 4] = [
    (Some(2_50_000), 0),
    (Some(5_00_000), 5),
    (Some(10_00_000), 20),
    (None, 30),
];
const REGULAR_60_TO_80: [Slab; 4] = [
    (Some(3_00_000), 0),
    (Some(5_00_000), 5),
    (Some(10_00_000), 20),
    (None, 30),
];
const REGULAR_80_AND_OVER: [Slab; 3] = [(Some(5_00_000), 0), (Some(10_00_000), 20), (None, 30)];

/// The slabs for the regime and age; `None` when they turn on a date of birth not on record.
///
/// Without a date of birth the under-60 slabs still hold for a total income within their slab
/// without tax, the least of the three: no age pays tax on it.
fn slabs_for(
    regime: TaxRegime,
    born: Option<Date>,
    end_year: i32,
    income: Decimal,
) -> Option<&'static [Slab]> {
    match (regime, born) {
        (TaxRegime::Section202, _) => Some(&NEW_REGIME),
        (TaxRegime::Regular, Some(born)) => Some(match age_at_year_end(born, end_year) {
            80.. => &REGULAR_80_AND_OVER,
            60..=79 => &REGULAR_60_TO_80,
            ..=59 => &REGULAR_UNDER_60,
        }),
        (TaxRegime::Regular, None) => (income <= rs(2_50_000)).then_some(&REGULAR_UNDER_60),
    }
}

/// The year's tax on the estimated salary and the month's deduction, with nothing claimed.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn monthly_tds(input: &TaxInput) -> Result<Outcome<TaxWorking>, PayrollError> {
    monthly_tds_with(input, &Relief::default())
}

/// The year's tax on the estimated salary less what the employee claims, and the month's
/// deduction. The claims count in the regular regime only (s.202(2)).
///
/// # Errors
/// [`PayrollError`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "the computation in the order of the Act: income, deductions, slabs, rebate, cess"
)]
pub fn monthly_tds_with(
    input: &TaxInput,
    relief: &Relief,
) -> Result<Outcome<TaxWorking>, PayrollError> {
    let what = "Income Tax";
    let year = tax_year(input.month);
    if !(2025..=2026).contains(&year) {
        return Ok(Outcome::unsupported(
            what,
            "Ledgerly works income tax on salary for the tax years 2025-26 and 2026-27 only; the rates for other years were not read",
        ));
    }
    if !input.resident {
        return Ok(Outcome::unsupported(
            what,
            "the tax of a non-resident employee is not built: it turns on where the work is done and the pay received, and on any treaty claimed, which the books do not hold",
        ));
    }
    let months_left = months_left_until(input.month, input.leaving);
    let pay = add(
        add(
            add(input.salary_to_date, input.salary_this_month)?,
            input.projected,
        )?,
        input.previous_salary,
    )?;
    let nps = match nps::year(&input.nps, pay, input.regime)? {
        Outcome::Value(n) => n,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let gross = add(pay, nps.contribution)?;
    let (sd_cap, pt) = match input.regime {
        TaxRegime::Section202 => (75_000, Paise::ZERO),
        TaxRegime::Regular => (50_000, input.professional_tax),
    };
    let (rent_exempt, house_property_loss, declared_deductions) = match input.regime {
        TaxRegime::Section202 => (Paise::ZERO, Paise::ZERO, Paise::ZERO),
        TaxRegime::Regular => (
            relief.rent_exempt,
            relief.house_loss(),
            relief.deductions()?,
        ),
    };
    let salary = gross.checked_sub(rent_exempt)?.max(Paise::ZERO);
    let standard_deduction = salary.min(Paise::new(sd_cap * 100)).max(Paise::ZERO);
    let income = salary
        .checked_sub(standard_deduction)?
        .checked_sub(pt)?
        .max(Paise::ZERO)
        .checked_sub(house_property_loss)?
        .checked_sub(nps.deduction)?
        .checked_sub(declared_deductions)?
        .max(Paise::ZERO);
    let total_income = nearest_ten(income.to_rupees())?;
    let ti = total_income.to_rupees();
    let Some(slabs) = slabs_for(input.regime, input.date_of_birth, year + 1, ti) else {
        return Ok(Outcome::unsupported(
            what,
            "enter the date of birth: the regular regime's slabs depend on age",
        ));
    };
    let tax = slab_tax(ti, slabs)?;
    let rebate = if ti <= rs(5_00_000) {
        tax.min(rs(12_500))
    } else {
        Decimal::ZERO
    };
    let rebate = match input.regime {
        TaxRegime::Section202 => {
            let twelve = rs(12_00_000);
            if ti <= twelve {
                tax.min(rs(60_000)).max(rebate)
            } else {
                let above = ti.checked_sub(twelve).ok_or_else(overflow)?;
                if tax > above {
                    tax.checked_sub(above).ok_or_else(overflow)?
                } else {
                    Decimal::ZERO
                }
            }
        }
        TaxRegime::Regular => rebate,
    };
    let after_rebate = tax.checked_sub(rebate).ok_or_else(overflow)?;
    let extra = surcharge::surcharge(ti, tax, input.regime, |income| slab_tax(income, slabs))?;
    let with_surcharge = after_rebate.checked_add(extra.net).ok_or_else(overflow)?;
    let cess = with_surcharge
        .checked_mul(rs(4))
        .and_then(|v| v.checked_div(rs(100)))
        .ok_or_else(overflow)?;
    if !input.pan_furnished {
        let nil_up_to = slabs.first().and_then(|(upper, _)| *upper).unwrap_or(0);
        if let Some(why) = no_pan::unsettled(ti, rs(nil_up_to), with_surcharge)? {
            return Ok(Outcome::unsupported(what, why));
        }
    }
    let annual = nearest_ten(with_surcharge.checked_add(cess).ok_or_else(overflow)?)?;
    let due = annual
        .checked_sub(input.tax_to_date)?
        .checked_sub(input.previous_tax)?;
    let monthly = if due.get() <= 0 {
        Decimal::ZERO
    } else {
        due.to_rupees()
            .checked_div(Decimal::from(months_left) + Decimal::ONE)
            .ok_or_else(overflow)?
    };
    let to_paise = |v: Decimal| round_rupees_to_paise(v, RoundingRule::HalfUpToPaise);
    Ok(Outcome::Value(TaxWorking {
        gross,
        employer_nps: nps.contribution,
        nps_deduction: nps.deduction,
        rent_exempt,
        house_property_loss,
        declared_deductions,
        standard_deduction,
        professional_tax: pt,
        total_income,
        tax: to_paise(tax)?,
        rebate: to_paise(rebate)?,
        surcharge: to_paise(extra.net)?,
        marginal_relief: to_paise(extra.relief)?,
        cess: to_paise(cess)?,
        annual,
        months_left,
        monthly,
    }))
}
