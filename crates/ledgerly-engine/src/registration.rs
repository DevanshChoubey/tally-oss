//! Recording which of the company's GSTINs a stored voucher belongs to (round s110).
//!
//! When a company takes a second GSTIN, its vouchers so far record none and the returns name them
//! and refuse. The user states which registration they belong to and this records it, as an
//! alteration in the audit trail. It is its own command, because a cancelled voucher needs it too
//! (its number is counted in the documents issued, GSTR-1 Table 13) and no other alteration of a
//! cancelled voucher is allowed. Only the registration changes: no number, amount or date.

use ledgerly_core::{Date, Gstin, VoucherId};
use ledgerly_model::{Books, registration_for};
use ledgerly_store::Event;

use crate::EngineError;
use crate::locks::check_unlocked;

/// Records `gstin` on the voucher `id`. No events when it is recorded already.
///
/// # Errors
/// - [`EngineError::NotFound`] when no voucher has this id.
/// - [`EngineError::PeriodLocked`] when its date is on or before `lock`.
/// - [`EngineError::Invalid`] when the voucher records another GSTIN (that is changed by altering
///   the voucher, where its number is checked), or when `gstin` is not one of the company's.
pub fn record_registration(
    id: VoucherId,
    gstin: &Gstin,
    books: &Books,
    lock: Option<Date>,
) -> Result<Vec<Event>, EngineError> {
    let before = books
        .vouchers
        .get(&id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher {}", id.0),
        })?;
    match &before.rare.gst_registration {
        Some(held) if held == gstin => return Ok(Vec::new()),
        Some(held) => {
            return Err(EngineError::Invalid {
                field: "GSTIN".to_owned(),
                reason: format!("this voucher already records GSTIN {held}"),
            });
        }
        None => {}
    }
    check_unlocked(before.date, lock)?;
    let mut after = before.clone();
    after.rare.gst_registration = Some(gstin.clone());
    registration_for(&books.company, &after).map_err(|e| EngineError::Invalid {
        field: "GSTIN".to_owned(),
        reason: e.to_string(),
    })?;
    Ok(vec![Event::VoucherAltered {
        before: before.clone(),
        after,
    }])
}
