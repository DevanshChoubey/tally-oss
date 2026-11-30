//! The forex gain/loss adjustment journal through the API (round s26): the draft is the report
//! engine's ([`ledgerly_reports::forex::forex_adjustment`]), of the company's Journal type, with
//! the id and number left for posting to assign.
//!
//! Source, read 2026-11-30: <https://help.tallysolutions.com/account-for-forex-gain-or-loss/>
//! (the gain or loss is adjusted by a journal against the forex gain/loss ledger).

use std::collections::BTreeSet;

use ledgerly_core::{Date, LedgerId, Outcome, VoucherId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Voucher};

use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// Drafts the journal that moves the forex gain or loss as of `as_of` to `forex_ledger`, of
    /// the first Journal voucher type, unnumbered and with id 0 so posting assigns both. `None`
    /// when nothing has a gain or loss to adjust. Unsupported when the company has no Journal
    /// type or the report engine cannot value a ledger.
    ///
    /// # Errors
    /// [`ApiError::Stale`] when the cached books are stale, and the report engine's errors.
    pub fn forex_adjustment_draft(
        &self,
        as_of: Date,
        forex_ledger: LedgerId,
    ) -> Result<Outcome<Option<Voucher>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(journal) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Journal)
        else {
            return Ok(Outcome::unsupported(
                "forex adjustment",
                "the company has no Journal voucher type to make the adjustment in",
            ));
        };
        Ok(ledgerly_reports::forex::forex_adjustment(
            books,
            as_of,
            VoucherId(0),
            journal.id,
            forex_ledger,
        )?)
    }

    /// Drafts the journal of a class for forex gain/loss adjustments: of voucher type
    /// `voucher_type`, dated `as_of`, adjusting only the ledgers in `only` against the class's
    /// `forex_ledger`, each with the gain or loss the engine calculates as of that date (the help's
    /// "Account for Forex Gain or Loss", read 2026-11-30). `None` when no selected ledger has a
    /// gain or loss.
    ///
    /// # Errors
    /// [`ApiError::Stale`] when the cached books are stale, and the report engine's errors.
    pub fn forex_class_draft(
        &self,
        voucher_type: VoucherTypeId,
        as_of: Date,
        forex_ledger: LedgerId,
        only: &BTreeSet<LedgerId>,
    ) -> Result<Outcome<Option<Voucher>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(ledgerly_reports::forex::forex_adjustment_of(
            books,
            as_of,
            VoucherId(0),
            voucher_type,
            forex_ledger,
            Some(only),
        )?)
    }
}
