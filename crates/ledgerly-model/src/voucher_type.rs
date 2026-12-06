use ledgerly_core::{TallyRef, VoucherTypeId};
use serde::{Deserialize, Serialize};

/// A voucher type. Users create their own types on top of a [`BaseVoucherKind`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherType {
    /// Identifier.
    pub id: VoucherTypeId,
    /// Name, such as `Sales` or `Sales - Mumbai`.
    pub name: String,
    /// Behaviour it inherits.
    pub base: BaseVoucherKind,
    /// Short form for lists.
    pub abbreviation: String,
    /// Numbering.
    pub numbering: NumberingConfig,
    /// Whether vouchers of this type can be entered.
    pub active: bool,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
    /// "Print voucher after saving": the voucher printing screen opens once a voucher of this
    /// type is saved (help.tallysolutions.com/voucher-types-tally/, read 2026-12-06). The page asks
    /// the user to enable it, so it starts off; a type stored before the option existed reads off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub print_after_save: bool,
    /// What deleting a voucher of this type does to the numbers of the type's other vouchers
    /// (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06): Renumber Vouchers
    /// closes the gap, Retain Original Voucher No. keeps them. Applies to automatic numbering only.
    /// A type stored before the option existed reads Retain, so opening older books never
    /// renumbers them; the seeds of a new company choose for themselves.
    #[serde(default, skip_serializing_if = "Renumbering::is_retain")]
    pub renumber: Renumbering,
}

/// "Renumber Vouchers" or "Retain Original Voucher No." on deletion (round s37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Renumbering {
    /// "Retain Original Voucher No.": deleting voucher 2 of 1, 2, 3 leaves 1, 3.
    #[default]
    Retain,
    /// "Renumber Vouchers": deleting voucher 2 of 1, 2, 3 leaves 1, 2.
    Renumber,
}

impl Renumbering {
    /// Whether this is [`Renumbering::Retain`], the stored default.
    #[must_use]
    pub fn is_retain(&self) -> bool {
        *self == Renumbering::Retain
    }
}

/// The closed set of voucher behaviours in v1 (spec 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BaseVoucherKind {
    /// Cash/bank transfers.
    Contra,
    /// Payment.
    Payment,
    /// Receipt.
    Receipt,
    /// Journal.
    Journal,
    /// Sales.
    Sales,
    /// Purchase.
    Purchase,
    /// Credit note.
    CreditNote,
    /// Debit note.
    DebitNote,
    /// Memorandum (never in the books).
    Memorandum,
    /// Reversing journal (only in scenarios).
    ReversingJournal,
    /// Goods received.
    ReceiptNote,
    /// Goods delivered.
    DeliveryNote,
    /// Goods returned by a customer.
    RejectionIn,
    /// Goods returned to a supplier.
    RejectionOut,
    /// Stock transfer or adjustment.
    StockJournal,
    /// Physical stock count.
    PhysicalStock,
    /// Sales order.
    SalesOrder,
    /// Purchase order.
    PurchaseOrder,
}

/// Numbering of a voucher type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumberingConfig {
    /// How numbers are assigned.
    pub method: NumberingMethod,
    /// When `true`, numbers never change after save (required for sales-side and GST series).
    pub prevent_renumbering: bool,
    /// Text before the number, such as `INV/26-27/`.
    pub prefix: String,
    /// Text after the number.
    pub suffix: String,
    /// Minimum digits, zero-padded.
    pub width: u8,
    /// When the counter restarts.
    pub restart: RestartPeriod,
    /// Named series, if the type uses more than one.
    pub series: Vec<String>,
    /// "Starting Number": the first counter of each numbering period
    /// (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06; round s37). A type
    /// stored before the option existed reads 1, the counter it always started at.
    #[serde(default = "first_counter", skip_serializing_if = "is_first_counter")]
    pub start: u64,
    /// "Prefill with zero": whether the counter is zero-padded to `width` digits ("enter 4 in this
    /// field ... set the next option Prefill with zero to Yes to generate the voucher number as
    /// 0001", same page). A type stored before the option existed reads Yes, as it always padded.
    #[serde(default = "padded", skip_serializing_if = "is_padded")]
    pub prefill_zero: bool,
}

/// The starting counter of a type stored before round s37.
const fn first_counter() -> u64 {
    1
}

/// Whether `start` is the stored default, so files without it stay as they were.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_first_counter(start: &u64) -> bool {
    *start == 1
}

/// The prefill of a type stored before round s37.
const fn padded() -> bool {
    true
}

/// Whether `prefill_zero` is the stored default.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_padded(prefill: &bool) -> bool {
    *prefill
}

/// How voucher numbers are assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NumberingMethod {
    /// Allocated by the engine.
    Automatic,
    /// Allocated by the engine and prefilled on the screen, which may type another number
    /// instead (round s38): "automate the number for vouchers, and manually override the
    /// automated number, if required" (help.tallysolutions.com/use-voucher-numbering-methods/,
    /// read 2026-12-07). A typed number is checked for uniqueness, and the next prefilled number
    /// follows the highest one used (10, typed 21, next 22).
    AutomaticManualOverride,
    /// Allocated by the engine when the voucher is saved, shown as `1<Auto>` until then, so
    /// several computers entering at once never clash (round s38, same page).
    MultiUserAuto,
    /// Typed by the user, checked for uniqueness.
    Manual,
    /// No number.
    None,
}

/// When an automatic counter restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RestartPeriod {
    /// Never.
    Never,
    /// Each financial year.
    Yearly,
    /// Each month.
    Monthly,
}
