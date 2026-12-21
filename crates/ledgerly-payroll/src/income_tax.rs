//! Income tax on salary for the tax year 2026-27: the year's tax on the estimated salary income
//! and the month's deduction at source.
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
//!
//! The estimate ("Projected" in the product's help): the taxable salary of earlier months,
//! this month's, this month's fixed pay heads for each month left in the year, and salary from
//! other employers. The month's tax is the year's tax less what was deducted (here and by other
//! employers), spread evenly over this month and the months left, and never below nil.
//!
//! Not built (Unsupported): other tax years (the Finance Act 2025 rates were not read); total
//! income above 50,00,000 (surcharge and its marginal relief); non-residents (s.156 needs a
//! resident); an employee without a PAN (the higher rate was not read); the regular regime
//! without a date of birth (the slabs depend on age); exemptions and Chapter VIII deductions
//! (HRA, LTA, declarations); employer NPS contributions; reimbursements and earnings marked not
//! taxable.

use ledgerly_core::{Date, Decimal, Month, Outcome, Paise, RoundingRule, round_rupees_to_paise};
use serde::{Deserialize, Serialize};

use crate::error::PayrollError;
use crate::masters::TaxRegime;

/// First and last day of the tax year Ledgerly works income tax for.
pub const TAX_YEAR: (Date, Date) = (
    time::macros::date!(2026 - 04 - 01),
    time::macros::date!(2027 - 03 - 31),
);

/// What [`monthly_tds`] needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxInput {
    /// The tax regime.
    pub regime: TaxRegime,
    /// Whether the employee is resident.
    pub resident: bool,
    /// Date of birth.
    pub date_of_birth: Option<Date>,
    /// First day of the month being worked.
    pub month: Date,
    /// Taxable salary of earlier months this tax year.
    pub salary_to_date: Paise,
    /// This month's taxable salary.
    pub salary_this_month: Paise,
    /// This month's fixed taxable pay, projected for each month left.
    pub fixed_this_month: Paise,
    /// Salary from other employers this tax year.
    pub previous_salary: Paise,
    /// Professional tax deducted this tax year, this month included.
    pub professional_tax: Paise,
    /// Tax deducted in earlier months.
    pub tax_to_date: Paise,
    /// Tax deducted by other employers this tax year.
    pub previous_tax: Paise,
}

/// The year's tax and the month's deduction, with the working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxWorking {
    /// Estimated gross salary for the year.
    pub gross: Paise,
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
fn slab_tax(income: Decimal, slabs: &[(Option<i64>, i64)]) -> Result<Decimal, PayrollError> {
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

/// Age on 31 March 2027, the last day of the tax year.
fn age_at_year_end(born: Date) -> i32 {
    let end = TAX_YEAR.1;
    let mut age = end.year() - born.year();
    if (born.month(), born.day()) > (end.month(), end.day()) {
        age -= 1;
    }
    age
}

const NEW_REGIME: [(Option<i64>, i64); 7] = [
    (Some(4_00_000), 0),
    (Some(8_00_000), 5),
    (Some(12_00_000), 10),
    (Some(16_00_000), 15),
    (Some(20_00_000), 20),
    (Some(24_00_000), 25),
    (None, 30),
];
const REGULAR_UNDER_60: [(Option<i64>, i64); 4] = [
    (Some(2_50_000), 0),
    (Some(5_00_000), 5),
    (Some(10_00_000), 20),
    (None, 30),
];
const REGULAR_60_TO_80: [(Option<i64>, i64); 4] = [
    (Some(3_00_000), 0),
    (Some(5_00_000), 5),
    (Some(10_00_000), 20),
    (None, 30),
];
const REGULAR_80_AND_OVER: [(Option<i64>, i64); 3] =
    [(Some(5_00_000), 0), (Some(10_00_000), 20), (None, 30)];

/// The year's tax on the estimated salary and the month's deduction.
///
/// # Errors
/// [`PayrollError`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "the computation in the order of the Act: income, deductions, slabs, rebate, cess"
)]
pub fn monthly_tds(input: &TaxInput) -> Result<Outcome<TaxWorking>, PayrollError> {
    let what = "Income Tax";
    if input.month < TAX_YEAR.0 || input.month > TAX_YEAR.1 {
        return Ok(Outcome::unsupported(
            what,
            "Ledgerly works income tax on salary for the tax year 2026-27 only; the rates for other years were not read",
        ));
    }
    if !input.resident {
        return Ok(Outcome::unsupported(
            what,
            "the tax of a non-resident employee is not built (the s.156 rebate is for residents; other rules were not read)",
        ));
    }
    let months_left = months_left(input.month);
    let projected = Paise::new(
        input
            .fixed_this_month
            .get()
            .checked_mul(i64::from(months_left))
            .ok_or_else(overflow)?,
    );
    let gross = add(
        add(
            add(input.salary_to_date, input.salary_this_month)?,
            projected,
        )?,
        input.previous_salary,
    )?;
    let (sd_cap, pt) = match input.regime {
        TaxRegime::Section202 => (75_000, Paise::ZERO),
        TaxRegime::Regular => (50_000, input.professional_tax),
    };
    let standard_deduction = gross.min(Paise::new(sd_cap * 100)).max(Paise::ZERO);
    let income = gross
        .checked_sub(standard_deduction)?
        .checked_sub(pt)?
        .max(Paise::ZERO);
    let total_income = nearest_ten(income.to_rupees())?;
    let ti = total_income.to_rupees();
    if ti > rs(50_00_000) {
        return Ok(Outcome::unsupported(
            what,
            "total income is above 50,00,000: the surcharge and its marginal relief are not built",
        ));
    }
    let tax = match input.regime {
        TaxRegime::Section202 => slab_tax(ti, &NEW_REGIME)?,
        TaxRegime::Regular => {
            let Some(born) = input.date_of_birth else {
                return Ok(Outcome::unsupported(
                    what,
                    "enter the date of birth: the regular regime's slabs depend on age",
                ));
            };
            let age = age_at_year_end(born);
            // Born on 1 April: sixty (or eighty) on the first day of the next year. As
            // `PayeeAge::senior_citizen` does, the case is left to the user: the circular on it
            // (CBDT 28/2016) could not be opened to be read.
            if (born.month(), born.day()) == (Month::April, 1) && (age == 59 || age == 79) {
                return Ok(Outcome::unsupported(
                    what,
                    "the employee turns sixty or eighty on the first day of the next year; \
                     whether that age is reached on the day before, in this year, is not settled \
                     in what Ledgerly read, and the regular regime's slabs depend on it",
                ));
            }
            if age >= 80 {
                slab_tax(ti, &REGULAR_80_AND_OVER)?
            } else if age >= 60 {
                slab_tax(ti, &REGULAR_60_TO_80)?
            } else {
                slab_tax(ti, &REGULAR_UNDER_60)?
            }
        }
    };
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
    let cess = after_rebate
        .checked_mul(rs(4))
        .and_then(|v| v.checked_div(rs(100)))
        .ok_or_else(overflow)?;
    let annual = nearest_ten(after_rebate.checked_add(cess).ok_or_else(overflow)?)?;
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
        standard_deduction,
        professional_tax: pt,
        total_income,
        tax: to_paise(tax)?,
        rebate: to_paise(rebate)?,
        cess: to_paise(cess)?,
        annual,
        months_left,
        monthly,
    }))
}
