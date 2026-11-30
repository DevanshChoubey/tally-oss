//! Voucher classes of a voucher type (round s26): for now, the Journal class for forex gain/loss
//! adjustments.
//!
//! The help's "Account for Forex Gain or Loss"
//! (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30) alters the
//! Journal voucher type, names a voucher class, sets "Class for Forex Gain/Loss Adjustments" to Yes
//! and selects the forex gain or loss ledger; a journal of that class then lists the ledgers with a
//! forex gain or loss to adjust. The older Voucher Class for Journals page
//! (<https://help.tallysolutions.com/docs/te9rel54/Creating_Masters/Accounts_Info/Voucher_Class_for_Journals.htm>,
//! read the same day) adds that only ledgers with a gain or loss as of the voucher date appear and
//! the amounts are calculated automatically.
//!
//! Stored beside the voucher type, as [`crate::OpeningBills`] is beside the ledger, so a voucher
//! type record written before round s26 keeps its bytes.

use ledgerly_core::{LedgerId, VoucherTypeId};
use serde::{Deserialize, Serialize};

/// The voucher classes of one voucher type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherClasses {
    /// The voucher type.
    pub voucher_type: VoucherTypeId,
    /// The classes, in the order entered; no two share a name.
    pub classes: Vec<VoucherClass>,
}

/// One voucher class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherClass {
    /// The class's name, for example `Forex Gain Or Loss`.
    pub name: String,
    /// "Class for Forex Gain/Loss Adjustments": the forex gain or loss ledger when Yes.
    pub forex_gain_loss: Option<LedgerId>,
}
