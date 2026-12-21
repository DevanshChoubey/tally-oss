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

/// Why a sale to `party`, a customer ledger with no registration, is in no return, and what to set.
///
/// It is not taken as unregistered: the customer may be registered (then the CGST Rules, rule
/// 46(d), put its GSTIN on the invoice), in an SEZ or outside India, and each is another table. The
/// product does not guess either: a party whose registration details are missing is an exception to
/// resolve ("This exception occurs when certain GST Registration Details are missing or invalid for
/// your party", <https://help.tallysolutions.com/india-gst-faq-tally/>, read 2026-12-21).
pub(crate) fn registration_not_set(party: &str) -> String {
    format!(
        "the customer `{party}` has no GST registration set, so the sale cannot be placed; open the ledger `{party}` and set Registration (Unregistered for a buyer with no GSTIN)"
    )
}
