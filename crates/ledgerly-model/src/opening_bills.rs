//! A party ledger's opening balance broken up bill by bill (round s26).
//!
//! The currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30), on party ledgers whose invoices of the previous year were raised "at different
//! Foreign Exchange Rates": bill-wise details can be entered "in foreign currency for the Opening
//! Balance of party master", each "with the Rate of Exchange so that the Opening Balance reflects
//! in the base currency", and the total can be broken up "into multiple bills". So each bill has
//! its own amount in the foreign currency and its own rate, and the bills' values in the
//! company's currency make up the ledger's opening balance.
//!
//! Stored beside the ledger, as [`crate::LedgerCurrency`] is, so a ledger record written before
//! round s26 keeps its bytes.

use ledgerly_core::{Date, LedgerId, SignedAmount};
use serde::{Deserialize, Serialize};

use crate::ForexAmount;

/// The bills a bill-wise ledger's opening balance is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningBills {
    /// The ledger.
    pub ledger: LedgerId,
    /// The bills, in the order entered. Their values in the company's currency, Dr positive, add
    /// up to the ledger's opening balance.
    pub bills: Vec<OpeningBill>,
}

/// One bill of an opening balance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningBill {
    /// Bill name (usually the invoice number of the previous year).
    pub name: String,
    /// Bill date: the date of the invoice, before the books begin.
    pub date: Date,
    /// Due date, when one is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Date>,
    /// Value in the company's currency, with its side.
    pub amount: SignedAmount,
    /// The amount in a foreign currency and its rate, for a bill in a foreign currency; the
    /// value is that amount at that rate to the nearest paisa ([`crate::base_value`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forex: Option<ForexAmount>,
}
