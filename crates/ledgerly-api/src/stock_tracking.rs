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
        self.guard_report(
            crate::security::ReportFacility::StockSummary,
            crate::security::Action::Display,
        )?;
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
    /// the quantity ordered less the quantity moved by the notes and invoices against the order,
    /// less the quantity pre-closed (round s27), with the reasons for pre-close. What is worked out, and what is not, is in [`ledgerly_stock::orders`]. `Unsupported` when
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

impl Api {
    /// The rate and the value of each row of [`Api::order_outstanding`], in the same order (round
    /// s111). A value no page's rule settles is `Unsupported` on its own row; see
    /// [`ledgerly_stock::order_terms`]. The whole is `Unsupported` as the outstandings are.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn order_terms(
        &self,
        side: TrackingSide,
        as_of: Date,
    ) -> Result<Outcome<Vec<ledgerly_stock::order_terms::OrderTerms>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(
            match ledgerly_stock::order_terms::order_terms(books, side, as_of) {
                Ok(rows) => Outcome::Value(rows),
                Err(e) => Outcome::Unsupported(Unsupported {
                    what: "the value of the pending orders".to_owned(),
                    reason: e.to_string(),
                }),
            },
        )
    }

    /// The book a physical count dated `on` is compared with (round s111): the quantity held at
    /// the end of that day, without what the count `altering` itself moved when it is being
    /// altered. `Unsupported` as [`Api::stock_positions`].
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn book_for_count(
        &self,
        on: Date,
        altering: Option<ledgerly_core::VoucherId>,
    ) -> Result<Outcome<Vec<ledgerly_stock::positions::Position>>, ApiError> {
        let Some(count) = altering else {
            return self.stock_positions(on);
        };
        self.guard_report(
            crate::security::ReportFacility::StockSummary,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut without = books.clone();
        without.stock_moves = books
            .stock_moves
            .iter()
            .filter(|m| m.voucher != count)
            .copied()
            .collect::<Vec<_>>()
            .into();
        Ok(match ledgerly_stock::positions::positions(&without, on) {
            Ok(rows) => Outcome::Value(rows),
            Err(e) => Outcome::Unsupported(Unsupported {
                what: "the stock held".to_owned(),
                reason: e.to_string(),
            }),
        })
    }
}

impl Api {
    /// Pre-closes rows of the order outstandings of `side` (round s27): each row's Pre-Close
    /// Quantity and Reason for Pre-Close are kept on its order line, closed on `on` (the report's
    /// date; the report asks no other). One alteration per order voucher touched. The rows are
    /// all checked before any is saved; how the balance counts them is in
    /// [`ledgerly_stock::orders`].
    ///
    /// Source: <https://help.tallysolutions.com/pre-close-sales-order/> and the pre-close section
    /// of <https://help.tallysolutions.com/purchase-orders/> (read 2026-12-01): select the orders
    /// in Sales or Purchase Orders (Due Only), Alt+W, then the quantity and the reason.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when a row names no open order line, its line is already pre-closed,
    /// or the pre-close is refused (more than is pending, no reason, no quantity); otherwise
    /// [`ApiError::Stale`] or a store error.
    pub fn preclose_orders(
        &mut self,
        side: TrackingSide,
        picks: &[ledgerly_stock::orders::PrecloseRequest],
        on: Date,
    ) -> Result<Outcome<Vec<crate::CommandResult>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let altered = ledgerly_stock::orders::preclose_vouchers(books, side, picks, on)
            .map_err(|e| crate::manufacture::stock_invalid("order", e))?;
        let mut done = Vec::with_capacity(altered.len());
        for v in altered {
            match self.execute(crate::Command::AlterVoucher(v))? {
                Outcome::Value(r) => done.push(r),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        Ok(Outcome::Value(done))
    }
}

impl Api {
    /// Pre-closes order voucher `id` completely (the order's Alt+W, round s27): every line still
    /// pending on `on`, for its whole balance as the engine counts it, with `reason`, closed on
    /// `on`. Source: <https://help.tallysolutions.com/pre-close-sales-order/> (read 2026-12-01),
    /// "Pre-Close Order Completely": Alt+W, then the Reason and the Closed on date.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when `id` is not a regular order, nothing of it is pending, or the
    /// pre-close is refused; otherwise [`ApiError::Stale`] or a store error.
    pub fn preclose_order_completely(
        &mut self,
        id: ledgerly_core::VoucherId,
        reason: &str,
        on: Date,
    ) -> Result<Outcome<Vec<crate::CommandResult>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (side, picks) = ledgerly_stock::orders::complete_preclose(books, id, reason, on)
            .map_err(|e| crate::manufacture::stock_invalid("order", e))?;
        self.preclose_orders(side, &picks, on)
    }
}
