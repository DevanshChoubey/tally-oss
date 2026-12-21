use ledgerly_core::{Date, MoneyError, Paise, Qty, Rate, StockItemId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Closing stock of one item at a date, as computed by a valuation method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockValuation {
    /// Item.
    pub item: StockItemId,
    /// Date valued.
    pub as_of: Date,
    /// Closing quantity in base units.
    pub qty: Qty,
    /// Closing value.
    pub value: Paise,
    /// Unit rate used, in rupees, at full precision.
    pub rate: Option<Rate>,
    /// Final, or provisional with a reason (never silently final).
    pub status: ValuationStatus,
}

/// Whether a valuation is final.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValuationStatus {
    /// Final.
    Final,
    /// Provisional, with the reason.
    Provisional(ProvisionalReason),
}

/// Why a valuation is provisional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProvisionalReason {
    /// The running quantity went below zero.
    NegativeStock {
        /// Item.
        item: StockItemId,
        /// First date it went negative.
        date: Date,
    },
}

/// Stock errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StockError {
    /// Arithmetic overflow.
    #[error(transparent)]
    Money(#[from] MoneyError),
    /// Unit conversion problem.
    #[error("unit conversion: {reason}")]
    Unit {
        /// What is wrong.
        reason: String,
    },
    /// Standard cost valuation with no standard cost on or before the date.
    #[error("no standard cost is dated on or before {date}; enter one on the stock item")]
    NoStandardCost {
        /// Item.
        item: StockItemId,
        /// Date.
        date: Date,
    },
    /// Negative stock under a Block policy.
    #[error("stock item no. {} would go below zero on {date}", item.0)]
    NegativeStockBlocked {
        /// Item.
        item: StockItemId,
        /// Date.
        date: Date,
    },
    /// Any other problem.
    #[error("{}{reason}", heading(field))]
    Invalid {
        /// Field.
        field: String,
        /// Reason.
        reason: String,
    },
}

/// Fields of [`StockError::Invalid`] that are the program's own names, not places a user knows.
/// Their reasons say what is wrong by themselves.
const INNER_FIELDS: [&str; 13] = [
    "adjustments",
    "amount",
    "as_of",
    "batch",
    "inventory_lines",
    "moves",
    "opening",
    "order",
    "party",
    "quantity",
    "standard_costs",
    "type_id",
    "valuation",
];

/// The field as it is said before the reason: nothing for an inner name.
fn heading(field: &str) -> String {
    if is_inner_field(field) {
        String::new()
    } else {
        format!("{field}: ")
    }
}

/// Whether a field of [`StockError::Invalid`] is the program's own name, which a message leaves
/// out.
#[must_use]
pub fn is_inner_field(field: &str) -> bool {
    INNER_FIELDS.contains(&field)
}
