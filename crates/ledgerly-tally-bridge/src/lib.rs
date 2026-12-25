//! Import from Tally (spec 6.7): HTTP/XML on port 9000 or exported files, staging, mapping and
//! reconciliation.

mod customer_note;
pub mod discover;
pub mod file_export;
mod file_export_gst;
mod file_export_stock;
pub mod file_import;
pub mod import;
mod kept_here;
pub mod mapping;
pub mod migration_check;
pub mod own_gstin;
mod party_history;
pub mod pull;
pub mod reconcile;
pub mod repull;
mod returned_once;
mod same_ledger;
mod seam;
mod stock;
mod supply;
pub mod transport;

pub use seam::{TallyTransport, TransportError};
