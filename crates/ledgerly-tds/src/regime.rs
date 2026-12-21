//! Which Income-tax Act governs a date.
//!
//! The Income-tax Act 2025 (Act No. 30 of 2025) applies from 1 April 2026, the start of tax year
//! 2026-27; deductions and collections before that fall under the Income-tax Act 1961.
//! Ledgerly's 1961 rule versions start on 1 April 2023. For financial year 2023-24 TDS on
//! payments to residents (round s60), TCS and TDS on a sum to a non-resident (round s61), their
//! deposit dates and the quarterly statements (Forms 26Q, 27Q and 27EQ) are built. Earlier dates
//! are not supported.

use ledgerly_core::{Date, Outcome};
use serde::{Deserialize, Serialize};
use time::macros::date;

/// First day the Income-tax Act 2025 governs deductions and collections.
pub const ACT_2025_START: Date = date!(2026 - 04 - 01);

/// First day Ledgerly has rule versions for (start of financial year 2023-24).
pub const SUPPORTED_FROM: Date = date!(2023 - 04 - 01);

/// First day of financial year 2024-25: a foreign company's other income takes 35% in place of
/// 40% (Finance Act (No. 2) 2024).
pub const FY_2024_25_START: Date = date!(2024 - 04 - 01);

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

/// How a voucher whose TDS is not worked out here is saved with the tax the user worked out: a
/// refusal ends with it. Saving works the tax of every voucher on a ledger with a nature of
/// payment, so a line typed there is refused again; with no such ledger the voucher is saved as
/// typed. The line can be paid, but it has no working for a row of the statement, whose file is then
/// refused, and it is in none of the year's sums.
pub const TDS_BY_HAND: &str = "To save it with a tax you worked out yourself, book the expense on \
     a ledger with no nature of payment, and credit the TDS ledger with the tax and the party \
     with the rest. That tax can be paid with the others, but the quarter's statement file cannot \
     be made here with it, and later bills do not count the sum towards the year's limits.";

/// Added to [`TDS_BY_HAND`] where an earlier bill is what the working stops at.
pub const LATER_BILLS: &str = "The party's later bills of this kind in the year stop at the same \
     earlier sum, so enter them so too.";

/// [`TDS_BY_HAND`] for a sale and its TCS.
pub const TCS_BY_HAND: &str = "To save it with a tax you worked out yourself, book the sale on a \
     ledger with no nature of goods, credit the TCS ledger with the tax and debit the buyer with \
     both. That tax can be paid with the others, but the quarter's statement file cannot be made \
     here with it.";

/// The Act governing a deduction or collection made on `date`.
pub fn regime_for(date: Date) -> Outcome<Regime> {
    if date < SUPPORTED_FROM {
        Outcome::unsupported(
            "TDS/TCS before 1 April 2023",
            "Ledgerly's rule versions start with financial year 2023-24. An earlier voucher is \
             saved on ledgers with no nature of payment or of goods, with the tax you worked out \
             typed on the TDS or TCS ledger.",
        )
    } else if date < ACT_2025_START {
        Outcome::Value(Regime::Act1961)
    } else {
        Outcome::Value(Regime::Act2025)
    }
}
