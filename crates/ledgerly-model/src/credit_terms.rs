//! The credit terms of a party ledger (round s110): its credit limit, and whether its overdue bills
//! are looked at when a voucher raises what it owes.
//!
//! The receivables page (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>,
//! read 2026-12-21): "In Specify Credit Limit enter the limit for the party, if required", and
//! "Credit limits can be defined even when only the overall outstanding balance of a customer or
//! supplier is tracked", so a limit needs no bill-wise tracking.
//!
//! Stored beside the ledger, as [`crate::LedgerCurrency`] is, so a ledger record written before
//! round s110 keeps its bytes and a company without limits stores nothing new.

use ledgerly_core::{LedgerId, Paise};
use serde::{Deserialize, Serialize};

/// The credit terms of one party ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditTerms {
    /// The party's ledger.
    pub ledger: LedgerId,
    /// The most the party may owe, in the company's currency; never negative. `None` is no
    /// limit, zero is no credit at all.
    pub limit: Option<Paise>,
    /// Whether a voucher that raises what the party owes is questioned while the party has a bill
    /// past its due date.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub check_overdue: bool,
}
