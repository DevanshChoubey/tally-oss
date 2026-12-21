use ledgerly_core::{
    BatchId, Date, GodownId, LedgerId, Paise, Qty, SignedAmount, StockItemId, VoucherId,
    VoucherTypeId,
};
use serde::{Deserialize, Serialize};

use crate::company::Company;
use crate::masters::Masters;
use crate::shared_rows::{Rows, SharedMap};
use crate::voucher::{Voucher, VoucherStatus};

/// One ledger posting derived from a voucher line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posting {
    /// Source voucher.
    pub voucher: VoucherId,
    /// Voucher date.
    pub date: Date,
    /// Ledger.
    pub ledger: LedgerId,
    /// Amount and side.
    pub amount: SignedAmount,
    /// Voucher status (scenarios filter on it).
    pub status: VoucherStatus,
    /// Voucher type.
    pub type_id: VoucherTypeId,
}

/// One stock movement derived from an inventory line allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockMove {
    /// Source voucher.
    pub voucher: VoucherId,
    /// Voucher date.
    pub date: Date,
    /// Item.
    pub item: StockItemId,
    /// Godown.
    pub godown: GodownId,
    /// Batch.
    pub batch: Option<BatchId>,
    /// Quantity in, in base units.
    pub qty_in: Qty,
    /// Quantity out, in base units.
    pub qty_out: Qty,
    /// Value of the movement at voucher rate.
    pub value: Paise,
    /// Status of the source voucher. `Books::stock_moves` holds only `Regular` and `PostDated`
    /// moves (the actual stock; a post-dated move counts from its date); `Optional` moves are
    /// carried by the store's projection for a scenario and are never counted as actual stock.
    pub status: VoucherStatus,
    /// The goods came back from a customer: the move of a credit note or a rejection in. They
    /// come back at cost, so `value` (the note's selling price) is not a cost and valuation takes
    /// the move as a negative outward, never as a purchase (`ledgerly_stock::avg`).
    #[serde(default)]
    pub customer_return: bool,
}

/// The read model every pure domain function consumes.
///
/// `postings` and `stock_moves` are sorted by `(date, voucher)`.
///
/// The vouchers, postings and stock movements are held in [`crate::shared_rows`]: a copy of the
/// books shares them with the original, so the books of a large company are handed to a screen
/// without copying them (round s31).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Books {
    /// The company.
    pub company: Company,
    /// All masters.
    pub masters: Masters,
    /// All vouchers, including cancelled ones.
    pub vouchers: SharedMap<VoucherId, Voucher>,
    /// Ledger postings.
    pub postings: Rows<Posting>,
    /// Stock movements.
    pub stock_moves: Rows<StockMove>,
}

/// Which vouchers a computation includes (spec invariant 3).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scenario {
    /// Regular vouchers, plus post-dated ones on or before the as-of date.
    Actual,
    /// [`Scenario::Actual`] plus vouchers with these statuses.
    Including(Vec<VoucherStatus>),
    /// [`Scenario::Actual`] plus the provisional vouchers of these voucher types: every voucher of
    /// a memorandum or reversing journal type listed, and the optional vouchers of any other type
    /// listed. Provisional vouchers of a type not listed stay out.
    WithTypes(Vec<ledgerly_core::VoucherTypeId>),
}
