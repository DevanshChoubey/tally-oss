//! How a message names a voucher: by the number the user sees and its date, never by the internal id
//! of the company file, which no screen shows (round s110).

use ledgerly_core::VoucherId;
use ledgerly_model::{Books, Voucher};

/// "voucher 12 dated 2026-10-05", or "a voucher dated 2026-10-05 with no number".
pub(crate) fn voucher_label(v: &Voucher) -> String {
    match v.number.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("voucher {n} dated {}", v.date),
        None => format!("a voucher dated {} with no number", v.date),
    }
}

/// As [`voucher_label`], for the voucher `id` of `books`.
pub(crate) fn voucher_name(books: &Books, id: VoucherId) -> String {
    books.vouchers.get(&id).map_or_else(
        || "a voucher no longer in the books".to_owned(),
        voucher_label,
    )
}
