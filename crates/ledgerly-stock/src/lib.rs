//! Inventory (spec 6.4): units, positions and valuation over `&[StockMove]`.

pub mod avg;
pub mod fifo;
pub mod journal;
pub mod manufacture;
pub mod negative;
pub mod order_terms;
mod order_tracking;
pub mod orders;
pub mod other_methods;
pub mod over_return;
pub mod positions;
pub mod prices;
mod return_fifo;
mod return_last_cost;
mod return_places;
mod return_settled;
pub mod returns;
pub mod tracking;
pub mod tracking_value;
pub mod units;
mod valuation;

pub use valuation::{
    ProvisionalReason, StockError, StockValuation, ValuationStatus, is_inner_field,
};
