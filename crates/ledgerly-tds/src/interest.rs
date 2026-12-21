//! Interest on tax deducted (or collected) and deposited after its due date.
//!
//! Income-tax Act 2025 s.398(3)(a)(ii): a person who after deducting or collecting "fails to pay
//! the tax as required" pays simple interest "at 1.5% for every month or part of a month on the
//! amount of such tax from the date on which such tax was deducted or collected to the date on
//! which such tax is actually paid"; s.398(3)(b): before the statement is furnished. Read
//! 2026-12-21 in the Gazette print of the Act as enacted
//! (<https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>) and in ICAI's
//! chapter as amended by the Finance Act 2026
//! (<https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>, 13.143 and 13.144).
//!
//! How a part of a month is counted is not settled there. ICAI's illustration 16 counts months
//! from the day of deduction (28-2-2027 to 22-6-2027 is 4 months) and its footnote says the
//! department's processing cell counts each calendar month touched (5 months). Both figures are
//! given, and neither is chosen. The Rules may round the period or the tax further; they could
//! not be read.
//!
//! Interest on tax deducted late (s.398(3)(a)(i), 1% a month) is not worked: the books do not
//! say when a deduction was due and missed. The text of the 1961 Act's s.201(1A) and s.206C(7)
//! was not read, so tax of before 1-4-2026 is refused.

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate, RoundingRule, money_ops::percent_of};
use serde::Serialize;

use crate::error::TdsError;
use crate::regime::{Regime, regime_for};

/// Interest on one deduction deposited late, by the two counts of months in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LateInterest {
    /// Months and part of a month counted from the day of deduction.
    pub months_from_day: u32,
    /// Interest for them.
    pub from_day: Paise,
    /// Calendar months touched, the first and the last included.
    pub calendar_months: u32,
    /// Interest for them.
    pub by_calendar: Paise,
}

/// The interest under s.398(3)(a)(ii) on `tax` deducted or collected on `deducted` and paid on
/// `paid`. Whether the payment is late is the caller's to test, against the due date.
///
/// # Errors
/// [`TdsError::Invalid`] when `paid` is before `deducted`; [`TdsError::Money`] on overflow.
pub fn late_payment_interest(
    tax: Paise,
    deducted: Date,
    paid: Date,
) -> Result<Outcome<LateInterest>, TdsError> {
    match regime_for(deducted) {
        Outcome::Value(Regime::Act2025) => {}
        Outcome::Value(Regime::Act1961) => {
            return Ok(Outcome::unsupported(
                "Interest on late payment, Income-tax Act 1961",
                "the text of s.201(1A) and s.206C(7) was not read; take the interest from the \
                 challan or the department's notice",
            ));
        }
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    let bad = |reason: &str| TdsError::Invalid {
        field: "paid".to_owned(),
        reason: reason.to_owned(),
    };
    if paid < deducted {
        return Err(bad("the tax cannot be paid before it is deducted"));
    }
    let months = |d: Date| i64::from(d.year()) * 12 + i64::from(u8::from(d.month()));
    let touched = months(paid) - months(deducted);
    let part = i64::from(paid.day() > deducted.day());
    let count = |n: i64| u32::try_from(n).map_err(|_| bad("the period is too long"));
    let months_from_day = count((touched + part).max(1))?;
    let calendar_months = count(touched + 1)?;
    let interest = |n: u32| {
        // 1.5% a month.
        let rate = Decimal::new(15, 1)
            .checked_mul(Decimal::from(n))
            .ok_or(ledgerly_core::MoneyError::Overflow)?;
        percent_of(tax, Rate(rate), RoundingRule::HalfUpToPaise)
    };
    Ok(Outcome::Value(LateInterest {
        months_from_day,
        from_day: interest(months_from_day)?,
        calendar_months,
        by_calendar: interest(calendar_months)?,
    }))
}
