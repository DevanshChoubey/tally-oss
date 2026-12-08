//! Which Income-tax Act governs a date.
//!
//! The Income-tax Act 2025 (Act No. 30 of 2025) applies from 1 April 2026, the start of tax year
//! 2026-27; deductions and collections before that fall under the Income-tax Act 1961.
//! Ledgerly's 1961 rule versions start on 1 April 2023. For financial year 2023-24 TDS on
//! payments to residents (round s60), TCS (round s61) and their deposit dates are built; TDS on a
//! sum to a non-resident and the quarterly statements start on 1 April 2024 ([`from_2024_25`]).
//! Earlier dates are not supported.

use ledgerly_core::{Date, Outcome};
use serde::{Deserialize, Serialize};
use time::macros::date;

/// First day the Income-tax Act 2025 governs deductions and collections.
pub const ACT_2025_START: Date = date!(2026 - 04 - 01);

/// First day Ledgerly has rule versions for (start of financial year 2023-24).
pub const SUPPORTED_FROM: Date = date!(2023 - 04 - 01);

/// First day of financial year 2024-25: TDS on a sum to a non-resident and the quarterly
/// statements are built from here.
pub const FY_2024_25_START: Date = date!(2024 - 04 - 01);

/// `what` refused on a date in financial year 2023-24, for the parts built only from 2024-25:
/// their texts for 2023-24 were not read (round s60). `None` from 1 April 2024.
pub fn from_2024_25<T>(date: Date, what: &str) -> Option<Outcome<T>> {
    (date < FY_2024_25_START).then(|| {
        Outcome::unsupported(
            what,
            "Ledgerly's rule versions for this start with financial year 2024-25 (for 2023-24 \
             TDS on payments to residents, TCS and their deposit dates are built); work it out \
             by hand.",
        )
    })
}

/// The Act a deduction or collection falls under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regime {
    /// Income-tax Act 1961 (sections 192 to 196D for TDS, 206C for TCS).
    Act1961,
    /// Income-tax Act 2025 (section 393 for TDS, 394 for TCS).
    Act2025,
}

impl Regime {
    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Regime::Act1961 => "Income-tax Act 1961",
            Regime::Act2025 => "Income-tax Act 2025",
        }
    }
}

/// The Act governing a deduction or collection made on `date`.
pub fn regime_for(date: Date) -> Outcome<Regime> {
    if date < SUPPORTED_FROM {
        Outcome::unsupported(
            "TDS/TCS before 1 April 2023",
            "Ledgerly's rule versions start with financial year 2023-24; work out earlier \
             deductions by hand.",
        )
    } else if date < ACT_2025_START {
        Outcome::Value(Regime::Act1961)
    } else {
        Outcome::Value(Regime::Act2025)
    }
}
