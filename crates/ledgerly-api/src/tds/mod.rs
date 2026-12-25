//! TDS and TCS over a company file (round S25).
//!
//! * [`masters`]: the company's deductor and collector details, and each ledger's TDS/TCS role
//!   (deductee or buyer, nature-of-payment or nature-of-goods ledger, duty ledger).
//! * [`voucher`]: the deduction or collection on one voucher, worked out by `ledgerly-tds` and
//!   stored with the voucher.
//! * [`deposit`]: what a payment's challan deposits: whole rupees, interest and fee.
//! * [`patterns`]: the shapes of a TAN, a BSR code and a challan number.
//! * [`payment`]: the statutory payment of deducted or collected tax, with the challan.
//! * [`reports`]: outstandings and the quarterly return data.
//! * [`untaxed`]: the quarter's sums with no tax on them, which the return names.
//! * [`unworked`]: the working of a voucher saved without one, as an import saves it.
//! * [`statement`]: the quarterly statement as the file the validation utility reads.
//!
//! The behaviour follows the accounting product's public help pages on TDS and TCS
//! (help.tallysolutions.com/tally-prime/india-tds/..., read 2026-11-29); the figures come from the
//! Acts and Rules cited in `ledgerly-tds`.
//!
//! Storage: the company and ledger details are `SettingChanged` events holding JSON (an empty
//! value clears a ledger's role); a voucher's working and a payment's challan are JSON in
//! `Voucher::extra` under [`voucher::TDS_WORKING_KEY`], [`voucher::TCS_WORKING_KEY`] and
//! [`payment::CHALLAN_KEY`].

pub mod deposit;
pub mod masters;
pub mod patterns;
pub mod payment;
pub mod reports;
pub mod statement;
pub mod untaxed;
pub mod unworked;
pub mod voucher;

pub use ledgerly_tds as rules;

/// Which of the two taxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxKind {
    /// Tax deducted at source.
    Tds,
    /// Tax collected at source.
    Tcs,
}

impl TaxKind {
    /// The short name shown to the user.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            TaxKind::Tds => "TDS",
            TaxKind::Tcs => "TCS",
        }
    }
}
