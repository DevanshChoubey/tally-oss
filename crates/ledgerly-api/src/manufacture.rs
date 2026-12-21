//! Bills of materials and the manufacturing journal (round s25): the BOM fill and the amounts of
//! a manufacturing journal, worked out by [`ledgerly_stock::manufacture`].

use std::collections::BTreeMap;

use ledgerly_core::{Date, GodownId, Outcome, Qty, Rate, StockItemId, Unsupported};
use ledgerly_model::{AdditionalCost, BaseVoucherKind, Voucher};
use ledgerly_stock::manufacture::{BomFill, JournalInput, Manufactured, fill, journal_from_fill};

use crate::error::ApiError;
use crate::facade::Api;

/// A stock crate refusal as the engine's, naming its field once: an `Invalid` keeps its own
/// field and reason, and any other error is the reason under `field`. So is one whose field is an
/// inner name of the program.
pub(crate) fn stock_invalid(
    field: &str,
    e: ledgerly_stock::StockError,
) -> ledgerly_engine::EngineError {
    use ledgerly_stock::StockError;
    match e {
        StockError::Invalid { field, reason } if !ledgerly_stock::is_inner_field(&field) => {
            ledgerly_engine::EngineError::Invalid { field, reason }
        }
        e @ (StockError::Invalid { .. }
        | StockError::Money(_)
        | StockError::Unit { .. }
        | StockError::NoStandardCost { .. }
        | StockError::NegativeStockBlocked { .. }) => ledgerly_engine::EngineError::Invalid {
            field: field.to_owned(),
            reason: e.to_string(),
        },
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "used as a map_err function, which hands the error by value"
)]
fn stock_error(e: ledgerly_stock::StockError) -> ApiError {
    ApiError::Engine(stock_invalid("bill of materials", e))
}

impl Api {
    /// The lines of `item`'s bill of materials `bom` for making `qty` of it: each BOM line's
    /// quantity scaled by `qty` over the unit of manufacture. `Unsupported` for an item that does
    /// not exist, a BOM it does not have, or a scaled quantity finer than its unit allows.
    ///
    /// # Errors
    /// [`ApiError::Engine`] for a quantity not above zero, [`ApiError::Stale`] after a saved
    /// change whose reload failed, or a store error.
    pub fn bom_fill(
        &self,
        item: StockItemId,
        bom: &str,
        qty: Qty,
    ) -> Result<Outcome<Vec<BomFill>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(it) = books.masters.stock_items.get(&item) else {
            return Ok(Outcome::Unsupported(Unsupported {
                what: "the bill of materials fill".to_owned(),
                reason: format!("there is no stock item {}", item.0),
            }));
        };
        fill(it, bom, qty, &books.masters).map_err(stock_error)
    }

    /// A manufacturing journal's amounts worked out from its quantities and component rates:
    /// the Cost of Components, the Effective Cost, each co-product, by-product and scrap line's
    /// % of Cost Allocation and the rest to the primary item (what is worked out, and when it is
    /// `Unsupported`, is in [`ledgerly_stock::manufacture::manufacture`]).
    ///
    /// # Errors
    /// [`ApiError::Engine`] for a % of Cost Allocation on a component or outside 0 to 100, a line
    /// of an item that does not exist, [`ApiError::Stale`] after a saved change whose reload
    /// failed, or a store error.
    pub fn manufacture(&self, v: &Voucher) -> Result<Outcome<Manufactured>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        ledgerly_stock::manufacture::manufacture(v, &books.masters).map_err(stock_error)
    }

    /// The manufacturing journal of making `qty` of `item` by its BOM `bom` on `date`, before its
    /// amounts are worked out ([`Api::manufacture`]): the BOM fill with the typed rate of each
    /// component, the product made into `godown` (the company's only godown when `None`), and the
    /// additional costs, in the company's first active Stock Journal voucher type. `Unsupported`
    /// as for [`Api::bom_fill`], or for a component with no rate, no stock journal type, or no
    /// godown given in a company with several.
    ///
    /// # Errors
    /// As [`Api::bom_fill`].
    #[allow(
        clippy::too_many_arguments,
        reason = "each argument is one field the manufacturing journal asks"
    )]
    pub fn bom_journal(
        &self,
        item: StockItemId,
        bom: &str,
        qty: Qty,
        godown: Option<GodownId>,
        rates: BTreeMap<StockItemId, Rate>,
        additional_costs: Vec<AdditionalCost>,
        date: Date,
    ) -> Result<Outcome<Voucher>, ApiError> {
        const WHAT: &str = "the manufacturing journal";
        let fills = match self.bom_fill(item, bom, qty)? {
            Outcome::Value(f) => f,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(vt) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::StockJournal && t.active)
        else {
            return Ok(Outcome::unsupported(
                WHAT,
                "the company has no active Stock Journal voucher type",
            ));
        };
        let godown = match (
            godown,
            books.masters.godowns.keys().collect::<Vec<_>>().as_slice(),
        ) {
            (Some(g), _) => g,
            (None, [only]) => **only,
            (None, _) => {
                return Ok(Outcome::unsupported(
                    WHAT,
                    "the company has several godowns; choose the one the product is made into",
                ));
            }
        };
        let input = JournalInput {
            type_id: vt.id,
            date,
            item,
            godown,
            qty,
            fills,
            rates,
            additional_costs,
        };
        journal_from_fill(input, &books.masters).map_err(stock_error)
    }
}
