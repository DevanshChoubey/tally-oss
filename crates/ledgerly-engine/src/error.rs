use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, MoneyError, Paise};
use ledgerly_model::{ReservedGroup, ReservedLedger, VoucherError};
use thiserror::Error;

/// Why a command was rejected. Nothing is written when a command errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EngineError {
    /// The voucher breaks a store-free invariant.
    #[error(transparent)]
    Voucher(#[from] VoucherError),
    /// Arithmetic overflow.
    #[error(transparent)]
    Money(#[from] MoneyError),
    /// Reserved groups cannot be deleted.
    #[error("group '{name}' is a reserved group and cannot be deleted")]
    ReservedGroup {
        /// Which reserved group it is.
        reserved: ReservedGroup,
        /// The group's name in these books (it may have been renamed).
        name: String,
    },
    /// Reserved ledgers cannot be deleted.
    #[error("ledger '{name}' is a reserved ledger and cannot be deleted")]
    ReservedLedger {
        /// Which reserved ledger it is.
        reserved: ReservedLedger,
        /// The ledger's name in these books (it may have been renamed).
        name: String,
    },
    /// The master is used by vouchers.
    #[error("in use by {vouchers} voucher(s); remove those first")]
    InUse {
        /// Number of vouchers using it.
        vouchers: usize,
    },
    /// The master cannot be deleted because another master still uses it. Named for the user
    /// so the screen can say what blocks the delete; the user must change or remove that first.
    #[error("{what} is used by {by}; change or remove that first")]
    InUseByMaster {
        /// The master that cannot be deleted, named for the user (for example "unit 'doz'").
        what: String,
        /// The master or dependent that uses it, named for the user (for example "stock item 'Pen'").
        by: String,
    },
    /// The change would make a group its own ancestor.
    #[error("a group cannot be placed under itself or its own sub-group")]
    GroupCycle,
    /// Something referenced does not exist.
    #[error("{what} does not exist")]
    NotFound {
        /// What was looked up.
        what: String,
    },
    /// A name or number is already taken.
    #[error("{what} already exists")]
    Duplicate {
        /// What clashes.
        what: String,
    },
    /// The date is inside a locked period.
    #[error("books are locked up to {until}; unlock the period to change this")]
    PeriodLocked {
        /// Last locked date.
        until: Date,
    },
    /// Sales-side and GST document series are never deleted or renumbered; cancel instead.
    #[error(
        "vouchers in a sales or GST document series cannot be deleted; cancel the voucher instead"
    )]
    SalesSeriesNoDelete,
    /// A settlement exceeds the open amount of a bill.
    #[error(
        "bill '{bill}' has {} open; {} would over-settle it",
        format_inr(*.open),
        format_inr(*.settling)
    )]
    OverSettled {
        /// Bill name.
        bill: String,
        /// Open amount.
        open: Paise,
        /// Amount being settled.
        settling: Paise,
    },
    /// A bill reference on a voucher already in the books cannot be applied, so the bills of its
    /// ledger cannot be worked out until that voucher is corrected (round s110). The voucher
    /// being entered is not at fault.
    #[error(
        "{voucher} has a bill reference that cannot be applied ({source}); correct that voucher first"
    )]
    StoredBillReference {
        /// The voucher at fault, by type, number and date.
        voucher: String,
        /// What is wrong with its reference.
        source: Box<EngineError>,
    },
    /// The voucher number is too long for the document rules.
    #[error("number '{number}' is longer than {max} characters")]
    NumberTooLong {
        /// The number.
        number: String,
        /// Maximum length.
        max: usize,
    },
    /// Any other rejection, with the field and the reason.
    #[error("{field}: {reason}")]
    Invalid {
        /// Field or object.
        field: String,
        /// What is wrong and how to fix it.
        reason: String,
    },
}
