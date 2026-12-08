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
//!   is made", with no March exception. The same in 2023-24: the rule's footnotes
//!   (wm.incometaxindia.gov.in/w/rule-37ca, read 2026-12-08) show its last amendment in 2020.
//! * An office of the Government: r.30(1) (TDS, wm.incometaxindia.gov.in/w/rule-30-7), r.37CA(1)
//!   (TCS, wm.incometaxindia.gov.in/w/rule-37ca) and Rules 2026 r.218(1)
//!   (incometaxindia.gov.in/income-tax-rule-2026), read 2026-12-08: the same day where the tax is
//!   paid without an income-tax challan, otherwise within seven days from the end of the month,
//!   with no March exception
//!   ([`government_deposit_due_date`]). [`deposit_due_date`] does not know how such an office
//!   pays and refuses it.

use ledgerly_core::{Date, Month, Outcome};
use serde::{Deserialize, Serialize};

use crate::error::TdsError;
use crate::regime::{Regime, regime_for};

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
                "an office of the Government deposits by r.30(1) / r.37CA(1) / r.218(1), \
                 which depend on whether it pays with an income-tax challan",
            ));
        }
        DeductorOffice::Other => {}
    }
    let regime = match regime_for(date) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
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

/// The last day for an office of the Government to deposit tax deducted (`tcs == false`) or
/// collected (`tcs == true`) on `date`, paid with an income-tax challan or without one.
///
/// # Errors
///
/// [`TdsError::Invalid`] if the due date falls outside the calendar.
pub fn government_deposit_due_date(
    date: Date,
    tcs: bool,
    with_challan: bool,
) -> Result<Outcome<Date>, TdsError> {
    // The same text for TDS (r.30(1)) and TCS (r.37CA(1)), under either Act (r.218(1)).
    let _ = tcs;
    if let Outcome::Unsupported(u) = regime_for(date) {
        return Ok(Outcome::Unsupported(u));
    }
    if !with_challan {
        return Ok(Outcome::Value(date));
    }
    let next = date.month().next();
    let year = if next == Month::January {
        date.year() + 1
    } else {
        date.year()
    };
    match Date::from_calendar_date(year, next, 7) {
        Ok(d) => Ok(Outcome::Value(d)),
        Err(e) => Err(TdsError::Invalid {
            field: "date".to_owned(),
            reason: e.to_string(),
        }),
    }
}
