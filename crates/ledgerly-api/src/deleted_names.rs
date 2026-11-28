//! Names a deleted master in a refusal.
//!
//! The engine sees only the current books, so a line on a ledger that has since been deleted is
//! refused as an unknown id. The audit log keeps the deleted ledger's snapshot, so the refusal can
//! name it as the user knew it.

use ledgerly_core::LedgerId;
use ledgerly_engine::EngineError;
use ledgerly_model::{MasterSnapshot, VoucherError};
use ledgerly_store::{Event, SqliteStore};

use crate::error::ApiError;
use crate::events::read_all;

/// `err`, or [`ApiError::DeletedLedger`] when it is an unknown-ledger refusal for a ledger the
/// audit log records as deleted. An unreadable log leaves `err` as it was: the refusal stands
/// either way, only its wording changes.
pub(crate) fn name_deleted_ledger(store: &SqliteStore, err: ApiError) -> ApiError {
    let ApiError::Engine(EngineError::Voucher(VoucherError::UnknownLedger(id))) = &err else {
        return err;
    };
    match deleted_ledger_name(store, *id) {
        Some(name) => ApiError::DeletedLedger { ledger: *id, name },
        None => err,
    }
}

/// The name the ledger had when it was last deleted, if the audit log records its deletion.
fn deleted_ledger_name(store: &SqliteStore, id: LedgerId) -> Option<String> {
    let records = read_all(store).ok()?;
    records.into_iter().rev().find_map(|r| {
        if let Event::MasterDeleted(MasterSnapshot::Ledger(l)) = r.event {
            (l.id == id).then_some(l.name)
        } else {
            None
        }
    })
}
