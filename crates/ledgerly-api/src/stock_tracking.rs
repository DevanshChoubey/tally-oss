//! Delivery and receipt notes and their tracking numbers (round s25): the bills pending list; and
//! the stock held, for the physical stock voucher.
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

impl Api {
    /// The quantity held per item, godown and batch on `as_of` (opening stock and every movement
    /// to that day, physical counts included), for the Book column of the physical stock voucher
    /// (round s25). A held quantity of zero is not listed. `Unsupported` when the stock engine
    /// cannot work it out (a date before the books begin, or stored moves that do not fit).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn stock_positions(
        &self,
        as_of: Date,
    ) -> Result<Outcome<Vec<ledgerly_stock::positions::Position>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(match ledgerly_stock::positions::positions(books, as_of) {
            Ok(rows) => Outcome::Value(rows),
            Err(e) => Outcome::Unsupported(Unsupported {
                what: "the stock held".to_owned(),
                reason: e.to_string(),
            }),
        })
    }
}

impl Api {
    /// The order outstandings of `side` on `as_of` (round s25): per Order No., party and item,
    /// the quantity ordered less the quantity moved by the notes and invoices against the order.
    /// What is worked out, and what is not, is in [`ledgerly_stock::orders`]. `Unsupported` when
    /// the stored vouchers do not fit.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn order_outstanding(
        &self,
        side: TrackingSide,
        as_of: Date,
    ) -> Result<Outcome<Vec<ledgerly_stock::orders::Outstanding>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(
            match ledgerly_stock::orders::outstanding(books, side, as_of) {
                Ok(rows) => Outcome::Value(rows),
                Err(e) => Outcome::Unsupported(Unsupported {
                    what: "the order outstandings".to_owned(),
                    reason: e.to_string(),
                }),
            },
        )
    }
}
