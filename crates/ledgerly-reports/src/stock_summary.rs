//! Stock summary. **Card RP9** implements this module.
//!
//! Frozen interface (plan card RP9):
//!
//! ```text
//! pub fn stock_summary(books: &Books, params: &ReportParams, valuations: &Outcome<Vec<StockValuation>>) -> Result<Outcome<Report>, ReportError>;
//! ```
//!
//! One row per stock item (item-id order) with nine columns: opening, inwards, outwards and
//! closing, each a quantity and a value, and the closing rate. [`Detail::Detailed`] adds a child row per godown the
//! item was held in (depth 1). An item with no opening stock, no movement up to the period end and
//! no supplied valuation has no row.
//!
//! # Where the figures come from
//!
//! * **Quantities** come from `books.stock_moves` and the items' opening stock, in base units:
//!   opening = opening stock + movements before `period.from()`; inwards and outwards = movements
//!   inside the period; closing = opening + inwards - outwards.
//! * **Closing and opening values** are never computed here. The closing value is the supplied
//!   valuation dated `period.to()`; the opening value is the one dated the day before
//!   `period.from()` (as in the profit and loss report). With no earlier movement and no supplied
//!   valuation, the opening value of an item not at standard cost is its opening stock (quantity
//!   x rate, each entry rounded half away from zero to the paisa, as the average cost method
//!   does) and a zero opening quantity is worth zero. Anything else is `Unsupported`.
//! * **Inwards value** is the sum of the voucher values of the receiving movements (a transaction
//!   value, research R3). When a godown transfer in the period receives the item, the inwards
//!   value is `Unsupported`: a transfer's receiving value is not a purchase value. So is that of an
//!   item of which a physical count in the period found more than the book (round s111).
//! * **Outwards value** is the cost consumed: opening + inwards - closing value, which is the
//!   definition of consumption under periodic average cost and annual FIFO (R3 dataset: 1,776.32
//!   and 1,650.00). Last purchase and standard cost have no verified consumption rule, so it is
//!   `Unsupported`. The value on an issuing voucher is a selling price and is never used.
//! * **Goods returned by customers** (`StockMove::customer_return`: a credit note with items, a
//!   rejection in) come back at cost, as a negative outward (`ledgerly_stock::avg` gives the
//!   sources): their quantity comes off the outwards quantity, which is below zero when more came
//!   back than went out in the period, and the note's amount, a selling price, is in no column.
//!   The outwards value is then the cost of what went out less what came back. A note under the
//!   report says so.
//! * **A price cut** (a debit note line with an amount and no quantity) lowers the cost of an
//!   average cost item's first purchase (`ledgerly_stock::returns`), so the closing value falls
//!   with no goods going out. The cost consumed is then opening + inwards - price cuts - closing;
//!   without the third term the cut would show as goods consumed (round s110). A note says so.
//! * A stock journal transfer (round s25: one item on both sides with equal quantities and
//!   amounts, `ledgerly_stock::journal`) is in the godown rows' inwards and outwards but not the
//!   item's: it moves the item between godowns. A godown that received such a transfer has no
//!   inwards value. One that only changes the batch is in the batch rows and in no godown's, and
//!   one that only changes the godown is in no batch's. Any other voucher that receives and issues the item makes the item's inwards
//!   and outwards values `Unsupported`.
//! * A valuation whose quantity differs from the quantity computed here gives an `Unsupported`
//!   value, not a number.
//!
//! # Items with no value (round s96)
//!
//! [`stock_summary_by_item`] takes, besides the valuations, the items that cannot be valued with
//! the reason for each. Such an item keeps its quantities; its opening or closing value, its rate
//! and its consumption hold the reason as `Unsupported`, and a total that includes one of those
//! cells is `Unsupported` too (its text names the item). A filter by item that leaves the item out
//! gives a total without it, which says nothing about it because the filter is in the report.
//!
//! # Godowns, provisional values, totals
//!
//! Stock is valued per item across godowns (spec 6.4). A godown row shows its own quantities and
//! inwards value and `Unsupported` for the other values, except when the item was held in one
//! godown only: then it repeats the item's figures. A `ValuationStatus::Provisional` valuation
//! is a [`Cell::Provisional`] with its reason, as is every figure derived from it, and the notes
//! name the item. Totals: quantities are in different units and stay `Cell::Empty`; a value total
//! sums the shown rows, is provisional when any addend is and `Unsupported` when any is.
//!
//! # Parameters
//!
//! `period` gives the opening and closing dates; `as_of` is not used. Regular and post-dated
//! vouchers count; optional ones only in a named scenario listing `Optional`; cancelled ones
//! never (a scenario naming `Cancelled` is unsupported). `filter.items` restricts the items.
//! `exceptions_only` keeps items with a negative closing quantity or a provisional closing
//! valuation. Unsupported: comparative and monthly columns, and ledger, group and voucher type
//! filters.

mod batches;
mod godowns;
mod valuation;

pub use self::batches::{batch_summary, batch_summary_by_item};
pub use self::godowns::{godown_summary, godown_summary_by_item};

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    BatchId, Date, Decimal, GodownId, Outcome, Paise, PeriodError, Qty, StockItemId, Unsupported,
    VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, Scenario, StockItem, StockMove, ValuationMethod, VoucherStatus,
};
use ledgerly_stock::StockValuation;

use crate::{
    Cell, ColumnHeader, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportKind,
    ReportParams, ReportRow, RowKind,
};

use self::valuation::{Val, addend, closing_rate, closing_value, opening_value, outwards_value};

/// The label of the closing value column, which the Stock Valuation Methods columns copy.
pub(crate) const CLOSING_VALUE: &str = "Closing value";

/// Column labels, in cell order.
const COLUMN_LABELS: [&str; 9] = [
    "Opening quantity",
    "Opening value",
    "Inwards quantity",
    "Inwards value (at voucher rate)",
    "Outwards quantity",
    "Outwards value (cost of consumption)",
    "Closing quantity",
    CLOSING_VALUE,
    "Closing rate",
];

/// Note shown under every stock summary.
const BASIS_NOTE: &str = "Stock is valued per item across godowns. Inwards values are at voucher rates; outwards values are the cost of stock consumed (opening + inwards - closing).";

/// Note shown when goods customers returned are in the period's figures.
const RETURNS_NOTE: &str = "Goods returned by customers come back at cost and are taken off the outwards, not added to the inwards.";

/// Note shown when a debit note with an amount and no quantity is in the period's figures.
const CUTS_NOTE: &str = "A debit note with an amount and no quantity lowers the cost of the first purchase, so it is taken off the outwards value too; inwards values stay at voucher rates.";

/// Builds the stock summary for `params.period` (module docs).
///
/// `valuations` holds the closing valuation of each item dated `params.period.to()` and, when the
/// opening value is needed, the valuation dated the day before `params.period.from()`.
///
/// # Errors
/// [`ReportError::Invalid`] when `params.kind` is not a stock summary, the period starts before
/// the books begin, a valuation is dated neither at the period end nor the day before its start
/// or is given twice for one item, or stored stock data is malformed (negative quantity or
/// value, a movement that both receives and issues, a value without a quantity, a movement
/// before the books begin); [`ReportError::NotFound`] when a movement, valuation or filter names
/// an item, godown or voucher that does not exist; [`ReportError::Money`] on overflow.
pub fn stock_summary(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
) -> Result<Outcome<Report>, ReportError> {
    stock_summary_by_item(books, params, valuations, &[])
}

/// The start of the `what` of every `Unsupported` cell of a stock summary: a value, a rate or a
/// total the engine does not show. The screen recognises a refused stock figure by it
/// (`ledgerly_api::STOCK_UNSHOWN`) and never by the words of the reason. A refusal of the whole
/// report is an `Outcome::Unsupported`, not a cell, so it is not covered.
pub const UNSHOWN: &str = "stock summary: ";

/// An item whose value cannot be given at one date (round s96).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedValuation {
    /// The item.
    pub item: StockItemId,
    /// The date of the value: the period end, or the day before the period starts.
    pub as_of: Date,
    /// Why there is no value; it names the entry that is the cause.
    pub why: Unsupported,
}

/// [`stock_summary`] where some items have no value: each item in `refused` keeps its quantities
/// and has no value, rate or consumption, with the reason in those cells, and every total that
/// includes one of those cells is `Unsupported` and says so. The other items and the totals
/// that do not include the item (a filter by item leaves it out) are shown as usual.
///
/// # Errors
/// As [`stock_summary`]; also [`ReportError::Invalid`] when an item is both valued and refused
/// for one date, or refused for a date other than the period end or the day before its start.
pub fn stock_summary_by_item(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
    refused: &[RefusedValuation],
) -> Result<Outcome<Report>, ReportError> {
    if params.kind != ReportKind::StockSummary {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the stock summary engine only runs the stock summary".to_owned(),
        });
    }
    let collected = match collect(books, params, valuations, refused, params.detail)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    for built in collected.items {
        rows.push(built.row);
        rows.extend(built.godown_rows.into_iter().map(|part| part.row));
        shown.push(built.vals);
    }
    Ok(Outcome::Value(Report {
        title: "Stock Summary".to_owned(),
        params: params.clone(),
        columns: column_headers(),
        rows,
        totals: totals(&shown)?,
        notes: collected.notes,
    }))
}

/// The column headers, in cell order.
fn column_headers() -> Vec<ColumnHeader> {
    COLUMN_LABELS
        .iter()
        .map(|label| ColumnHeader {
            label: (*label).to_owned(),
            period: None,
        })
        .collect()
}

/// The items the report shows, with their godown parts when `detail` is detailed, and the notes.
struct Collected {
    items: Vec<BuiltItem>,
    notes: Vec<String>,
}

/// Everything the stock summary and the godown summary share (module docs).
fn collect(
    books: &Books,
    params: &ReportParams,
    valuations: &Outcome<Vec<StockValuation>>,
    refused: &[RefusedValuation],
    detail: Detail,
) -> Result<Outcome<Collected>, ReportError> {
    if let Some(unsupported) = unsupported_params(params) {
        return Ok(unsupported);
    }
    if let Some(unsupported) =
        crate::scenario::missing_moves(books, &params.scenario, params.period.to())?
    {
        return Ok(unsupported);
    }
    let from = params.period.from();
    if from < books.company.books_begin {
        return Err(ReportError::Invalid {
            field: "period".to_owned(),
            reason: format!(
                "the period starts on {from}, before the books begin on {}",
                books.company.books_begin
            ),
        });
    }
    let day_before = from.previous_day().ok_or(PeriodError::OutOfRange)?;
    let table = match valuation_table(books, valuations, refused, day_before, params.period.to())? {
        Outcome::Value(table) => table,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let flows = collect_flows(books, params)?;
    let wanted = wanted_items(books, params)?;
    let mut items = Vec::new();
    let mut notes = vec![BASIS_NOTE.to_owned()];
    let mut returned = false;
    let mut cut = false;
    for item in books.masters.stock_items.values() {
        if wanted.as_ref().is_some_and(|w| !w.contains(&item.id)) {
            continue;
        }
        let flow = flows.get(&item.id);
        if flow.is_none() && !table.has(item.id) {
            continue;
        }
        let built = build_item(books, item, flow, &table, detail)?;
        if params.exceptions_only && !built.exception {
            continue;
        }
        notes.extend(built.vals.provisional_notes(&item.name));
        returned |= flow.is_some_and(|f| f.returned);
        cut |= flow.is_some_and(|f| !f.cut.is_zero());
        items.push(built);
    }
    if cut {
        notes.insert(1, CUTS_NOTE.to_owned());
    }
    if returned {
        notes.insert(1, RETURNS_NOTE.to_owned());
    }
    Ok(Outcome::Value(Collected { items, notes }))
}

/// Parameters this card does not compute.
fn unsupported_params<T>(params: &ReportParams) -> Option<Outcome<T>> {
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_) | ColumnSpec::Monthly | ColumnSpec::Layout(_) => {
            return Some(Outcome::unsupported(
                "stock summary: comparative or monthly columns",
                "only the single opening/inwards/outwards/closing layout is computed; run one report per period",
            ));
        }
        ColumnSpec::ValuationMethods => {
            return Some(Outcome::unsupported(
                "stock summary: stock valuation method columns",
                "the columns by valuation method are laid out by `valuation_columns` for the stock summary alone",
            ));
        }
    }
    let filter = &params.filter;
    if !(filter.ledgers.is_empty() && filter.groups.is_empty() && filter.voucher_types.is_empty()) {
        return Some(Outcome::unsupported(
            "stock summary: ledger, group or voucher type filters",
            "these filters do not apply to stock; filter by item instead",
        ));
    }
    match &params.scenario {
        Scenario::Actual => {}
        Scenario::WithTypes(_) => {
            return Some(Outcome::unsupported(
                "stock summary: a scenario naming voucher types",
                "only the stock movements of the actual books are kept",
            ));
        }
        Scenario::Including(statuses) => {
            if statuses.contains(&VoucherStatus::Cancelled) {
                return Some(Outcome::unsupported(
                    "stock summary: cancelled vouchers in a named scenario",
                    "a cancelled voucher keeps no stock movement to include",
                ));
            }
        }
    }
    None
}

/// The items the filter selects, or `None` for all.
fn wanted_items(
    books: &Books,
    params: &ReportParams,
) -> Result<Option<BTreeSet<StockItemId>>, ReportError> {
    if params.filter.items.is_empty() {
        return Ok(None);
    }
    for id in &params.filter.items {
        if !books.masters.stock_items.contains_key(id) {
            return Err(ReportError::NotFound {
                what: format!("stock item {} named by the filter", id.0),
            });
        }
    }
    Ok(Some(params.filter.items.iter().copied().collect()))
}

/// The supplied valuations, by item.
struct Table<'a> {
    books: &'a Books,
    opening: BTreeMap<StockItemId, &'a StockValuation>,
    closing: BTreeMap<StockItemId, &'a StockValuation>,
    /// The items with no value at the day before the period starts, and why.
    no_opening: BTreeMap<StockItemId, &'a Unsupported>,
    /// The items with no value at the period end, and why.
    no_closing: BTreeMap<StockItemId, &'a Unsupported>,
}

impl Table<'_> {
    fn has(&self, item: StockItemId) -> bool {
        self.opening.contains_key(&item)
            || self.closing.contains_key(&item)
            || self.no_opening.contains_key(&item)
            || self.no_closing.contains_key(&item)
    }
}

fn valuation_table<'a>(
    books: &'a Books,
    input: &'a Outcome<Vec<StockValuation>>,
    refused: &'a [RefusedValuation],
    day_before: Date,
    to: Date,
) -> Result<Outcome<Table<'a>>, ReportError> {
    let valuations = match input {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => {
            return Ok(Outcome::unsupported(
                format!("stock summary: stock valuation ({})", u.what),
                format!("stock cannot be valued: {}", u.reason),
            ));
        }
    };
    let mut table = Table {
        books,
        opening: BTreeMap::new(),
        closing: BTreeMap::new(),
        no_opening: BTreeMap::new(),
        no_closing: BTreeMap::new(),
    };
    add_refused(&mut table, refused, day_before, to)?;
    for v in valuations {
        if !books.masters.stock_items.contains_key(&v.item) {
            return Err(ReportError::NotFound {
                what: format!("stock item {} named by a valuation", v.item.0),
            });
        }
        let slot = if v.as_of == to {
            &mut table.closing
        } else if v.as_of == day_before {
            &mut table.opening
        } else {
            return Err(ReportError::Invalid {
                field: "valuations".to_owned(),
                reason: format!(
                    "valuation of item {} is dated {} but the report needs {day_before} (opening) or {to} (closing)",
                    v.item.0, v.as_of
                ),
            });
        };
        if slot.insert(v.item, v).is_some() {
            return Err(ReportError::Invalid {
                field: "valuations".to_owned(),
                reason: format!("item {} is valued twice for {}", v.item.0, v.as_of),
            });
        }
    }
    for v in valuations {
        let clash = (table.no_opening.contains_key(&v.item) && v.as_of == day_before)
            || (table.no_closing.contains_key(&v.item) && v.as_of == to);
        if clash {
            return Err(ReportError::Invalid {
                field: "valuations".to_owned(),
                reason: format!(
                    "item {} is both valued and refused for {}",
                    v.item.0, v.as_of
                ),
            });
        }
    }
    Ok(Outcome::Value(table))
}

/// Records the items with no value, by date.
fn add_refused<'a>(
    table: &mut Table<'a>,
    refused: &'a [RefusedValuation],
    day_before: Date,
    to: Date,
) -> Result<(), ReportError> {
    for r in refused {
        if !table.books.masters.stock_items.contains_key(&r.item) {
            return Err(ReportError::NotFound {
                what: format!("stock item {} named by a refused valuation", r.item.0),
            });
        }
        let slot = if r.as_of == to {
            &mut table.no_closing
        } else if r.as_of == day_before {
            &mut table.no_opening
        } else {
            return Err(ReportError::Invalid {
                field: "valuations".to_owned(),
                reason: format!(
                    "the refusal for item {} is dated {} but the report needs {day_before} (opening) or {to} (closing)",
                    r.item.0, r.as_of
                ),
            });
        };
        slot.insert(r.item, &r.why);
    }
    Ok(())
}

/// Quantities of one item in one godown.
#[derive(Clone, Copy)]
struct Flow {
    open: Decimal,
    inwards: Decimal,
    outwards: Decimal,
    in_value: Paise,
}

impl Flow {
    const ZERO: Flow = Flow {
        open: Decimal::ZERO,
        inwards: Decimal::ZERO,
        outwards: Decimal::ZERO,
        in_value: Paise::ZERO,
    };

    fn closing(&self) -> Result<Decimal, ReportError> {
        let pool = dec_add(self.open, self.inwards, "closing quantity")?;
        pool.checked_sub(self.outwards)
            .ok_or_else(|| overflow("closing quantity"))
    }

    /// Adds the net quantity a transfer brings (or, below zero, takes); `true` when it brings some.
    fn take_transfer(&mut self, net: Decimal) -> Result<bool, ReportError> {
        if net > Decimal::ZERO {
            self.inwards = dec_add(self.inwards, net, "inward quantity")?;
            return Ok(true);
        }
        self.outwards = dec_add(self.outwards, net.abs(), "outward quantity")?;
        Ok(false)
    }

    fn plus(&self, other: &Flow) -> Result<Flow, ReportError> {
        Ok(Flow {
            open: dec_add(self.open, other.open, "opening quantity")?,
            inwards: dec_add(self.inwards, other.inwards, "inward quantity")?,
            outwards: dec_add(self.outwards, other.outwards, "outward quantity")?,
            in_value: self.in_value.checked_add(other.in_value)?,
        })
    }
}

/// Everything known about one item's quantities.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate fact about the period's movements"
)]
#[derive(Default)]
struct ItemFlow {
    by_godown: BTreeMap<GodownId, Flow>,
    /// The same quantities by batch (`None`: stock with no batch), for the batch summary.
    by_batch: BTreeMap<Option<BatchId>, Flow>,
    /// Some included movement is dated before the period starts.
    moves_before: bool,
    /// Per voucher dated inside the period: whether it receives and whether it issues the item.
    /// Stock journal transfers are not listed (round s25).
    directions: BTreeMap<VoucherId, (bool, bool)>,
    /// The stock journal transfers of the item inside the period (round s25): the quantity moved
    /// from one godown to another, and the godowns and the batches that received some.
    transferred: Decimal,
    transfer_godowns: BTreeSet<GodownId>,
    transfer_batches: BTreeSet<Option<BatchId>>,
    /// The debit notes of the period with an amount and no quantity (round s110): they come off
    /// the first purchase's cost (`ledgerly_stock::returns`).
    cut: Paise,
    /// Receipt note tracking numbers change the item's inward cost inside the period (round
    /// s25): a bill at another rate than its note, or a rejection out against one.
    revalued: bool,
    /// A physical count found more than the book inside the period (round s111): goods in with no
    /// value of their own.
    found: bool,
    /// Customers returned goods inside the period.
    returned: bool,
}

impl ItemFlow {
    /// Why the item has no inwards value for the period, when a receipt in it has none.
    fn unvalued(&self) -> Option<&'static str> {
        if self.revalued {
            Some(REVALUED)
        } else if self.found {
            Some(FOUND)
        } else {
            None
        }
    }

    /// A voucher in the period both receives and issues the item (a godown transfer).
    fn has_transfer(&self) -> bool {
        self.directions
            .values()
            .any(|&(received, issued)| received && issued)
    }

    /// The item's own figures: the godowns added up, less the stock journal transfers, which
    /// move the item between godowns and so are neither inwards nor outwards of the item.
    fn total(&self) -> Result<Flow, ReportError> {
        let mut sum = Flow::ZERO;
        for flow in self.by_godown.values() {
            sum = sum.plus(flow)?;
        }
        let less = |a: Decimal, what: &str| {
            a.checked_sub(self.transferred)
                .ok_or_else(|| overflow(what))
        };
        Ok(Flow {
            open: sum.open,
            inwards: less(sum.inwards, "inward quantity")?,
            outwards: less(sum.outwards, "outward quantity")?,
            in_value: sum.in_value,
        })
    }

    /// The godown received stock by a stock journal transfer in the period.
    fn transfer_into(&self, godown: GodownId) -> bool {
        self.transfer_godowns.contains(&godown)
    }

    /// Adds the lines of one stock journal transfer of the period. What a godown sends and
    /// receives on the one voucher is taken together, and so is what a batch does: goods that
    /// change batch in a godown neither enter nor leave the godown, and goods that change godown
    /// neither enter nor leave the batch. No value: a transfer's is not a purchase value.
    fn add_transfer(&mut self, lines: &[&StockMove]) -> Result<(), ReportError> {
        let mut godowns: BTreeMap<GodownId, Decimal> = BTreeMap::new();
        let mut batches: BTreeMap<Option<BatchId>, Decimal> = BTreeMap::new();
        for m in lines {
            let moved = m
                .qty_in
                .0
                .checked_sub(m.qty_out.0)
                .ok_or_else(|| overflow("transfer"))?;
            for net in [
                godowns.entry(m.godown).or_default(),
                batches.entry(m.batch).or_default(),
            ] {
                *net = dec_add(*net, moved, "transfer")?;
            }
        }
        for (godown, net) in godowns {
            let flow = self.by_godown.entry(godown).or_insert(Flow::ZERO);
            if flow.take_transfer(net)? {
                self.transferred = dec_add(self.transferred, net, "transfer")?;
                self.transfer_godowns.insert(godown);
            }
        }
        for (batch, net) in batches {
            let flow = self.by_batch.entry(batch).or_insert(Flow::ZERO);
            if flow.take_transfer(net)? {
                self.transfer_batches.insert(batch);
            }
        }
        Ok(())
    }
}

fn overflow(what: &str) -> ReportError {
    ReportError::Invalid {
        field: what.to_owned(),
        reason: "decimal overflow".to_owned(),
    }
}

fn dec_add(a: Decimal, b: Decimal, what: &str) -> Result<Decimal, ReportError> {
    a.checked_add(b).ok_or_else(|| overflow(what))
}

fn known_godown(books: &Books, godown: GodownId, by: &str) -> Result<(), ReportError> {
    if books.masters.godowns.contains_key(&godown) {
        Ok(())
    } else {
        Err(ReportError::NotFound {
            what: format!("godown {} named by {by}", godown.0),
        })
    }
}

/// Seeds every item's godown quantities with its opening stock.
fn add_opening_stock(
    books: &Books,
    flows: &mut BTreeMap<StockItemId, ItemFlow>,
) -> Result<(), ReportError> {
    for item in books.masters.stock_items.values() {
        for o in &item.opening {
            if o.qty.0.is_sign_negative() || o.rate.0.is_sign_negative() {
                return Err(ReportError::Invalid {
                    field: "opening".to_owned(),
                    reason: format!("item {} has a negative opening quantity or rate", item.id.0),
                });
            }
            known_godown(
                books,
                o.godown,
                &format!("the opening stock of item {}", item.id.0),
            )?;
            let item_flow = flows.entry(item.id).or_default();
            for flow in [
                item_flow.by_godown.entry(o.godown).or_insert(Flow::ZERO),
                item_flow.by_batch.entry(o.batch).or_insert(Flow::ZERO),
            ] {
                flow.open = dec_add(flow.open, o.qty.0, "opening quantity")?;
            }
        }
    }
    Ok(())
}

fn collect_flows(
    books: &Books,
    params: &ReportParams,
) -> Result<BTreeMap<StockItemId, ItemFlow>, ReportError> {
    let mut flows: BTreeMap<StockItemId, ItemFlow> = BTreeMap::new();
    add_opening_stock(books, &mut flows)?;
    let to = params.period.to();
    let transfers = ledgerly_stock::journal::valuation_moves(books, to).transfers;
    let tracking = ledgerly_stock::tracking_value::tracking_valuation(books, to).map_err(|e| {
        ReportError::Invalid {
            field: "stock_moves".to_owned(),
            reason: e.to_string(),
        }
    })?;
    let mut moved: BTreeMap<(StockItemId, VoucherId), Vec<&StockMove>> = BTreeMap::new();
    for m in &books.stock_moves {
        if m.date > to || !counts(books, m, &params.scenario)? {
            continue;
        }
        check_move(books, m)?;
        let item_flow = flows.entry(m.item).or_default();
        let before = m.date < params.period.from();
        if !before && transfers.contains(&(m.voucher, m.item)) {
            moved.entry((m.item, m.voucher)).or_default().push(m);
            continue;
        }
        for flow in [
            item_flow.by_godown.entry(m.godown).or_insert(Flow::ZERO),
            item_flow.by_batch.entry(m.batch).or_insert(Flow::ZERO),
        ] {
            add_move(flow, m, before)?;
        }
        if before {
            item_flow.moves_before = true;
        } else {
            let seen = item_flow
                .directions
                .entry(m.voucher)
                .or_insert((false, false));
            // A customer's return is a negative outward, not a receipt.
            seen.0 |= !m.qty_in.0.is_zero() && !m.customer_return;
            seen.1 |= !m.qty_out.0.is_zero() || m.customer_return;
            item_flow.returned |= m.customer_return;
            item_flow.found |=
                !m.qty_in.0.is_zero() && ledgerly_stock::journal::is_count(books, m.voucher);
        }
    }
    for ((item, _), lines) in &moved {
        flows.entry(*item).or_default().add_transfer(lines)?;
    }
    add_price_cuts(books, params, &mut flows)?;
    for item in books.masters.stock_items.values() {
        if tracking.adjusts(item.id, params.period.from(), to) {
            flows.entry(item.id).or_default().revalued = true;
        }
    }
    Ok(flows)
}

/// Notes the price cuts of the period on the average cost items they change (module docs).
fn add_price_cuts(
    books: &Books,
    params: &ReportParams,
    flows: &mut BTreeMap<StockItemId, ItemFlow>,
) -> Result<(), ReportError> {
    for v in books.vouchers.values() {
        let live = match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => true,
            VoucherStatus::Optional | VoucherStatus::Cancelled => false,
        };
        if !live
            || v.inventory_lines.is_empty()
            || v.rare.customer_debit_note
            || !params.period.contains(v.date)
            || books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_none_or(|t| t.base != BaseVoucherKind::DebitNote)
        {
            continue;
        }
        for line in v.inventory_lines.iter().filter(|l| l.qty.0.is_zero()) {
            let average = books
                .masters
                .stock_items
                .get(&line.item)
                .is_some_and(|i| i.valuation == ValuationMethod::AverageCost);
            if average {
                let flow = flows.entry(line.item).or_default();
                flow.cut = flow.cut.checked_add(line.amount)?;
            }
        }
    }
    Ok(())
}

/// Adds one movement to a godown's or a batch's quantities: to the opening when it is dated
/// `before` the period, else to the inwards or outwards (and the inwards value). Goods a customer
/// returned come off the outwards.
fn add_move(flow: &mut Flow, m: &StockMove, before: bool) -> Result<(), ReportError> {
    if before {
        flow.open = dec_add(flow.open, m.qty_in.0, "opening quantity")?
            .checked_sub(m.qty_out.0)
            .ok_or_else(|| overflow("opening quantity"))?;
    } else if m.customer_return {
        flow.outwards = flow
            .outwards
            .checked_sub(m.qty_in.0)
            .ok_or_else(|| overflow("outward quantity"))?;
    } else {
        flow.inwards = dec_add(flow.inwards, m.qty_in.0, "inward quantity")?;
        flow.outwards = dec_add(flow.outwards, m.qty_out.0, "outward quantity")?;
        if !m.qty_in.0.is_zero() {
            flow.in_value = flow.in_value.checked_add(m.value)?;
        }
    }
    Ok(())
}

/// Whether the movement's voucher is in the scenario.
fn counts(books: &Books, m: &StockMove, scenario: &Scenario) -> Result<bool, ReportError> {
    let voucher = books
        .vouchers
        .get(&m.voucher)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("voucher {} named by a stock movement", m.voucher.0),
        })?;
    Ok(match voucher.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Cancelled => false,
        VoucherStatus::Optional => match scenario {
            Scenario::Actual | Scenario::WithTypes(_) => false,
            Scenario::Including(statuses) => statuses.contains(&VoucherStatus::Optional),
        },
    })
}

fn check_move(books: &Books, m: &StockMove) -> Result<(), ReportError> {
    let bad = |reason: String| ReportError::Invalid {
        field: "stock_moves".to_owned(),
        reason,
    };
    let voucher = m.voucher.0;
    if !books.masters.stock_items.contains_key(&m.item) {
        return Err(ReportError::NotFound {
            what: format!("stock item {} named by voucher {voucher}", m.item.0),
        });
    }
    known_godown(books, m.godown, &format!("voucher {voucher}"))?;
    if m.date < books.company.books_begin {
        return Err(bad(format!(
            "voucher {voucher} moves stock on {} before the books begin on {}",
            m.date, books.company.books_begin
        )));
    }
    if m.qty_in.0.is_sign_negative() || m.qty_out.0.is_sign_negative() || m.value.is_negative() {
        return Err(bad(format!(
            "voucher {voucher} has a negative quantity or value"
        )));
    }
    if !m.qty_in.0.is_zero() && !m.qty_out.0.is_zero() {
        return Err(bad(format!(
            "voucher {voucher} has one movement that both receives and issues"
        )));
    }
    if m.qty_in.0.is_zero() && m.qty_out.0.is_zero() && !m.value.is_zero() {
        return Err(bad(format!(
            "voucher {voucher} moves value without quantity, which is not supported"
        )));
    }
    Ok(())
}

/// The four value figures of one item.
#[derive(Clone)]
struct Vals {
    opening: Val,
    inwards: Val,
    outwards: Val,
    closing: Val,
    /// The closing rate cell (the valuation's rate to the paisa, or why there is none).
    rate: Cell,
}

impl Vals {
    fn provisional_notes(&self, name: &str) -> Vec<String> {
        let mut reasons = BTreeSet::new();
        for v in [&self.opening, &self.closing] {
            if let Val::Provisional(_, reason) = v {
                reasons.insert(reason.as_str());
            }
        }
        reasons
            .into_iter()
            .map(|reason| format!("{name}: provisional value, {reason}"))
            .collect()
    }
}

struct BuiltItem {
    row: ReportRow,
    godown_rows: Vec<GodownPart>,
    vals: Vals,
    exception: bool,
}

/// Why an item revalued by receipt note tracking numbers in the period has no inwards or outwards
/// value (round s25, `ledgerly_stock::tracking_value`).
const REVALUED: &str = "a purchase against a receipt note at another rate, or a rejection out against one, changes this item's inward cost in the period, and no page says how the stock summary shows it";

/// Why an item of which a physical count found more than the book has no inwards value (round
/// s111, `ledgerly_stock::journal`).
const FOUND: &str = "a physical stock voucher in the period found more than the book quantity, and no page gives the goods found a value";

/// Inwards value of a row: the voucher values of the receiving movements. A godown transfer in
/// the period makes it `Unsupported`, since a transfer's receiving value is not a purchase value;
/// so does a receipt with no value to give (`unvalued`, [`ItemFlow::unvalued`]).
fn inwards_value(
    name: &str,
    in_value: Paise,
    transfer: bool,
    unvalued: Option<&'static str>,
) -> Val {
    if let Some(why) = unvalued {
        Val::unsupported(format!("stock summary: inwards value of {name}"), why)
    } else if transfer {
        Val::unsupported(
            format!("stock summary: inwards value of {name}"),
            "a voucher in the period moves this item between godowns, so its receiving value is a transfer value, not a purchase value",
        )
    } else {
        Val::Final(in_value)
    }
}

fn build_item(
    books: &Books,
    item: &StockItem,
    flow: Option<&ItemFlow>,
    table: &Table<'_>,
    detail: Detail,
) -> Result<BuiltItem, ReportError> {
    let empty = ItemFlow::default();
    let flow = flow.unwrap_or(&empty);
    let sum = flow.total()?;
    let qty_close = sum.closing()?;
    let opening = opening_value(item, flow, sum.open, table)?;
    let closing = closing_value(item, qty_close, table);
    let transfer = flow.has_transfer();
    let outwards = if flow.revalued {
        Val::unsupported(
            format!("stock summary: outwards value of {}", item.name),
            REVALUED,
        )
    } else {
        outwards_value(item, &opening, (&sum, flow.cut), &closing, transfer)?
    };
    let rate = closing_rate(item, &closing, qty_close, table)?;
    let vals = Vals {
        opening,
        inwards: inwards_value(&item.name, sum.in_value, transfer, flow.unvalued()),
        outwards,
        closing,
        rate,
    };
    let exception = qty_close < Decimal::ZERO || matches!(vals.closing, Val::Provisional(..));
    let row = ReportRow {
        key: Some(DrillKey::Item(item.id)),
        label: item.name.clone(),
        depth: 0,
        kind: RowKind::Item,
        cells: row_cells(&sum, &vals)?,
    };
    let godown_rows = match detail {
        Detail::Condensed => Vec::new(),
        Detail::Detailed => godown_rows(books, item, flow, &vals)?,
    };
    Ok(BuiltItem {
        row,
        godown_rows,
        vals,
        exception,
    })
}

fn row_cells(flow: &Flow, vals: &Vals) -> Result<Vec<Cell>, ReportError> {
    Ok(vec![
        Cell::Qty(Qty(flow.open)),
        vals.opening.cell()?,
        Cell::Qty(Qty(flow.inwards)),
        vals.inwards.cell()?,
        Cell::Qty(Qty(flow.outwards)),
        vals.outwards.cell()?,
        Cell::Qty(Qty(flow.closing()?)),
        vals.closing.cell()?,
        vals.rate.clone(),
    ])
}

/// One item's figures in one godown.
struct GodownPart {
    godown: GodownId,
    row: ReportRow,
    vals: Vals,
}

fn godown_rows(
    books: &Books,
    item: &StockItem,
    flow: &ItemFlow,
    item_vals: &Vals,
) -> Result<Vec<GodownPart>, ReportError> {
    let single = flow.by_godown.len() == 1;
    let mut rows = Vec::new();
    for (id, part) in &flow.by_godown {
        let godown = books
            .masters
            .godowns
            .get(id)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("godown {}", id.0),
            })?;
        let vals = if single {
            item_vals.clone()
        } else {
            let by_item = |which: &str| {
                Val::unsupported(
                    format!(
                        "stock summary: {which} value of {} in {}",
                        item.name, godown.name
                    ),
                    "stock is valued per item across godowns, so a godown has no value of its own",
                )
            };
            Vals {
                opening: by_item("opening"),
                inwards: inwards_value(
                    &item.name,
                    part.in_value,
                    flow.has_transfer() || flow.transfer_into(*id),
                    flow.unvalued(),
                ),
                outwards: by_item("outwards"),
                closing: by_item("closing"),
                rate: Cell::Unsupported(Unsupported {
                    what: format!("stock summary: closing rate of {} in {}", item.name, godown.name),
                    reason: "stock is valued per item across godowns, so a godown has no rate of its own".to_owned(),
                }),
            }
        };
        rows.push(GodownPart {
            godown: *id,
            row: ReportRow {
                key: Some(DrillKey::Item(item.id)),
                label: godown.name.clone(),
                depth: 1,
                kind: RowKind::Item,
                cells: row_cells(part, &vals)?,
            },
            vals,
        });
    }
    Ok(rows)
}

/// One total per column: quantities are in different units and stay empty.
fn totals(shown: &[Vals]) -> Result<Vec<Cell>, ReportError> {
    Ok(vec![
        Cell::Empty,
        total_cell(shown.iter().map(|v| &v.opening))?,
        Cell::Empty,
        total_cell(shown.iter().map(|v| &v.inwards))?,
        Cell::Empty,
        total_cell(shown.iter().map(|v| &v.outwards))?,
        Cell::Empty,
        total_cell(shown.iter().map(|v| &v.closing))?,
        Cell::Empty,
    ])
}

fn total_cell<'a>(values: impl Iterator<Item = &'a Val>) -> Result<Cell, ReportError> {
    let mut sum = Paise::ZERO;
    let mut reasons: Vec<&str> = Vec::new();
    for v in values {
        match addend(v) {
            Ok((amount, reason)) => {
                sum = sum.checked_add(amount)?;
                reasons.extend(reason);
            }
            Err(u) => {
                return Ok(Cell::Unsupported(Unsupported {
                    what: "stock summary: total".to_owned(),
                    reason: format!("a row in this column is unsupported ({})", u.what),
                }));
            }
        }
    }
    let total = if reasons.is_empty() {
        Val::Final(sum)
    } else {
        Val::Provisional(sum, reasons.join("; "))
    };
    total.cell()
}
