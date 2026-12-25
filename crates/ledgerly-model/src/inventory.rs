use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Date, Decimal, GodownId, Hsn, Qty, Rate, StockGroupId,
    StockItemId, TallyRef, UnitId,
};
use serde::{Deserialize, Serialize};

use crate::godown_place::GodownPlace;
use crate::ledger::Taxability;

/// A unit of measure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    /// Identifier.
    pub id: UnitId,
    /// Symbol, such as `pcs`.
    pub symbol: String,
    /// Formal name, such as `Pieces`.
    pub formal_name: String,
    /// Decimal places allowed in quantities.
    pub decimals: u8,
    /// Simple or compound.
    pub kind: UnitKind,
    /// GST unit quantity code.
    pub uqc: Option<String>,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
}

/// Simple or compound unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitKind {
    /// A base unit.
    Simple,
    /// `1 first = factor × second`, such as 1 box = 12 pcs.
    Compound {
        /// Larger unit.
        first: UnitId,
        /// How many `second` in one `first`.
        factor: Decimal,
        /// Smaller unit.
        second: UnitId,
    },
}

/// A stock group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockGroup {
    /// Identifier.
    pub id: StockGroupId,
    /// Name.
    pub name: String,
    /// Parent group.
    pub parent: Option<StockGroupId>,
    /// Ineligible for input credit, set on this stock group. `None` means not set here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ineligible_itc: Option<bool>,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
}

/// A stock item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is a separate setting of the item master, as the product's item form has"
)]
pub struct StockItem {
    /// Identifier.
    pub id: StockItemId,
    /// Name.
    pub name: String,
    /// Alternative names for search.
    pub aliases: Vec<String>,
    /// Stock group.
    pub group: Option<StockGroupId>,
    /// Base unit.
    pub unit: UnitId,
    /// Alternate unit.
    pub alt_unit: Option<AltUnit>,
    /// HSN/SAC.
    pub hsn: Option<Hsn>,
    /// GST rate history, effective-dated.
    pub gst_history: Vec<GstHistory>,
    /// Closing stock valuation method.
    pub valuation: ValuationMethod,
    /// Whether batches are tracked.
    pub batches_enabled: bool,
    /// "Track date of manufacturing" on an item kept in batches: each batch carries its
    /// manufacturing date (<https://help.tallysolutions.com/batches-setup/>, read 2026-11-29).
    /// Added in round s25; older events decode with `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub track_mfg_date: bool,
    /// "Use expiry dates" on an item kept in batches: each batch carries its expiry date (the same
    /// page). Added in round s25; older events decode with `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_expiry_dates: bool,
    /// Opening stock at books-begin.
    pub opening: Vec<OpeningStock>,
    /// Dated standard costs (for [`ValuationMethod::StandardCost`]).
    pub standard_costs: Vec<StandardCost>,
    /// Ineligible for input credit, set on this item. `None` means not set here: the stock group
    /// chain decides next (see `ledgerly_gst::itc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ineligible_itc: Option<bool>,
    /// "Applicable for Reverse Charge" set on this item: a purchase of it is marked reverse charge
    /// unless the purchase sets otherwise (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>,
    /// read 2026-11-29). Added in round s23; older events decode with `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_charge: bool,
    /// The item's price lists, one per price level and Applicable From date (round s25; older
    /// events decode with none). See [`PriceList`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prices: Vec<PriceList>,
    /// Dated standard selling prices per base unit (round s25; older events decode with none):
    /// the selling rate where no price list covers the line. The set up standard selling price
    /// page (<https://help.tallysolutions.com/set-up-standard-selling-price/>, read 2026-11-29):
    /// a Standard Selling Price with an "Applicable From" date and a "Rate per" unit; the rate
    /// applying on the voucher date is picked up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standard_prices: Vec<StandardCost>,
    /// The item's bills of materials (round s25; older events decode with none). See [`Bom`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boms: Vec<Bom>,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
}

/// The item's prices at one price level from one date (round s25).
///
/// Sources, read 2026-11-29: the price list page (<https://help.tallysolutions.com/price-list/>):
/// a price list is set per price level with an Applicable From date; each item has rates and
/// discounts, by quantity slab with From and Less Than, or with both blank for any quantity ("a
/// 1% discount for fewer than 10 units and 2% for 10 to 20 units"); prices revised from a later
/// date are entered under the later Applicable From date. The sales with price list page
/// (<https://help.tallysolutions.com/sales-with-price-list/>): the invoice's rate comes from the
/// list of the selected price level by stock item, voucher date and quantity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceList {
    /// The price level's name.
    pub level: String,
    /// The first date the list applies.
    pub applicable_from: Date,
    /// The quantity slabs.
    pub slabs: Vec<PriceSlab>,
}

/// One quantity slab of a price list: it applies to a quantity `q` with `from <= q < less_than`,
/// a blank bound being no bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceSlab {
    /// From this quantity (inclusive), in the item's unit; `None` is blank.
    pub from: Option<Qty>,
    /// Less than this quantity, in the item's unit; `None` is blank.
    pub less_than: Option<Qty>,
    /// The rate per unit, in rupees.
    pub rate: Rate,
    /// The discount in percent, if any.
    pub discount_percent: Option<Rate>,
}

/// A bill of materials of a stock item (round s25): what makes its unit of manufacture.
///
/// Source, read 2026-11-29: the manage inventory in manufacturing page
/// (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>): an item can have
/// several bills of materials, each with a Name of BOM and a Unit of manufacture ("1 wooden chair"); each line
/// an item, a godown and the quantity "required to create the unit of manufacture", with an
/// optional type (Co-Product, By-Product, Scrap) whose Rate (%) is "the percentage of the cost of
/// production".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bom {
    /// The Name of BOM, unique within the item.
    pub name: String,
    /// The quantity the lines make, in the item's base unit.
    pub unit_of_manufacture: Qty,
    /// The lines.
    pub lines: Vec<BomLine>,
}

/// One line of a bill of materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomLine {
    /// The item consumed or made.
    pub item: StockItemId,
    /// The godown it is consumed from or made into.
    pub godown: GodownId,
    /// The quantity for the unit of manufacture, in the line item's base unit.
    pub qty: Qty,
    /// What the line is.
    pub kind: BomLineKind,
}

/// The type of a bill of materials line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BomLineKind {
    /// A component, consumed.
    Component,
    /// A co-product, made with the given percentage of the cost of production.
    CoProduct {
        /// The Rate (%) of the cost.
        cost_percent: Rate,
    },
    /// A by-product, made with the given percentage of the cost of production.
    ByProduct {
        /// The Rate (%) of the cost.
        cost_percent: Rate,
    },
    /// Scrap, made with the given percentage of the cost of production.
    Scrap {
        /// The Rate (%) of the cost.
        cost_percent: Rate,
    },
}

/// Alternate unit of an item: `base_per_alt` base units make one alternate unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AltUnit {
    /// The alternate unit.
    pub unit: UnitId,
    /// Base units per alternate unit.
    pub base_per_alt: Decimal,
}

/// GST details effective from a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GstHistory {
    /// First date the entry applies (by time of supply).
    pub effective_from: Date,
    /// Taxability.
    pub taxability: Taxability,
    /// Rate in percent.
    pub rate_percent: Option<Rate>,
}

/// Valuation method for closing stock (spec 6.4). LIFO is deliberately absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValuationMethod {
    /// Periodic weighted average cost.
    AverageCost,
    /// First in, first out (annual).
    Fifo,
    /// Rate of the last purchase.
    LastPurchaseCost,
    /// Dated standard cost; no fallback when missing.
    StandardCost,
}

/// Opening stock of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningStock {
    /// Godown.
    pub godown: GodownId,
    /// Batch.
    pub batch: Option<BatchId>,
    /// Quantity in base units.
    pub qty: Qty,
    /// Rate per base unit, in rupees.
    pub rate: Rate,
}

/// A standard cost from a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardCost {
    /// First date.
    pub from: Date,
    /// Rate per base unit, in rupees.
    pub rate: Rate,
}

/// A godown (storage location).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Godown {
    /// Identifier.
    pub id: GodownId,
    /// Name.
    pub name: String,
    /// Parent godown.
    pub parent: Option<GodownId>,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
    /// Which GSTIN of the company the stock here is under (round s111). `None` when the user has
    /// not said, as in every company stored before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gst_place: Option<GodownPlace>,
}

/// A batch of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    /// Identifier.
    pub id: BatchId,
    /// Item.
    pub item: StockItemId,
    /// Batch name or number.
    pub name: String,
    /// Manufacturing date.
    pub mfg: Option<Date>,
    /// Expiry date.
    pub expiry: Option<Date>,
}

/// A cost category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostCategory {
    /// Identifier.
    pub id: CostCategoryId,
    /// Name.
    pub name: String,
}

/// A cost centre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostCentre {
    /// Identifier.
    pub id: CostCentreId,
    /// Name.
    pub name: String,
    /// Category.
    pub category: CostCategoryId,
    /// Parent centre.
    pub parent: Option<CostCentreId>,
}
