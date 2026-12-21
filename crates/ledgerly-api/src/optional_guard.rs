//! What stops a sale, purchase or note from being made optional (round s110).
//!
//! "An optional voucher does not affect the books"
//! (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21): the returns leave
//! it out, and so does the list of documents issued. A document the portals hold, or one in a
//! period marked filed, would then be missing here with nothing to say so. The questions are the
//! ones asked before a number changes ([`crate::insert_voucher::Holds`]).

use ledgerly_core::Unsupported;
use ledgerly_model::{Books, VoucherStatus};

use crate::bank_voucher::leaves_the_books;
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::insert_voucher::Holds;

impl Api {
    /// The refusal of an alteration that makes a held sale, purchase or note optional, or `None`.
    /// A voucher that is optional already is not looked at.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub(crate) fn optional_guard(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Option<Unsupported>, ApiError> {
        let Command::AlterVoucher(after) = cmd else {
            return Ok(None);
        };
        let Some(before) = books.vouchers.get(&after.id) else {
            return Ok(None);
        };
        let taxed = books
            .masters
            .voucher_types
            .get(&before.type_id)
            .is_some_and(|t| crate::voucher_gst::tax_side(t.base).is_some());
        if !taxed || after.status != VoucherStatus::Optional || !leaves_the_books(before, after) {
            return Ok(None);
        }
        Ok(Holds::read(self, books)?
            .why(before)
            .map(|why| Unsupported {
                what: "making this voucher optional".to_owned(),
                reason: format!(
                    "voucher {} {why}, and an optional voucher is left out of the books and the \
                 returns; keep it regular, or cancel it if the supply did not take place",
                    before
                        .number
                        .as_deref()
                        .map_or_else(|| format!("id {}", before.id.0), str::to_owned)
                ),
            }))
    }
}
