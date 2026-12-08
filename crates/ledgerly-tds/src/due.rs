//! When deducted or collected tax is due for deposit.
//!
//! * TDS under the 1961 Act: Income-tax Rules 1962 r.30(2) (incometaxindia.gov.in/income-tax-rules,
//!   read 2026-11-29): on or before 30 April for sums credited or paid in March, otherwise within
//!   seven days from the end of the month of deduction. The same in 2023-24: the rule's own
//!   footnotes (wm.incometaxindia.gov.in/w/rule-30-7, read 2026-12-08) show sub-rule (2) last
//!   amended by the IT (Eleventh Amdt.) Rules 2016; later amendments add other sub-rules.
//! * TDS and TCS under the 2025 Act: Income-tax Rules 2026 r.218(2)
//!   (incometaxindia.gov.in/income-tax-rule-2026, read 2026-11-29): the same pattern.
//! * TCS under the 1961 Act: Income-tax Rules 1962 r.37CA(2) (incometaxindia.gov.in/income-tax-rules,
//!   read 2026-11-30): "within one week from the last day of the month in which the collection
//!   is made", with no March exception.
//! * Government offices (r.30(1) / r.218(1)) are not supported.

use ledgerly_core::{Date, Month, Outcome};
use serde::{Deserialize, Serialize};

use crate::error::TdsError;
use crate::regime::{Regime, from_2024_25, regime_for};

/// The kind of office that deducts, for the deposit rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeductorOffice {
    /// An office of the Government.
    Government,
    /// Anyone else.
    Other,
}

/// The last day to deposit tax deducted (`tcs == false`) or collected (`tcs == true`) on `date`.
///
/// # Errors
///
/// [`TdsError::Invalid`] if the due date falls outside the calendar.
pub fn deposit_due_date(
    date: Date,
    tcs: bool,
    office: DeductorOffice,
) -> Result<Outcome<Date>, TdsError> {
    match office {
        DeductorOffice::Government => {
            return Ok(Outcome::unsupported(
                "Deposit due date for a Government office",
                "Government offices deposit under r.30(1) / r.218(1) (same day or by book entry); \
                 Ledgerly does not model those.",
            ));
        }
        DeductorOffice::Other => {}
    }
    let regime = match regime_for(date) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    // Rule 37CA for TCS was not read for 2023-24 (TCS starts with 2024-25).
    if tcs && let Some(refused) = from_2024_25(date, "TCS deposit date before 1 April 2024") {
        return Ok(refused);
    }
    let march_to_april_30 = match (regime, tcs) {
        (Regime::Act1961, true) => false,
        (Regime::Act1961, false) | (Regime::Act2025, _) => true,
    };
    let due = if march_to_april_30 && date.month() == Month::March {
        Date::from_calendar_date(date.year(), Month::April, 30)
    } else {
        let next = date.month().next();
        let year = if next == Month::January {
            date.year() + 1
        } else {
            date.year()
        };
        Date::from_calendar_date(year, next, 7)
    };
    match due {
        Ok(d) => Ok(Outcome::Value(d)),
        Err(e) => Err(TdsError::Invalid {
            field: "date".to_owned(),
            reason: e.to_string(),
        }),
    }
}
