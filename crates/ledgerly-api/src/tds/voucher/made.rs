//! Vouchers the program makes itself: from a bank statement line, and from an AI draft the person
//! accepts (round s110).
//!
//! The entry screens work out TDS and TCS on every save ([`Api::apply_tax_at_source`]). A voucher
//! made here has its amounts fixed by something else, the money the bank moved or the bill as it
//! was read, so a tax that would change its lines cannot be put on it. It is refused, saying where
//! to enter it, and never saved without the tax. One the tax leaves alone is saved with its
//! working, as the entry screens save it.

use ledgerly_core::{Outcome, Unsupported};
use ledgerly_model::Voucher;

use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// `voucher` with the working of its TDS or TCS, when no line of it changes. `Unsupported`
    /// when the tax cannot be worked out, or would change a line.
    ///
    /// # Errors
    /// As [`Api::apply_tax_at_source`].
    pub(crate) fn untaxed_at_source(&self, voucher: Voucher) -> Result<Outcome<Voucher>, ApiError> {
        let before = voucher.ledger_lines.clone();
        Ok(match self.apply_tax_at_source(voucher)? {
            Outcome::Value(worked) if worked.ledger_lines == before => Outcome::Value(worked),
            Outcome::Value(_) => Outcome::Unsupported(Unsupported {
                what: "TDS or TCS on a voucher that is not typed".to_owned(),
                reason:
                    "Tax is deducted or collected at source on this voucher, which changes its \
                         lines. Enter it on its voucher screen, where the tax is worked out and \
                         shown."
                        .to_owned(),
            }),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}
