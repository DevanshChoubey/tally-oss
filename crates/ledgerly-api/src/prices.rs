//! Price levels and price lists (round s25): the listed rate and discount for an invoice line.

use ledgerly_core::{Date, Outcome, Qty, StockItemId, Unsupported};
use ledgerly_stock::prices::{ListedPrice, levels, price};

use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// The selling rate and discount of `qty` units of `item` on `date`: from the list of price
    /// level `level` when one is given and covers the line, otherwise the item's standard selling
    /// price on the date (what is worked out is in [`ledgerly_stock::prices`]). `None` when
    /// neither gives a rate; `Unsupported` for an item that does not exist.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn price_for(
        &self,
        item: StockItemId,
        level: Option<&str>,
        date: Date,
        qty: Qty,
    ) -> Result<Outcome<Option<ListedPrice>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(match books.masters.stock_items.get(&item) {
            Some(it) => Outcome::Value(price(it, level, date, qty)),
            None => Outcome::Unsupported(Unsupported {
                what: "the listed price".to_owned(),
                reason: format!("there is no stock item {}", item.0),
            }),
        })
    }

    /// Every price level named by a price list, sorted and once each (a level exists once a list
    /// names it).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, or a store error.
    pub fn price_levels(&self) -> Result<Outcome<Vec<String>>, ApiError> {
        Ok(match self.cached_books()? {
            Outcome::Value(books) => Outcome::Value(levels(books.masters.stock_items.values())),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }
}
