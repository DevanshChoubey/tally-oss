//! Delivery and receipt notes and their tracking numbers (round s25): the bills pending list.
//! What is worked out, and what is not, is in [`ledgerly_stock::tracking`].

use ledgerly_core::{Date, Outcome, Unsupported};
use ledgerly_stock::tracking::{Pending, TrackingSide, pending};

use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// The bills pending list of `side` on `as_of`: per tracking number, party and item, the
    /// quantity delivered or received (less rejections) and the quantity billed, where they
    /// differ. `Unsupported` when the stored vouchers do not fit (a tracked line in another unit
    /// than its item's, or a tracked voucher without a party).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn tracking_pending(
        &self,
        side: TrackingSide,
        as_of: Date,
    ) -> Result<Outcome<Vec<Pending>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(match pending(books, side, as_of) {
            Ok(rows) => Outcome::Value(rows),
            Err(e) => Outcome::Unsupported(Unsupported {
                what: "the bills pending list".to_owned(),
                reason: e.to_string(),
            }),
        })
    }
}
