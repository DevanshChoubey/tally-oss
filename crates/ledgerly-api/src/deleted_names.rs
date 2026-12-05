//! Names a deleted master in a refusal.
//!
//! The engine sees only the current books, so a line on a ledger that has since been deleted is
//! refused as an unknown id. The audit log keeps the deleted ledger's snapshot, so the refusal can
//! name it as the user knew it.

use ledgerly_engine::EngineError;
use ledgerly_model::VoucherError;
use ledgerly_store::trail::Trail;

use crate::error::ApiError;

/// `err`, or [`ApiError::DeletedLedger`] when it is an unknown-ledger refusal for a ledger the
/// audit log records as deleted (the name it had when last deleted, from the trail kept beside the
/// books). The refusal stands either way, only its wording changes.
pub(crate) fn name_deleted_ledger(trail: &Trail, err: ApiError) -> ApiError {
    let ApiError::Engine(EngineError::Voucher(VoucherError::UnknownLedger(id))) = &err else {
        return err;
    };
    match trail.deleted_ledger(*id) {
        Some(name) => ApiError::DeletedLedger {
            ledger: *id,
            name: name.to_owned(),
        },
        None => err,
    }
}
