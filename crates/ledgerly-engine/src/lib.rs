//! Pure command handlers: each takes a command and `&Books` and returns the events to commit
//! (`Result<Outcome<Vec<Event>>, EngineError>`). Nothing here touches storage.

pub mod bills;
pub mod cost_class;
pub mod credit_limit;
pub mod currency;
pub mod day_order;
mod error;
pub mod forex_vouchers;
pub mod interest;
pub mod locks;
pub mod masters_accounts;
pub mod masters_stock;
pub mod masters_voucher_type;
pub mod numbering;
pub mod opening_bills;
pub mod registration;
pub mod scenario;
pub mod upgrade;
pub mod voucher_class;
pub mod vouchers;

pub use error::EngineError;
