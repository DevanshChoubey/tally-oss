//! Tax deducted on a sum paid to a non-resident: 1961 s.195, and from 1 April 2026 the
//! Income-tax Act 2025 s.393(2) Table Sl. 17.
//!
//! Only the line the books and the party's answers settle is built: "the whole of the other
//! income" of Part II of the First Schedule to the Finance Act of the year, for a payee within
//! the first surcharge threshold, with no treaty claimed and a PAN furnished. Everything else is
//! [`Outcome::Unsupported`].

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate, RoundingRule, money_ops::percent_of};
use serde::{Deserialize, Serialize};

use crate::deduct::NON_FILER_OMITTED;
use crate::error::TdsError;
use crate::nature::DeducteeType;
use crate::regime::{Regime, regime_for};

/// The kind of income a sum to a non-resident is, as a line of Part II of the First Schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NonResidentIncome {
    /// Chargeable in India and none of interest, royalty, fees for technical services,
    /// dividend, capital gains, winnings or investment income: Part II item 1(b)(i)(O) and
    /// 1(b)(ii)(N) "the whole of the other income", item 2(b)(xiv) "any other income".
    OtherIncome,
}

/// The party's answers to the facts the books do not hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonResidentAnswers {
    /// The Part II line the sum falls under; `None` when not answered.
    pub income: Option<NonResidentIncome>,
    /// Whether the payee claims a tax treaty rate (s.90 or s.90A; 2025 Act s.159).
    pub treaty_claimed: Option<bool>,
    /// Whether the sums paid or likely to be paid to the payee in the year, and subject to
    /// the deduction, stay within the first surcharge threshold for its kind.
    pub within_surcharge_threshold: Option<bool>,
}

/// One sum to a non-resident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonResidentInput {
    /// Date of credit or payment, whichever is earlier.
    pub date: Date,
    /// The payee's kind; [`DeducteeType::Company`] is a foreign company here.
    pub deductee: DeducteeType,
    /// The sum.
    pub amount: Paise,
    /// Whether the payee has furnished a PAN.
    pub pan_furnished: bool,
    /// Sums already credited or paid to the payee in the same year and subject to the
    /// deduction, from the books.
    pub year_so_far: Paise,
    /// The party's answers.
    pub answers: NonResidentAnswers,
    /// For 2024-25, whether the payee is a specified person under 1961 s.206AB (for a
    /// non-resident, only one with a permanent establishment in India); `None` when not
    /// answered. Not read from 1 April 2025, when s.206AB was omitted.
    pub non_filer: Option<bool>,
}

/// The deduction on one sum to a non-resident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonResidentWorking {
    /// The Act governing the date.
    pub regime: Regime,
    /// The provision: `195` under the 1961 Act, `393(2) Sl. 17` under the 2025 Act.
    pub provision: String,
    /// The Part II line the sum was worked under, as the party answered it.
    pub income: NonResidentIncome,
    /// The Part II rate.
    pub rate: Rate,
    /// Income-tax at that rate.
    pub income_tax: Paise,
    /// Surcharge (nil within the first threshold).
    pub surcharge: Paise,
    /// Health and Education Cess, 4% of income-tax and surcharge.
    pub cess: Paise,
    /// Income-tax, surcharge and cess.
    pub total: Paise,
}

/// Last day a read Finance Act gives Part II rates for (Finance Act 2026: tax year 2026-27).
const READ_UNTIL: Date = time::macros::date!(2027 - 03 - 31);

/// Health and Education Cess on income-tax and surcharge (Finance (No. 2) Act 2024 s.2(12);
/// Finance Act 2025 s.2(12); Finance Act 2026 s.3(16)).
const CESS_PERCENT: i64 = 4;

/// Works out the deduction on one sum to a non-resident.
///
/// The rate is Part II of the First Schedule to the Finance Act of the year: 30% on the whole of
/// the other income of a person other than a company (items 1(b)(i)(O) and 1(b)(ii)(N)) and 35%
/// on any other income of a foreign company (item 2(b)(xiv)), the same in 2024-25, 2025-26 and
/// 2026-27. Surcharge is nil while the year's sums stay within fifty lakh rupees (an individual,
/// HUF or any other person) or one crore rupees (a firm or a foreign company); beyond that it is
/// refused. Cess is 4% of tax and surcharge. Each amount rounds half up to the paisa.
///
/// # Errors
///
/// [`TdsError::Invalid`] for a negative sum; [`TdsError::Money`] on overflow.
#[allow(
    clippy::too_many_lines,
    reason = "one statutory test read top to bottom, like deduct_tds"
)]
pub fn deduct_non_resident(
    input: &NonResidentInput,
) -> Result<Outcome<NonResidentWorking>, TdsError> {
    if input.amount.is_negative() || input.year_so_far.is_negative() {
        return Err(TdsError::Invalid {
            field: "amount".to_owned(),
            reason: "a sum for TDS cannot be negative".to_owned(),
        });
    }
    let regime = match regime_for(input.date) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if input.date > READ_UNTIL {
        return Ok(Outcome::unsupported(
            "TDS on a sum to a non-resident in 2027-28 or later",
            "The rates in force come from the Finance Act of each year; Ledgerly has read them \
             up to 2026-27.",
        ));
    }
    let provision = match regime {
        Regime::Act1961 => "195",
        Regime::Act2025 => "393(2) Sl. 17",
    };
    let a = input.answers;
    let Some(income) = a.income else {
        return Ok(Outcome::unsupported(
            format!("{provision}: the kind of income"),
            format!(
                "A sum to a party outside India is deducted under s.{provision}. Answer in the \
                 party's TDS details which kind of income the sum is; only other income (none \
                 of interest, royalty, fees for technical services, dividend, capital gains, \
                 winnings or investment income) is worked out."
            ),
        ));
    };
    match a.treaty_claimed {
        None => {
            return Ok(Outcome::unsupported(
                format!("{provision}: is a treaty rate claimed"),
                "The rate in force is the treaty rate where a tax treaty applies (1961 \
                 s.2(37A)(iii)). Answer in the party's TDS details whether the payee claims one.",
            ));
        }
        Some(true) => {
            return Ok(Outcome::unsupported(
                format!("{provision}: a treaty rate"),
                "Treaty rates are not worked out; deduct by hand at the treaty rate.",
            ));
        }
        Some(false) => {}
    }
    if input.date < NON_FILER_OMITTED {
        match input.non_filer {
            None => {
                return Ok(Outcome::unsupported(
                    format!("{provision}: s.206AB specified person"),
                    "Before 1 April 2025 a payee with a permanent establishment in India who has \
                     not filed returns is a specified person under s.206AB. Answer in the \
                     party's TDS details whether it is one.",
                ));
            }
            Some(true) => {
                return Ok(Outcome::unsupported(
                    format!("{provision}: s.206AB higher rate"),
                    "The higher rate for a specified person on a sum to a non-resident is not \
                     worked out; deduct by hand.",
                ));
            }
            Some(false) => {}
        }
    }
    if !input.pan_furnished {
        return Ok(Outcome::unsupported(
            format!("{provision}: a non-resident without a PAN"),
            "The higher rate for a missing PAN, and its exceptions for non-residents, are not \
             worked out; enter the payee's PAN.",
        ));
    }
    // First surcharge threshold for the payee's kind (Part II, "Surcharge on income-tax").
    let threshold = match input.deductee {
        DeducteeType::IndividualHuf | DeducteeType::Other => Paise::new(5_000_000 * 100),
        DeducteeType::Firm | DeducteeType::Company => Paise::new(10_000_000 * 100),
    };
    let year_total = input.year_so_far.checked_add(input.amount)?;
    match a.within_surcharge_threshold {
        None => {
            return Ok(Outcome::unsupported(
                format!("{provision}: surcharge"),
                "Surcharge turns on the sums paid or likely to be paid to the payee in the year. \
                 Answer in the party's TDS details whether they stay within the first surcharge \
                 threshold.",
            ));
        }
        Some(false) => {
            return Ok(Outcome::unsupported(
                format!("{provision}: surcharge past the first threshold"),
                "Surcharge rates above the first threshold are not worked out; deduct by hand.",
            ));
        }
        Some(true) if year_total > threshold => {
            return Ok(Outcome::unsupported(
                format!("{provision}: surcharge past the first threshold"),
                "The books already show more than the first surcharge threshold paid to this \
                 payee this year; surcharge above it is not worked out.",
            ));
        }
        Some(true) => {}
    }
    let rate = match (income, input.deductee) {
        (
            NonResidentIncome::OtherIncome,
            DeducteeType::IndividualHuf | DeducteeType::Firm | DeducteeType::Other,
        ) => Rate(Decimal::from(30)),
        (NonResidentIncome::OtherIncome, DeducteeType::Company) => Rate(Decimal::from(35)),
    };
    let income_tax = percent_of(input.amount, rate, RoundingRule::HalfUpToPaise)?;
    let surcharge = Paise::new(0);
    let cess = percent_of(
        income_tax.checked_add(surcharge)?,
        Rate(Decimal::from(CESS_PERCENT)),
        RoundingRule::HalfUpToPaise,
    )?;
    let total = income_tax.checked_add(surcharge)?.checked_add(cess)?;
    Ok(Outcome::Value(NonResidentWorking {
        regime,
        provision: provision.to_owned(),
        income,
        rate,
        income_tax,
        surcharge,
        cess,
        total,
    }))
}
