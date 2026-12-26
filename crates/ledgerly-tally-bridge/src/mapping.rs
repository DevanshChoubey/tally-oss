//! Staging and mapping to events (spec 6.7 step 3). **Card B3** implements this module.
//!
//! Frozen interface (plan card B3):
//!
//! ```text
//! pub fn map_to_events(masters: &[TallyMaster], vouchers: &[TVoucher]) -> Result<Vec<Event>, MapError>;
//! ```
//!
//! # What is mapped
//!
//! Events come out in dependency order: reserved groups, custom groups (parents first), units (a
//! compound unit after its units), stock groups, godowns, cost categories and centres (parents
//! first), stock items with their batches, ledgers, voucher types, then vouchers in the order
//! given.
//!
//! * **Groups.** A group whose `RESERVEDNAME` child (or, when absent, whose `NAME`) is the name of
//!   one of the 28 reserved groups is that reserved group: it is never created again, it is
//!   altered to carry the Tally identity (and the user's name for it). Any other group needs a
//!   parent that resolves, otherwise [`MapError::UnknownParent`]. Ledgers resolve their parent
//!   against the same table, so a ledger under a reserved group gets that group's id.
//! * **Ledgers.** Name, group, Tally identity, bill-wise and cost-centre flags, and a party's GST
//!   and address details (`crate::stock`). An opening balance
//!   other than zero is [`MapError::Unsupported`]: the sign convention of a master's
//!   `OPENINGBALANCE` is documented nowhere in the research (R8 documents voucher lines only), so
//!   the value stays pending instead of being guessed. An `OPENINGBALANCE` that is absent (or
//!   empty) is [`MapError::Unsupported`] too: an absent value is unknown, never zero.
//! * **Voucher types.** The base kind comes from the `PARENT` (a custom type) or the name (a
//!   built-in one), matched against the names in research note R1.
//! * **Inventory and cost masters** are read by `crate::stock`, the same reader the file import
//!   uses. The export's Main Location is the company's own and is altered to carry its identity.
//!   A stock item is created with its openings outside batches, then its batches, then altered to
//!   add its openings in them; an item whose vouchers name a batch is kept in batches.
//! * **Vouchers.** Ledger lines with bill and cost-centre allocations, and inventory lines with
//!   their batch and godown allocations (`crate::stock`); a batch a voucher receives stock
//!   into is created before it. After the last voucher the stock they move is worked out as the
//!   books will when they load the import, and a voucher the books would refuse is
//!   [`MapError::Unsupported`], so nothing is committed that the company could not open. The
//!   `ISCANCELLED`, `ISOPTIONAL`, `ISPOSTDATED` and `ISINVOICE`
//!   flags must each be present: a flag absent from the response is unknown, so the voucher is
//!   [`MapError::Unsupported`] rather than read as regular or as a plain accounting voucher.
//!   A debit note whose ledgers say it was raised on a customer is marked as one, and one that
//!   may be is a warning (`crate::customer_note`).
//!   Every element the mapping does not model is kept in `Voucher::extra` (rule A9).
//!
//! # Ids
//!
//! Ids are allocated in this batch, deterministically, for a company that holds only the seeded
//! reserved groups (ids 1 to 28) and Main Location (godown 1): custom groups start at 29, godowns
//! at 2, every other kind at 1.
//!
//! [`map_onto`] maps for a company that was pulled before (a pull again): an object whose GUID
//! is in the company keeps the company's id for it, a cost category or centre the company holds
//! by name keeps its id, a voucher type the company holds by name with no GUID (a default type)
//! keeps its id, and every other object is numbered after the company's highest id of its kind.
//! Batches are numbered after the company's highest; matching them is the caller's (they carry no
//! GUID). The stock check is the caller's too, on the books the pull again leaves.
//!
//! # Warnings
//!
//! Master records have no place for unknown fields, so a field that is not modelled is reported
//! as a [`MapWarning`] (rule A9: a dropped field is a reported import warning).
//! [`map_with_warnings`] returns them; [`map_to_events`] is the frozen entry point and returns
//! the events only.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Decimal, DrCr, GodownId, GroupId, LedgerId, MoneyError,
    Paise, SignedAmount, StockGroupId, StockItemId, TallyRef, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_model::cash_buyer::kept_gstin_note;
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Group, GstHistory, Ledger,
    LedgerLine, MasterSnapshot, Masters, NumberingConfig, NumberingMethod, ReservedLedger,
    RestartPeriod, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use ledgerly_store::{Event, StoreError};

use crate::customer_note::{self, NoteSide};
use crate::left_out::{LeftOutVoucher, take_out_misfits, take_out_refused};
use crate::stock::{self, Fields};
use ledgerly_tally_xml::masters::{ImportMasterKind, MasterRecord, RawElement, TallyMaster};
use ledgerly_tally_xml::vouchers::{
    RawNode, TBillAllocation, TLedgerEntry, TVoucher, change_asked,
};
use thiserror::Error;

/// The name Tally gives the reserved profit and loss ledger (research R1, "Reserved ledgers").
pub(crate) const PROFIT_AND_LOSS_LEDGER: &str = "Profit & Loss A/c";

/// Why a set of Tally objects could not be mapped.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MapError {
    /// A group or ledger names a parent group that does not exist.
    #[error(
        "{kind} '{name}' is under group '{parent}', which is not in the export. Export the \
         masters again with all groups included."
    )]
    UnknownParent {
        /// `group` or `ledger`.
        kind: &'static str,
        /// Name of the object.
        name: String,
        /// The parent name it refers to.
        parent: String,
    },
    /// Groups name each other as parents in a loop.
    #[error("group '{name}' is part of a parent loop, so it has no path to a primary group")]
    GroupCycle {
        /// A group in the loop.
        name: String,
    },
    /// A ledger has no parent group.
    #[error(
        "ledger '{ledger}' has no parent group, so it cannot be placed in the chart of accounts"
    )]
    LedgerWithoutGroup {
        /// Ledger name.
        ledger: String,
    },
    /// Two objects of one kind share a name, so references by name would be ambiguous.
    #[error("two {kind} masters are named '{name}'; names must be unique to map vouchers")]
    DuplicateName {
        /// Kind of master.
        kind: &'static str,
        /// The repeated name.
        name: String,
    },
    /// Two objects carry the same Tally GUID.
    #[error("GUID '{guid}' appears on more than one object in the import")]
    DuplicateGuid {
        /// The repeated GUID.
        guid: String,
    },
    /// A voucher has no GUID, so it cannot be matched on a re-import.
    #[error("{voucher} has no GUID; staging is keyed by GUID")]
    MissingGuid {
        /// Voucher description.
        voucher: String,
    },
    /// A group's `RESERVEDNAME` is not one of the 28 reserved groups.
    #[error("group '{group}' says it is the reserved group '{reserved_name}', which is not known")]
    UnknownReservedName {
        /// Group name.
        group: String,
        /// The reserved name it claims.
        reserved_name: String,
    },
    /// A reserved group sits under a different parent than the reserved one.
    #[error(
        "reserved group '{group}' has been moved under another parent in the other program; not mapped"
    )]
    ReservedGroupMoved {
        /// Group name in the export.
        group: String,
    },
    /// A voucher names a ledger that is not in the masters.
    #[error("{voucher} uses ledger '{ledger}', which is not in the masters")]
    UnknownLedger {
        /// Voucher description.
        voucher: String,
        /// Ledger name.
        ledger: String,
    },
    /// A voucher names a voucher type that is not in the masters.
    #[error("{voucher} has voucher type '{voucher_type}', which is not in the masters")]
    UnknownVoucherType {
        /// Voucher description.
        voucher: String,
        /// Voucher type name.
        voucher_type: String,
    },
    /// Bill allocations do not add up to their ledger line under the sign convention.
    #[error(
        "{voucher}: bill allocations on '{ledger}' total {allocated} paise as written, but the \
         line is {line} paise"
    )]
    BillSumMismatch {
        /// Voucher description.
        voucher: String,
        /// Ledger name.
        ledger: String,
        /// Sum of the allocations as written.
        allocated: i64,
        /// The line in the same convention.
        line: i64,
    },
    /// A field holds a value that is not understood.
    #[error("{object}: <{tag}> value '{value}' {reason}")]
    BadValue {
        /// Object description.
        object: String,
        /// Tag name.
        tag: String,
        /// The text found.
        value: String,
        /// What is wrong.
        reason: String,
    },
    /// A master or voucher names another master that is not in the company or the export.
    #[error("{object} uses {kind} '{name}', which is not in the company or the export")]
    UnknownMaster {
        /// The object that names it.
        object: String,
        /// Kind of the master named.
        kind: &'static str,
        /// The name.
        name: String,
    },
    /// A value inside an object could not be read.
    #[error("{object}: {reason}")]
    Read {
        /// Object description.
        object: String,
        /// What the reader said.
        reason: String,
    },
    /// Cost-centre allocations do not add up to their ledger line.
    #[error(
        "{voucher}: cost centres of category '{category}' on '{ledger}' total {allocated} paise \
         as written, but the line is {line} paise"
    )]
    CostSumMismatch {
        /// Voucher description.
        voucher: String,
        /// Ledger name.
        ledger: String,
        /// Cost category name.
        category: String,
        /// Sum of the allocations as written.
        allocated: i64,
        /// The line in the same convention.
        line: i64,
    },
    /// Something that is not handled yet (listed as pending, never guessed).
    #[error("not supported: {what}: {reason}")]
    Unsupported {
        /// What was met.
        what: String,
        /// Why it is pending.
        reason: String,
    },
    /// Money arithmetic failed.
    #[error("amount error in {context}: {source}")]
    Money {
        /// Where.
        context: String,
        /// Cause.
        source: MoneyError,
    },
    /// More ids were needed than a `u64` holds.
    #[error("too many {what} to number")]
    IdOverflow {
        /// What was being numbered.
        what: &'static str,
    },
}

/// A non-fatal finding: something in the export was not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapWarning {
    /// The object it is about, such as `ledger 'Sharma Hardware'`.
    pub object: String,
    /// What was not imported and why.
    pub message: String,
}

/// Events and warnings from one mapping run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    /// Events in dependency order.
    pub events: Vec<Event>,
    /// Everything that was not imported, in the order it was met.
    pub warnings: Vec<MapWarning>,
    /// The stock items whose GST details do not say whether "Applicable for Reverse Charge" is
    /// set: a pull again keeps the company's flag on them (see [`crate::repull`]).
    pub reverse_charge_unsaid: BTreeSet<StockItemId>,
    /// The stock items some of whose dated GST details were not taken, each with every taxable
    /// entry the export gives: a pull again tells by them which rates of the company came from
    /// such a reading (see [`crate::repull`]).
    pub gst_unread: BTreeMap<StockItemId, Vec<GstHistory>>,
    /// The ledgers whose `SGST/UTGST` head awaits the company's State: each holds State tax as a
    /// stand-in until [`crate::import::settle_state_heads`] runs.
    pub state_pending: Vec<LedgerId>,
    /// The vouchers that could not be mapped, each with why. Empty from [`map_with_warnings`],
    /// which refuses the whole export for the first one.
    pub left_out: Vec<LeftOutVoucher>,
}

/// Maps staged Tally masters and vouchers to events, in dependency order.
///
/// # Errors
/// [`MapError`] for the first object that cannot be mapped; nothing is returned in that case.
pub fn map_to_events(
    masters: &[TallyMaster],
    vouchers: &[TVoucher],
) -> Result<Vec<Event>, MapError> {
    map_with_warnings(masters, vouchers).map(|mapped| mapped.events)
}

/// The ids that new objects must stay above, besides those the company holds: deleted ledgers and
/// vouchers whose ids the company file still has facts under (a transporter's declaration, an
/// e-way bill). 0 when there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsedIds {
    /// The highest ledger id not to be given again.
    pub ledger: u64,
    /// The highest voucher id not to be given again.
    pub voucher: u64,
}

/// Like [`map_to_events`], and also returns the warnings for fields and masters not imported.
///
/// # Errors
/// [`MapError`] for the first object that cannot be mapped.
pub fn map_with_warnings(
    masters: &[TallyMaster],
    vouchers: &[TVoucher],
) -> Result<Mapped, MapError> {
    let mut state = State::new(Reuse::default())?;
    state.strict = true;
    state.map_all(masters, vouchers)?;
    state.check_stock()?;
    state.name_untracked();
    Ok(state.into_mapped())
}

/// [`map_with_warnings`] with new ledgers and vouchers numbered above `used`, which leaves out a
/// voucher it cannot map ([`Mapped::left_out`]) instead of refusing the export for it.
///
/// # Errors
/// [`MapError`] for the first master that cannot be mapped, or when ids run out.
pub fn map_above(
    masters: &[TallyMaster],
    vouchers: &[TVoucher],
    used: UsedIds,
) -> Result<Mapped, MapError> {
    let mut state = State::new(Reuse {
        used,
        ..Reuse::default()
    })?;
    state.map_all(masters, vouchers)?;
    state.leave_out_misfits(|_| None);
    let refused = take_out_refused(&state.masters, &mut state.vouchers, |_| None, |_| true)?;
    state.leave_out(refused);
    // A debit note rests on the receipt note, bill and rejection out that may have gone just now.
    state.leave_out_misfits(|_| None);
    state.name_untracked();
    Ok(state.into_mapped())
}

/// Like [`map_with_warnings`], for a company that was pulled before and holds `base` and
/// `base_vouchers`: ids are taken from the company as the module docs say, none new is one of
/// `used`, and the stock is not
/// checked. A voucher that cannot be mapped is left out ([`Mapped::left_out`]). Every master and voucher in the export is still created by an event; the caller
/// compares them with the company.
///
/// # Errors
/// [`MapError`] for the first master that cannot be mapped, or when the company's ids leave no
/// room to number a new object.
pub fn map_onto(
    masters: &[TallyMaster],
    vouchers: &[TVoucher],
    base: &Masters,
    base_vouchers: &SharedMap<VoucherId, Voucher>,
    used: UsedIds,
) -> Result<Mapped, MapError> {
    let mut state = State::new(Reuse {
        used,
        ..Reuse::of(base, base_vouchers)
    })?;
    state.map_all(masters, vouchers)?;
    state.leave_out_misfits(|id| base_vouchers.get(&id).cloned());
    state.name_untracked();
    Ok(state.into_mapped())
}

/// The kinds of object a GUID is looked up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Group,
    Ledger,
    VoucherType,
    Unit,
    StockGroup,
    Godown,
    StockItem,
    Voucher,
}

/// The ids a company that was pulled before already gives to objects (see the module docs).
#[derive(Default)]
struct Reuse {
    by_guid: BTreeMap<(Kind, String), u64>,
    cost_categories: BTreeMap<String, CostCategoryId>,
    cost_centres: BTreeMap<String, CostCentreId>,
    /// Voucher types with no GUID (the defaults), by name, with their base kind.
    voucher_types: BTreeMap<String, (VoucherTypeId, BaseVoucherKind)>,
    /// The highest id of each kind in the company, by counter name.
    highest: BTreeMap<&'static str, u64>,
    /// The ids not to be given again besides those.
    used: UsedIds,
    /// The units that already have a GST unit code here.
    coded_units: BTreeSet<UnitId>,
    /// The ledgers that already have bank details here.
    banked: BTreeSet<LedgerId>,
}

impl Reuse {
    fn of(base: &Masters, vouchers: &SharedMap<VoucherId, Voucher>) -> Self {
        let mut by_guid = BTreeMap::new();
        let mut put = |kind: Kind, tally: Option<&TallyRef>, id: u64| {
            if let Some(t) = tally {
                by_guid.insert((kind, t.guid.clone()), id);
            }
        };
        for g in base.groups.values() {
            put(Kind::Group, g.tally.as_ref(), g.id.0);
        }
        for l in base.ledgers.values() {
            put(Kind::Ledger, l.tally.as_ref(), l.id.0);
        }
        for t in base.voucher_types.values() {
            put(Kind::VoucherType, t.tally.as_ref(), t.id.0);
        }
        for u in base.units.values() {
            put(Kind::Unit, u.tally.as_ref(), u.id.0);
        }
        for g in base.stock_groups.values() {
            put(Kind::StockGroup, g.tally.as_ref(), g.id.0);
        }
        for g in base.godowns.values() {
            put(Kind::Godown, g.tally.as_ref(), g.id.0);
        }
        for i in base.stock_items.values() {
            put(Kind::StockItem, i.tally.as_ref(), i.id.0);
        }
        for v in vouchers.values() {
            put(Kind::Voucher, v.tally.as_deref(), v.id.0);
        }
        let highest = |ids: &mut dyn Iterator<Item = u64>| ids.max().unwrap_or(0);
        Reuse {
            by_guid,
            used: UsedIds::default(),
            coded_units: coded_units(base),
            banked: banked_ledgers(base),
            cost_categories: base
                .cost_categories
                .values()
                .map(|c| (c.name.clone(), c.id))
                .collect(),
            cost_centres: base
                .cost_centres
                .values()
                .map(|c| (c.name.clone(), c.id))
                .collect(),
            voucher_types: default_types(base),
            highest: [
                ("groups", highest(&mut base.groups.keys().map(|k| k.0))),
                ("ledgers", highest(&mut base.ledgers.keys().map(|k| k.0))),
                (
                    "voucher types",
                    highest(&mut base.voucher_types.keys().map(|k| k.0)),
                ),
                ("vouchers", highest(&mut vouchers.keys().map(|k| k.0))),
                ("units", highest(&mut base.units.keys().map(|k| k.0))),
                (
                    "stock groups",
                    highest(&mut base.stock_groups.keys().map(|k| k.0)),
                ),
                ("godowns", highest(&mut base.godowns.keys().map(|k| k.0))),
                (
                    "cost categories",
                    highest(&mut base.cost_categories.keys().map(|k| k.0)),
                ),
                (
                    "cost centres",
                    highest(&mut base.cost_centres.keys().map(|k| k.0)),
                ),
                (
                    "stock items",
                    highest(&mut base.stock_items.keys().map(|k| k.0)),
                ),
                ("batches", highest(&mut base.batches.keys().map(|k| k.0))),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// The first id to number new objects from: `first`, or past the company's highest and the ids
    /// used before.
    fn counter(&self, what: &'static str, first: u64) -> Result<Counter, MapError> {
        let used = match what {
            "ledgers" => self.used.ledger,
            "vouchers" => self.used.voucher,
            _ => 0,
        };
        let high = self.highest.get(what).copied().unwrap_or(0).max(used);
        let past = high.checked_add(1).ok_or(MapError::IdOverflow { what })?;
        Ok(Counter(past.max(first)))
    }

    fn guid(&self, kind: Kind, guid: &str) -> Option<u64> {
        self.by_guid.get(&(kind, guid.to_owned())).copied()
    }
}

/// The voucher types of `m` with no GUID (the defaults), by name, with their base kind.
fn default_types(m: &Masters) -> BTreeMap<String, (VoucherTypeId, BaseVoucherKind)> {
    let untagged = m.voucher_types.values().filter(|t| t.tally.is_none());
    untagged.map(|t| (t.name.clone(), (t.id, t.base))).collect()
}

/// The ledgers of `m` that have bank details.
fn banked_ledgers(m: &Masters) -> BTreeSet<LedgerId> {
    let banked = m.ledgers.values().filter(|l| l.bank.is_some());
    banked.map(|l| l.id).collect()
}

/// The units of `m` that have a GST unit code.
fn coded_units(m: &Masters) -> BTreeSet<UnitId> {
    let coded = m.units.values().filter(|u| u.uqc.is_some());
    coded.map(|u| u.id).collect()
}

/// A counter that refuses to wrap.
struct Counter(u64);

impl Counter {
    fn take(&mut self, what: &'static str) -> Result<u64, MapError> {
        let current = self.0;
        self.0 = current
            .checked_add(1)
            .ok_or(MapError::IdOverflow { what })?;
        Ok(current)
    }
}

struct State {
    reuse: Reuse,
    events: Vec<Event>,
    warnings: Vec<MapWarning>,
    guids: BTreeSet<String>,
    groups: BTreeMap<String, GroupId>,
    ledgers: BTreeMap<String, LedgerId>,
    voucher_types: BTreeMap<String, VoucherTypeId>,
    next_group: Counter,
    next_ledger: Counter,
    next_voucher_type: Counter,
    next_voucher: Counter,
    /// The masters as the events so far leave a company that holds only the seeds (the stock
    /// masters, ledgers and voucher types; groups are in `groups`), for the stock builders and
    /// the stock check.
    masters: Masters,
    /// The vouchers mapped so far, for the stock check.
    vouchers: SharedMap<VoucherId, Voucher>,
    next_unit: Counter,
    next_stock_group: Counter,
    next_godown: Counter,
    next_cost_category: Counter,
    next_cost_centre: Counter,
    next_stock_item: Counter,
    next_batch: Counter,
    /// Items whose export does not say "Applicable for Reverse Charge" ([`Mapped`]).
    reverse_charge_unsaid: BTreeSet<StockItemId>,
    /// Items some of whose dated GST details were not taken ([`Mapped`]).
    gst_unread: BTreeMap<StockItemId, Vec<GstHistory>>,
    heads_pending: Vec<LedgerId>,
    /// Whether a voucher that cannot be mapped refuses the export.
    strict: bool,
    left_out: Vec<LeftOutVoucher>,
}

impl State {
    fn new(reuse: Reuse) -> Result<Self, MapError> {
        let seeds = reserved_groups();
        let first_free = seeds
            .iter()
            .map(|g| g.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(MapError::IdOverflow { what: "groups" })?;
        // A new company holds Main Location (`ledgerly-api` seeds it with the groups).
        let godowns = default_godowns();
        let first_godown = godowns
            .iter()
            .map(|g| g.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(MapError::IdOverflow { what: "godowns" })?;
        Ok(State {
            next_group: reuse.counter("groups", first_free)?,
            next_ledger: reuse.counter("ledgers", 1)?,
            next_voucher_type: reuse.counter("voucher types", 1)?,
            next_voucher: reuse.counter("vouchers", 1)?,
            next_unit: reuse.counter("units", 1)?,
            next_stock_group: reuse.counter("stock groups", 1)?,
            next_godown: reuse.counter("godowns", first_godown)?,
            next_cost_category: reuse.counter("cost categories", 1)?,
            next_cost_centre: reuse.counter("cost centres", 1)?,
            next_stock_item: reuse.counter("stock items", 1)?,
            next_batch: reuse.counter("batches", 1)?,
            reuse,
            events: Vec::new(),
            warnings: Vec::new(),
            guids: BTreeSet::new(),
            groups: seeds.iter().map(|g| (g.name.clone(), g.id)).collect(),
            ledgers: BTreeMap::new(),
            voucher_types: BTreeMap::new(),
            masters: Masters {
                groups: seeds.iter().map(|g| (g.id, g.clone())).collect(),
                godowns: godowns.iter().map(|g| (g.id, g.clone())).collect(),
                ..Masters::default()
            },
            vouchers: SharedMap::new(),
            reverse_charge_unsaid: BTreeSet::new(),
            gst_unread: BTreeMap::new(),
            heads_pending: Vec::new(),
            strict: false,
            left_out: Vec::new(),
        })
    }

    fn map_all(&mut self, masters: &[TallyMaster], vouchers: &[TVoucher]) -> Result<(), MapError> {
        self.map_groups(masters)?;
        self.map_stock_masters(masters, vouchers)?;
        self.map_ledgers(masters)?;
        self.map_voucher_types(masters)?;
        let mut untold = self.untold(vouchers);
        for (at, voucher) in vouchers.iter().enumerate() {
            let (events, warnings) = (self.events.len(), self.warnings.len());
            let mapped = match untold.remove(&at) {
                Some(reason) => Err(MapError::Unsupported {
                    what: voucher_label(voucher),
                    reason,
                }),
                None => match change_asked(&voucher.attrs, &voucher.extra) {
                    Some(reason) => Err(MapError::Unsupported {
                        what: voucher_label(voucher),
                        reason,
                    }),
                    None => self.map_voucher(voucher),
                },
            };
            let Err(why) = mapped else {
                continue;
            };
            // A voucher is refused before it changes anything. Running out of ids meets every
            // voucher after it too.
            let alone = self.events.len() == events && !matches!(why, MapError::IdOverflow { .. });
            if self.strict || !alone {
                return Err(why);
            }
            self.warnings.truncate(warnings);
            self.left_out.push(LeftOutVoucher::of(voucher, &why));
        }
        Ok(())
    }

    fn into_mapped(self) -> Mapped {
        Mapped {
            events: self.events,
            warnings: self.warnings,
            reverse_charge_unsaid: self.reverse_charge_unsaid,
            gst_unread: self.gst_unread,
            state_pending: self.heads_pending,
            left_out: self.left_out,
        }
    }

    /// Takes back the postings of the vouchers `refused` and lists them.
    fn leave_out(&mut self, refused: BTreeMap<VoucherId, LeftOutVoucher>) {
        if !refused.is_empty() {
            self.events
                .retain(|e| !matches!(e, Event::VoucherPosted(v) if refused.contains_key(&v.id)));
            self.left_out.extend(refused.into_values());
        }
    }

    fn leave_out_misfits(&mut self, held: impl Fn(VoucherId) -> Option<Voucher>) {
        let refused = take_out_misfits(&self.masters, &mut self.vouchers, held);
        self.leave_out(refused);
    }

    /// Names the invoices whose note is not there.
    fn name_untracked(&mut self) {
        for (object, note) in crate::tracked::without_note(&self.masters, &self.vouchers, |_| true)
        {
            self.warn(&object, note);
        }
    }

    /// The id the company gives the object of `kind` with `guid`, or the next from `counter`.
    fn id_for(
        reuse: &Reuse,
        kind: Kind,
        guid: &str,
        counter: &mut Counter,
        what: &'static str,
    ) -> Result<u64, MapError> {
        match reuse.guid(kind, guid) {
            Some(id) => Ok(id),
            None => counter.take(what),
        }
    }

    fn warn(&mut self, object: &str, message: impl Into<String>) {
        self.warnings.push(MapWarning {
            object: object.to_owned(),
            message: message.into(),
        });
    }

    fn register_guid(&mut self, guid: &str) -> Result<(), MapError> {
        if self.guids.insert(guid.to_owned()) {
            Ok(())
        } else {
            Err(MapError::DuplicateGuid {
                guid: guid.to_owned(),
            })
        }
    }

    /// Warns about every child element and attribute of `rec` that is not in `consumed`.
    fn warn_dropped(&mut self, object: &str, rec: &MasterRecord, consumed: &[&str]) {
        for element in &rec.extra {
            if !consumed.contains(&element.name.as_str()) {
                self.warn(
                    object,
                    format!(
                        "field <{}> is not imported (kept only in the raw capture)",
                        element.name
                    ),
                );
            }
        }
        for (key, value) in &rec.attributes {
            // An empty RESERVEDNAME marks an ordinary master: it carries nothing to import.
            let empty_reserved = key == "RESERVEDNAME" && value.trim().is_empty();
            if key != "NAME"
                && key != "ACTION"
                && key != "Action"
                && !empty_reserved
                && !consumed.contains(&key.as_str())
            {
                self.warn(
                    object,
                    format!("attribute {key} is not imported (kept only in the raw capture)"),
                );
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Groups
    // ---------------------------------------------------------------------------------------

    fn map_groups(&mut self, masters: &[TallyMaster]) -> Result<(), MapError> {
        let seeds = reserved_groups();
        let mut reserved: Vec<(&MasterRecord, &Group)> = Vec::new();
        let mut custom: Vec<&MasterRecord> = Vec::new();
        for master in masters {
            let TallyMaster::Group(rec) = master else {
                continue;
            };
            let explicit = reserved_name(rec);
            let key = explicit.unwrap_or(rec.name.as_str());
            match (seeds.iter().find(|g| g.name == key), explicit) {
                (Some(seed), _) => reserved.push((rec, seed)),
                (None, Some(claimed)) => {
                    return Err(MapError::UnknownReservedName {
                        group: rec.name.clone(),
                        reserved_name: claimed.to_owned(),
                    });
                }
                (None, None) => custom.push(rec),
            }
        }
        self.map_reserved_groups(&reserved)?;
        self.map_custom_groups(custom)
    }

    fn map_reserved_groups(
        &mut self,
        reserved: &[(&MasterRecord, &Group)],
    ) -> Result<(), MapError> {
        let mut seen: BTreeSet<GroupId> = BTreeSet::new();
        for &(rec, seed) in reserved {
            if !seen.insert(seed.id) {
                return Err(MapError::DuplicateName {
                    kind: "group",
                    name: rec.name.clone(),
                });
            }
            self.register_guid(&rec.tally_ref.guid)?;
            self.groups.remove(&seed.name);
            if self.groups.insert(rec.name.clone(), seed.id).is_some() {
                return Err(MapError::DuplicateName {
                    kind: "group",
                    name: rec.name.clone(),
                });
            }
        }
        for &(rec, seed) in reserved {
            let actual = match normalize_parent(rec.parent.as_deref()) {
                None => None,
                Some(parent) => {
                    let found = self.groups.get(&parent).copied();
                    Some(found.ok_or_else(|| MapError::UnknownParent {
                        kind: "group",
                        name: rec.name.clone(),
                        parent,
                    })?)
                }
            };
            if actual != seed.parent {
                return Err(MapError::ReservedGroupMoved {
                    group: rec.name.clone(),
                });
            }
            let mut after = seed.clone();
            after.name.clone_from(&rec.name);
            after.tally = Some(rec.tally_ref.clone());
            self.masters.groups.insert(after.id, after.clone());
            self.warn_dropped(&format!("group '{}'", rec.name), rec, &["RESERVEDNAME"]);
            self.events.push(Event::MasterAltered {
                before: MasterSnapshot::Group(seed.clone()),
                after: MasterSnapshot::Group(after),
            });
        }
        Ok(())
    }

    fn map_custom_groups(&mut self, mut pending: Vec<&MasterRecord>) -> Result<(), MapError> {
        while !pending.is_empty() {
            let before = pending.len();
            let mut deferred: Vec<&MasterRecord> = Vec::new();
            for rec in std::mem::take(&mut pending) {
                let Some(parent) = normalize_parent(rec.parent.as_deref()) else {
                    return Err(MapError::Unsupported {
                        what: format!("custom primary group '{}'", rec.name),
                        reason: "the nature of a new primary group is not read from the export \
                                 yet (pending)"
                            .to_owned(),
                    });
                };
                match self.groups.get(&parent).copied() {
                    Some(parent_id) => self.create_group(rec, parent_id)?,
                    None => deferred.push(rec),
                }
            }
            if deferred.len() == before {
                return Err(stuck_group_error(&deferred));
            }
            pending = deferred;
        }
        Ok(())
    }

    fn create_group(&mut self, rec: &MasterRecord, parent: GroupId) -> Result<(), MapError> {
        if self.groups.contains_key(&rec.name) {
            return Err(MapError::DuplicateName {
                kind: "group",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let id = GroupId(Self::id_for(
            &self.reuse,
            Kind::Group,
            &rec.tally_ref.guid,
            &mut self.next_group,
            "groups",
        )?);
        self.groups.insert(rec.name.clone(), id);
        self.warn_dropped(&format!("group '{}'", rec.name), rec, &[]);
        let group = Group {
            ineligible_itc: None,
            id,
            name: rec.name.clone(),
            aliases: Vec::new(),
            parent: Some(parent),
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            tally: Some(rec.tally_ref.clone()),
        };
        self.masters.groups.insert(id, group.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::Group(group)));
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Ledgers
    // ---------------------------------------------------------------------------------------

    fn map_ledgers(&mut self, masters: &[TallyMaster]) -> Result<(), MapError> {
        for master in masters {
            if let TallyMaster::Ledger(rec) = master {
                self.map_ledger(rec)?;
            }
        }
        Ok(())
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one ledger's fields, its id and its warnings, read in the order they are checked"
    )]
    fn map_ledger(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let object = format!("ledger '{}'", rec.name);
        // TallyPrime's predefined Profit & Loss A/c is "grouped under the Primary group" and takes
        // adjustment journals
        // (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>,
        // read 2026-11-27): it is mapped as the books' own, with no group and the reserved role.
        let (group, reserved) = match normalize_parent(rec.parent.as_deref()) {
            None if is_profit_and_loss(rec) => (None, Some(ReservedLedger::ProfitAndLoss)),
            None => {
                return Err(MapError::LedgerWithoutGroup {
                    ledger: rec.name.clone(),
                });
            }
            Some(parent) => {
                let found = self.groups.get(&parent).copied();
                let group = found.ok_or_else(|| MapError::UnknownParent {
                    kind: "ledger",
                    name: rec.name.clone(),
                    parent,
                })?;
                (Some(group), None)
            }
        };
        if self.ledgers.contains_key(&rec.name) {
            return Err(MapError::DuplicateName {
                kind: "ledger",
                name: rec.name.clone(),
            });
        }
        check_opening_is_zero(&object, &rec.extra)?;
        let (gst, gst_notes) = stock::ledger_gst(&object, &rec.extra)?;
        let bill_wise = element_flag(&object, &rec.extra, "ISBILLWISEON")?
            .unwrap_or(false)
            .then_some(BillWiseConfig {
                default_credit_days: None,
            });
        let cost_centres_applicable =
            element_flag(&object, &rec.extra, "ISCOSTCENTRESON")?.unwrap_or(false);
        let (mut party, mut party_notes) =
            crate::party_history::party_details(&object, &rec.extra)?;
        let level = crate::prices::party_level(&rec.extra);
        party_notes.extend(crate::prices::set_level(level, &mut party));
        // The mapping knows no company State: an `SGST/UTGST` ledger is settled by the caller
        // once it is known (`crate::import::settle_state_heads`).
        let tax_read = stock::ledger_tax(&rec.extra, None);
        self.register_guid(&rec.tally_ref.guid)?;
        let id = LedgerId(Self::id_for(
            &self.reuse,
            Kind::Ledger,
            &rec.tally_ref.guid,
            &mut self.next_ledger,
            "ledgers",
        )?);
        self.ledgers.insert(rec.name.clone(), id);
        if tax_read.state_pending {
            self.heads_pending.push(id);
        }
        self.warn_dropped(
            &object,
            rec,
            &[
                "OPENINGBALANCE",
                "ISBILLWISEON",
                "ISCOSTCENTRESON",
                "RESERVEDNAME",
                stock::PARTY_FIELDS[0],
                stock::PARTY_FIELDS[1],
                stock::PARTY_FIELDS[2],
                stock::PARTY_FIELDS[3],
                stock::PARTY_FIELDS[4],
                stock::PARTY_FIELDS[5],
                stock::PARTY_FIELDS[6],
                crate::party_history::REGISTRATIONS,
                crate::party_history::MAILING,
                "GSTDETAILS.LIST",
                "HSNDETAILS.LIST",
                stock::TAX_FIELDS[0],
                stock::TAX_FIELDS[1],
                stock::TAX_FIELDS[2],
                stock::TAX_FIELDS[3],
                stock::TAX_FIELDS[4],
                crate::prices::LEVEL_TAG,
            ],
        );
        for note in party_notes
            .into_iter()
            .chain(gst_notes)
            .chain(tax_read.notes)
        {
            self.warn(&object, note);
        }
        // A pull again keeps the bank details entered here.
        if !self.reuse.banked.contains(&id) {
            let note = crate::file_import::no_bank_details_note(&self.masters, group);
            self.warn_all(&object, note.into_iter().collect());
        }
        let ledger = Ledger {
            ineligible_itc: None,
            id,
            name: rec.name.clone(),
            aliases: Vec::new(),
            group,
            opening: SignedAmount::dr(Paise::ZERO),
            bill_wise,
            cost_centres_applicable,
            party,
            bank: None,
            tax: tax_read.tax,
            gst,
            reserved,
            tally: Some(rec.tally_ref.clone()),
            closing_values: Vec::new(),
        };
        self.masters.ledgers.insert(id, ledger.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::Ledger(ledger)));
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Voucher types and skipped masters
    // ---------------------------------------------------------------------------------------

    fn map_voucher_types(&mut self, masters: &[TallyMaster]) -> Result<(), MapError> {
        for master in masters {
            if let TallyMaster::VoucherType(rec) = master {
                self.map_voucher_type(rec)?;
            }
        }
        Ok(())
    }

    fn map_voucher_type(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let object = format!("voucher type '{}'", rec.name);
        let base_name = normalize_parent(rec.parent.as_deref()).unwrap_or_else(|| rec.name.clone());
        let base = base_kind(&base_name).ok_or_else(|| MapError::Unsupported {
            what: format!("{object} based on '{base_name}'"),
            reason: "this base voucher type is not one of the 18 kinds in v1 (pending)".to_owned(),
        })?;
        if self.voucher_types.contains_key(&rec.name) {
            return Err(MapError::DuplicateName {
                kind: "voucher type",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let id = match self.reuse.voucher_types.get(&rec.name) {
            Some(&(id, kind))
                if self
                    .reuse
                    .guid(Kind::VoucherType, &rec.tally_ref.guid)
                    .is_none() =>
            {
                if kind != base {
                    return Err(MapError::Unsupported {
                        what: object,
                        reason: "the books have a default voucher type of this name with another \
                                 behaviour, and the import cannot merge the two. Rename it in the \
                                 other program and pull again"
                            .to_owned(),
                    });
                }
                id
            }
            Some(_) | None => VoucherTypeId(Self::id_for(
                &self.reuse,
                Kind::VoucherType,
                &rec.tally_ref.guid,
                &mut self.next_voucher_type,
                "voucher types",
            )?),
        };
        self.voucher_types.insert(rec.name.clone(), id);
        self.warn_dropped(&object, rec, &[]);
        self.warn(
            &object,
            "numbering settings are not imported; numbers from the other program are kept as typed",
        );
        let vt = VoucherType {
            id,
            name: rec.name.clone(),
            base,
            abbreviation: rec.name.clone(),
            numbering: NumberingConfig {
                method: NumberingMethod::Manual,
                prevent_renumbering: true,
                prefix: String::new(),
                suffix: String::new(),
                width: 0,
                restart: RestartPeriod::Never,
                series: Vec::new(),
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: Some(rec.tally_ref.clone()),
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        };
        self.masters.voucher_types.insert(id, vt.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::VoucherType(vt)));
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Inventory and cost masters
    // ---------------------------------------------------------------------------------------

    /// Units (a compound unit after its units), stock groups, godowns, cost categories and
    /// centres (each parents first), then stock items. `vouchers` is looked ahead so that an item
    /// whose vouchers name a batch is kept in batches from the start.
    fn map_stock_masters(
        &mut self,
        masters: &[TallyMaster],
        vouchers: &[TVoucher],
    ) -> Result<(), MapError> {
        let of = |kind: ImportMasterKind| -> Vec<&MasterRecord> {
            masters
                .iter()
                .map(kind_and_record)
                .filter(|(k, _)| *k == kind)
                .map(|(_, r)| r)
                .collect()
        };
        let units = of(ImportMasterKind::Unit);
        self.in_order(units, unit_ready, Self::map_unit)?;
        let groups = of(ImportMasterKind::StockGroup);
        self.in_order(groups, stock_group_ready, Self::map_stock_group)?;
        let godowns = of(ImportMasterKind::Godown);
        self.in_order(godowns, godown_ready, Self::map_godown)?;
        for rec in of(ImportMasterKind::CostCategory) {
            self.map_cost_category(rec)?;
        }
        let centres = of(ImportMasterKind::CostCentre);
        self.in_order(centres, centre_ready, Self::map_cost_centre)?;
        for rec in of(ImportMasterKind::StockItem) {
            self.map_stock_item(rec, vouchers)?;
        }
        Ok(())
    }

    /// Maps `pending` with `map`, each once `ready` says the masters it names are mapped. When no
    /// more become ready, the rest are mapped anyway so the first one fails with its own reason.
    fn in_order(
        &mut self,
        mut pending: Vec<&MasterRecord>,
        ready: fn(&Masters, &MasterRecord) -> bool,
        map: fn(&mut Self, &MasterRecord) -> Result<(), MapError>,
    ) -> Result<(), MapError> {
        while !pending.is_empty() {
            let before = pending.len();
            let mut waiting = Vec::new();
            for rec in pending {
                if ready(&self.masters, rec) {
                    map(self, rec)?;
                } else {
                    waiting.push(rec);
                }
            }
            if waiting.len() == before {
                for rec in waiting {
                    map(self, rec)?;
                }
                return Ok(());
            }
            pending = waiting;
        }
        Ok(())
    }

    fn warn_all(&mut self, object: &str, notes: Vec<String>) {
        for note in notes {
            self.warn(object, note);
        }
    }

    fn map_unit(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let f = fields(rec, "unit");
        let built = stock::unit(&f, &self.masters)?;
        if stock::unit_named(&self.masters, &built.value.symbol).is_some() {
            return Err(MapError::DuplicateName {
                kind: "unit",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let mut unit = built.value;
        unit.id = UnitId(Self::id_for(
            &self.reuse,
            Kind::Unit,
            &rec.tally_ref.guid,
            &mut self.next_unit,
            "units",
        )?);
        self.warn_all(&f.object(), built.dropped);
        // A pull again keeps the code set here, so there is nothing to ask for.
        if !self.reuse.coded_units.contains(&unit.id) {
            self.warn_all(
                &f.object(),
                stock::no_unit_code_note(&unit).into_iter().collect(),
            );
        }
        self.masters.units.insert(unit.id, unit.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::Unit(unit)));
        Ok(())
    }

    fn map_stock_group(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let f = fields(rec, "stock group");
        let built = stock::stock_group(&f, &self.masters)?;
        if stock::stock_group_named(&self.masters, &rec.name).is_some() {
            return Err(MapError::DuplicateName {
                kind: "stock group",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let mut group = built.value;
        group.id = StockGroupId(Self::id_for(
            &self.reuse,
            Kind::StockGroup,
            &rec.tally_ref.guid,
            &mut self.next_stock_group,
            "stock groups",
        )?);
        self.warn_all(&f.object(), built.dropped);
        self.masters.stock_groups.insert(group.id, group.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::StockGroup(group)));
        Ok(())
    }

    /// A godown. The export's Main Location is the company's own (both programs create it with
    /// the company): it is altered to carry the export's identity, never created twice.
    fn map_godown(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let f = fields(rec, "godown");
        let built = stock::godown(&f, &self.masters)?;
        self.register_guid(&rec.tally_ref.guid)?;
        self.warn_all(&f.object(), built.dropped);
        let mut godown = built.value;
        if let Some(existing) = stock::godown_named(&self.masters, &rec.name) {
            let seed = default_godowns().into_iter().find(|g| g.id == existing);
            let Some(before) = seed.filter(|s| self.masters.godowns.get(&s.id) == Some(s)) else {
                return Err(MapError::DuplicateName {
                    kind: "godown",
                    name: rec.name.clone(),
                });
            };
            godown.id = before.id;
            self.masters.godowns.insert(godown.id, godown.clone());
            self.events.push(Event::MasterAltered {
                before: MasterSnapshot::Godown(before),
                after: MasterSnapshot::Godown(godown),
            });
            return Ok(());
        }
        godown.id = GodownId(Self::id_for(
            &self.reuse,
            Kind::Godown,
            &rec.tally_ref.guid,
            &mut self.next_godown,
            "godowns",
        )?);
        self.masters.godowns.insert(godown.id, godown.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::Godown(godown)));
        Ok(())
    }

    fn map_cost_category(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let f = fields(rec, "cost category");
        let built = stock::cost_category(&f);
        if stock::category_named(&self.masters, &rec.name).is_some() {
            return Err(MapError::DuplicateName {
                kind: "cost category",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let mut category = built.value;
        category.id = match self.reuse.cost_categories.get(&rec.name) {
            Some(&id) => id,
            None => CostCategoryId(self.next_cost_category.take("cost categories")?),
        };
        self.warn_all(&f.object(), built.dropped);
        self.masters
            .cost_categories
            .insert(category.id, category.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::CostCategory(category)));
        Ok(())
    }

    fn map_cost_centre(&mut self, rec: &MasterRecord) -> Result<(), MapError> {
        let f = fields(rec, "cost centre");
        let built = stock::cost_centre(&f, &self.masters)?;
        if stock::centre_named(&self.masters, &rec.name).is_some() {
            return Err(MapError::DuplicateName {
                kind: "cost centre",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let mut centre = built.value;
        centre.id = match self.reuse.cost_centres.get(&rec.name) {
            Some(&id) => id,
            None => CostCentreId(self.next_cost_centre.take("cost centres")?),
        };
        self.warn_all(&f.object(), built.dropped);
        self.masters.cost_centres.insert(centre.id, centre.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::CostCentre(centre)));
        Ok(())
    }

    /// A stock item: created with its openings outside batches, then its batches, then altered
    /// to add its openings in them (a batch names its item, so the item comes first).
    fn map_stock_item(
        &mut self,
        rec: &MasterRecord,
        vouchers: &[TVoucher],
    ) -> Result<(), MapError> {
        let f = fields(rec, "stock item");
        let named = stock::vouchers_name_a_batch(vouchers, &rec.name);
        let plan = stock::stock_item(&f, &self.masters, named)?;
        // An item the company holds keeps its own flag when the export does not say (a pull
        // again); a new one must say it.
        if !self
            .reuse
            .by_guid
            .contains_key(&(Kind::StockItem, rec.tally_ref.guid.clone()))
        {
            plan.check_new(&f.object())?;
        }
        if stock::item_named(&self.masters, &rec.name).is_some() {
            return Err(MapError::DuplicateName {
                kind: "stock item",
                name: rec.name.clone(),
            });
        }
        self.register_guid(&rec.tally_ref.guid)?;
        let mut item = plan.item.clone();
        item.id = StockItemId(Self::id_for(
            &self.reuse,
            Kind::StockItem,
            &rec.tally_ref.guid,
            &mut self.next_stock_item,
            "stock items",
        )?);
        self.warn_all(&f.object(), plan.dropped.clone());
        if plan.reverse_charge.is_none() {
            self.reverse_charge_unsaid.insert(item.id);
        }
        if let Some(all) = plan.gst_unread.clone() {
            self.gst_unread.insert(item.id, all);
        }
        self.masters.stock_items.insert(item.id, item.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::StockItem(
                item.clone(),
            )));
        let batches = plan.batches(item.id, self.next_batch.0)?;
        for batch in &batches {
            self.create_batch(batch.clone())?;
        }
        let after = plan.with_batch_openings(&item, &batches);
        if after != item {
            self.alter_item(item, after);
        }
        Ok(())
    }

    fn alter_item(&mut self, before: ledgerly_model::StockItem, after: ledgerly_model::StockItem) {
        self.masters.stock_items.insert(after.id, after.clone());
        self.events.push(Event::MasterAltered {
            before: MasterSnapshot::StockItem(before),
            after: MasterSnapshot::StockItem(after),
        });
    }

    /// Creates `batch`, numbered by the batch counter.
    fn create_batch(&mut self, batch: ledgerly_model::Batch) -> Result<(), MapError> {
        let id = BatchId(self.next_batch.take("batches")?);
        if id != batch.id {
            return Err(MapError::Unsupported {
                what: format!("batch '{}'", batch.name),
                reason: format!(
                    "it was numbered {} but the next batch number is {}",
                    batch.id.0, id.0
                ),
            });
        }
        self.masters.batches.insert(batch.id, batch.clone());
        self.events
            .push(Event::MasterCreated(MasterSnapshot::Batch(batch)));
        Ok(())
    }

    /// The masters a voucher's stock needs first: its items kept in batches and its new batches.
    fn apply_stock_masters(
        &mut self,
        label: &str,
        stock: &stock::VoucherStock,
    ) -> Result<(), MapError> {
        for note in &stock.dropped {
            self.warn(label, note.clone());
        }
        for item in &stock.enable_batches {
            self.enable_batches(*item)?;
        }
        for batch in &stock.new_batches {
            self.create_batch(batch.clone())?;
        }
        Ok(())
    }

    /// Marks `item` as kept in batches, for a voucher that receives it into one.
    fn enable_batches(&mut self, item: StockItemId) -> Result<(), MapError> {
        let before = self
            .masters
            .stock_items
            .get(&item)
            .cloned()
            .ok_or_else(|| MapError::Unsupported {
                what: format!("stock item {}", item.0),
                reason: "it is not in the export".to_owned(),
            })?;
        let mut after = before.clone();
        after.batches_enabled = true;
        self.alter_item(before, after);
        Ok(())
    }

    /// The stock the vouchers move, worked out as the books will when they load the import: a
    /// voucher whose stock effect they refuse is refused here, so the import never leaves a
    /// company that cannot be opened.
    fn check_stock(&self) -> Result<(), MapError> {
        let mut all = self.vouchers.clone();
        if let Some((_, left)) = take_out_misfits(&self.masters, &mut all, |_| None).pop_first() {
            return Err(MapError::Unsupported {
                what: left.object(),
                reason: left.reason,
            });
        }
        check_stock(&self.masters, &self.vouchers)
    }

    /// The invoices whose goods may have moved with a note the export does not tie them to
    /// ([`crate::tracked::untold`]).
    fn untold(&self, vouchers: &[TVoucher]) -> BTreeMap<usize, String> {
        crate::tracked::untold(vouchers, &|name| {
            let id = self.voucher_types.get(name)?;
            self.masters.voucher_types.get(id).map(|t| t.base)
        })
    }

    // ---------------------------------------------------------------------------------------
    // Vouchers
    // ---------------------------------------------------------------------------------------

    fn map_voucher(&mut self, v: &TVoucher) -> Result<(), MapError> {
        let label = voucher_label(v);
        let Some(guid) = v.guid.as_deref() else {
            return Err(MapError::MissingGuid { voucher: label });
        };
        let type_id = self.voucher_types.get(&v.voucher_type).copied();
        let type_id = type_id.ok_or_else(|| MapError::UnknownVoucherType {
            voucher: label.clone(),
            voucher_type: v.voucher_type.clone(),
        })?;
        let party = match v.party.as_deref() {
            Some(name) => Some(self.ledger_id(&label, name)?),
            None => None,
        };
        let mut ledger_lines = Vec::new();
        for entry in &v.ledger_entries {
            ledger_lines.push(self.map_line(&label, entry)?);
        }
        let status = status_of(&label, &v.extra)?;
        let invoice = required_node_flag(&label, &v.extra, "ISINVOICE")?;
        let base = self
            .masters
            .voucher_types
            .get(&type_id)
            .map(|t| t.base)
            .ok_or_else(|| MapError::UnknownVoucherType {
                voucher: label.clone(),
                voucher_type: v.voucher_type.clone(),
            })?;
        let ledger_of = |name: &str| self.ledger_id(&label, name);
        let stock = stock::voucher_stock(
            &label,
            v,
            (base, v.party.as_deref()),
            &self.masters,
            &ledger_of,
            self.next_batch.0,
        )?;
        let supply = crate::supply::read_supply(&v.extra);
        self.warn_all(&label, supply.notes.clone());
        let mut extra = voucher_extra(v);
        supply.consume(&mut extra);
        crate::tracked::keep_numbers(&mut extra, &stock.credit_tracking);
        self.register_guid(guid)?;
        let id = VoucherId(Self::id_for(
            &self.reuse,
            Kind::Voucher,
            guid,
            &mut self.next_voucher,
            "vouchers",
        )?);
        self.apply_stock_masters(&label, &stock)?;
        ledger_lines.extend(stock.ledger_lines);
        let mode = voucher_mode(invoice, !stock.inventory.is_empty());
        let voucher = Voucher {
            id,
            type_id,
            number: v.number.clone().map(Into::into),
            rare: ledgerly_model::RareFields {
                extra: extra.into(),
                ..ledgerly_model::RareFields::EMPTY
            }
            .into(),
            date: v.date,
            status,
            mode,
            party,
            place_of_supply: supply.place_of_supply,
            reverse_charge: supply.reverse_charge,
            reference: supply.reference,
            reference_date: supply.reference_date,
            narration: v.narration.clone().unwrap_or_default().into(),
            ledger_lines: ledger_lines.into(),
            inventory_lines: stock.inventory.into(),
            gst: None,
            tally: (crate::file_import::tally_ref(Some(guid), v.alter_id)).map(Box::new),
        };
        self.post(&label, base, voucher);
        Ok(())
    }

    /// Posts a mapped voucher of `base`, a debit note marked as a customer's when its ledgers
    /// say so.
    fn post(&mut self, label: &str, base: BaseVoucherKind, mut voucher: Voucher) {
        match customer_note::judge(&self.masters, base, &voucher) {
            NoteSide::NotCustomer => {}
            NoteSide::Customer => voucher.rare.customer_debit_note = true,
            NoteSide::Unsure(note) => self.warn(label, note),
        }
        if let Some(note) = kept_gstin_note(&self.masters, base, &voucher) {
            self.warn(label, note);
        }
        self.vouchers.insert(voucher.id, voucher.clone());
        self.events.push(Event::VoucherPosted(voucher));
    }

    fn ledger_id(&self, label: &str, name: &str) -> Result<LedgerId, MapError> {
        self.ledgers
            .get(name)
            .copied()
            .ok_or_else(|| MapError::UnknownLedger {
                voucher: label.to_owned(),
                ledger: name.to_owned(),
            })
    }

    fn map_line(&mut self, label: &str, entry: &TLedgerEntry) -> Result<LedgerLine, MapError> {
        let ledger = self.ledger_id(label, &entry.ledger_name)?;
        let bills = self.map_bills(label, entry)?;
        let cost = stock::line_cost(label, entry, &self.masters)?;
        for node in entry.extra.iter().filter(|n| !stock::is_read_here(n)) {
            self.warn(
                label,
                format!(
                    "<{}> on the line for '{}' is not imported",
                    node.name, entry.ledger_name
                ),
            );
        }
        Ok(LedgerLine {
            rare: ledgerly_model::LineRare::new(),
            ledger,
            amount: SignedAmount {
                amount: entry.amount,
                side: entry.side,
            },
            bills: bills.into(),
            cost: cost.into(),
        })
    }

    /// Bill allocations keep the sign as written, so their side is derived from the line: the
    /// allocations must total the line in Tally's convention (debit negative), the same rule the
    /// model enforces (bill allocations sum to the line). Anything else is an error.
    fn map_bills(
        &mut self,
        label: &str,
        entry: &TLedgerEntry,
    ) -> Result<Vec<BillAllocation>, MapError> {
        if entry.bill_allocations.is_empty() {
            return Ok(Vec::new());
        }
        let money = |source: MoneyError| MapError::Money {
            context: format!("{label}, bills on '{}'", entry.ledger_name),
            source,
        };
        let line = match entry.side {
            DrCr::Dr => entry.amount.checked_neg().map_err(money)?,
            DrCr::Cr => entry.amount,
        };
        let mut total = Paise::ZERO;
        for bill in &entry.bill_allocations {
            total = total.checked_add(bill.amount).map_err(money)?;
        }
        if total != line {
            return Err(MapError::BillSumMismatch {
                voucher: label.to_owned(),
                ledger: entry.ledger_name.clone(),
                allocated: total.get(),
                line: line.get(),
            });
        }
        let mut out = Vec::new();
        for bill in &entry.bill_allocations {
            for node in &bill.extra {
                self.warn(
                    label,
                    format!("<{}> on bill '{}' is not imported", node.name, bill.name),
                );
            }
            let kind = bill_kind(label, bill)?;
            let debit_positive = bill.amount.checked_neg().map_err(money)?;
            out.push(BillAllocation {
                kind,
                name: bill.name.clone(),
                due_date: None,
                credit_days: None,
                amount: SignedAmount::from_signed(debit_positive).map_err(money)?,
            });
        }
        Ok(out)
    }
}

/// Works out the stock `vouchers` move as the books will when they load: a voucher whose stock
/// effect they refuse is [`MapError::Unsupported`], named by type, number and date.
pub(crate) fn check_stock(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
) -> Result<(), MapError> {
    match ledgerly_store::stock_load::moves_from_vouchers(masters, vouchers) {
        Ok(_) => Ok(()),
        Err(StoreError::Unsupported { voucher, reason }) => Err(MapError::Unsupported {
            what: vouchers.get(&voucher).map_or_else(
                || format!("voucher {}", voucher.0),
                |v| describe_voucher(masters, v),
            ),
            reason: format!("the books would refuse its stock: {reason}"),
        }),
        Err(other) => Err(MapError::Unsupported {
            what: "the stock of the imported vouchers".to_owned(),
            reason: other.to_string(),
        }),
    }
}

/// A voucher as the user knows it: `Sales voucher 1 dated 2026-05-01`.
pub(crate) fn describe_voucher(masters: &Masters, v: &Voucher) -> String {
    format!(
        "{} voucher {} dated {}",
        masters
            .voucher_types
            .get(&v.type_id)
            .map_or("", |t| t.name.as_str()),
        v.number.as_deref().unwrap_or("(no number)"),
        v.date
    )
}

/// The builders' view of a record from the pull.
fn fields<'a>(rec: &'a MasterRecord, kind: &'static str) -> Fields<'a> {
    Fields {
        kind,
        name: &rec.name,
        parent: rec.parent.as_deref(),
        attributes: &rec.attributes,
        extra: &rec.extra,
        tally: Some(rec.tally_ref.clone()),
    }
}

/// The kind of a master and its record.
fn kind_and_record(m: &TallyMaster) -> (ImportMasterKind, &MasterRecord) {
    match m {
        TallyMaster::Group(r) => (ImportMasterKind::Group, r),
        TallyMaster::Ledger(r) => (ImportMasterKind::Ledger, r),
        TallyMaster::StockItem(r) => (ImportMasterKind::StockItem, r),
        TallyMaster::Unit(r) => (ImportMasterKind::Unit, r),
        TallyMaster::Godown(r) => (ImportMasterKind::Godown, r),
        TallyMaster::VoucherType(r) => (ImportMasterKind::VoucherType, r),
        TallyMaster::CostCentre(r) => (ImportMasterKind::CostCentre, r),
        TallyMaster::CostCategory(r) => (ImportMasterKind::CostCategory, r),
        TallyMaster::StockGroup(r) => (ImportMasterKind::StockGroup, r),
    }
}

fn unit_ready(m: &Masters, rec: &MasterRecord) -> bool {
    ["BASEUNITS", "ADDITIONALUNITS"].iter().all(|tag| {
        extra_text(&rec.extra, tag)
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .is_none_or(|u| stock::unit_named(m, u).is_some())
    }) || extra_text(&rec.extra, "ISSIMPLEUNIT").is_some_and(|t| t.trim() == "Yes")
}

fn parent_ready(rec: &MasterRecord, known: impl Fn(&str) -> bool) -> bool {
    normalize_parent(rec.parent.as_deref()).is_none_or(|p| known(&p))
}

fn stock_group_ready(m: &Masters, rec: &MasterRecord) -> bool {
    parent_ready(rec, |p| stock::stock_group_named(m, p).is_some())
}

fn godown_ready(m: &Masters, rec: &MasterRecord) -> bool {
    parent_ready(rec, |p| stock::godown_named(m, p).is_some())
}

fn centre_ready(m: &Masters, rec: &MasterRecord) -> bool {
    parent_ready(rec, |p| stock::centre_named(m, p).is_some())
}

pub(crate) fn bill_kind(label: &str, bill: &TBillAllocation) -> Result<BillRefKind, MapError> {
    match bill.bill_type.as_deref() {
        Some("New Ref") => Ok(BillRefKind::New),
        Some("Agst Ref") => Ok(BillRefKind::Against),
        Some("Advance") => Ok(BillRefKind::Advance),
        Some("On Account") => Ok(BillRefKind::OnAccount),
        Some(other) => Err(MapError::Unsupported {
            what: format!("{label}: bill '{}' of type '{other}'", bill.name),
            reason: "bill type is not one of New Ref, Agst Ref, Advance, On Account (pending)"
                .to_owned(),
        }),
        None => Err(MapError::Unsupported {
            what: format!("{label}: bill '{}' without a type", bill.name),
            reason: "the kind of reference cannot be guessed (pending)".to_owned(),
        }),
    }
}

fn stuck_group_error(stuck: &[&MasterRecord]) -> MapError {
    let names: BTreeSet<&str> = stuck.iter().map(|r| r.name.as_str()).collect();
    for rec in stuck {
        let parent = normalize_parent(rec.parent.as_deref()).unwrap_or_default();
        if names.contains(parent.as_str()) {
            continue;
        }
        return MapError::UnknownParent {
            kind: "group",
            name: rec.name.clone(),
            parent,
        };
    }
    MapError::GroupCycle {
        name: stuck.first().map_or_default(|r| r.name.clone()),
    }
}

/// The parent name without control characters (Tally writes the root as a control character
/// followed by `Primary`), or `None` for a primary object.
pub(crate) fn normalize_parent(raw: Option<&str>) -> Option<String> {
    let cleaned: String = raw?.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "Primary" {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// The master's reserved name: the `RESERVEDNAME` attribute of the master element when it is
/// not empty (as an observed export writes it, `<LEDGER NAME="Profit &amp; Loss A/c"
/// RESERVEDNAME="Profit &amp; Loss A/c">`; blog.ghanshyamdigital.com, "Export Data from Tally
/// Prime Using XML", read 2026-11-27), else a `RESERVEDNAME` child element.
pub(crate) fn reserved_name(rec: &MasterRecord) -> Option<&str> {
    reserved_name_in(&rec.attributes, &rec.extra)
}

/// [`reserved_name`] over a master's attributes and child elements.
pub(crate) fn reserved_name_in<'a>(
    attributes: &'a [(String, String)],
    extra: &'a [RawElement],
) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(k, _)| k == "RESERVEDNAME")
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
        .or_else(|| extra_text(extra, "RESERVEDNAME"))
}

/// Whether a ledger under Primary is the predefined Profit & Loss A/c: by its reserved name, or
/// by its name when the export gives no reserved name.
pub(crate) fn is_profit_and_loss(rec: &MasterRecord) -> bool {
    is_profit_and_loss_in(&rec.name, &rec.attributes, &rec.extra)
}

/// [`is_profit_and_loss`] over a master's name, attributes and child elements.
pub(crate) fn is_profit_and_loss_in(
    name: &str,
    attributes: &[(String, String)],
    extra: &[RawElement],
) -> bool {
    reserved_name_in(attributes, extra).unwrap_or(name) == PROFIT_AND_LOSS_LEDGER
}

/// Text of the first child element called `tag`, trimmed; `None` when absent or empty.
pub(crate) fn extra_text<'a>(extra: &'a [RawElement], tag: &str) -> Option<&'a str> {
    extra
        .iter()
        .find(|e| e.name == tag)
        .map(|e| e.text.trim())
        .filter(|t| !t.is_empty())
}

fn bad_value(object: &str, tag: &str, value: &str, reason: &str) -> MapError {
    MapError::BadValue {
        object: object.to_owned(),
        tag: tag.to_owned(),
        value: value.to_owned(),
        reason: reason.to_owned(),
    }
}

pub(crate) fn parse_yes_no(object: &str, tag: &str, text: &str) -> Result<bool, MapError> {
    match text.trim() {
        "Yes" => Ok(true),
        "No" => Ok(false),
        other => Err(bad_value(object, tag, other, "is not Yes or No")),
    }
}

/// A Yes/No child of a master; `None` when the child is absent.
pub(crate) fn element_flag(
    object: &str,
    extra: &[RawElement],
    tag: &str,
) -> Result<Option<bool>, MapError> {
    match extra.iter().find(|e| e.name == tag) {
        Some(e) => parse_yes_no(object, tag, &e.text).map(Some),
        None => Ok(None),
    }
}

/// A Yes/No child of a voucher; `None` when the child is absent.
pub(crate) fn node_flag(
    object: &str,
    extra: &[RawNode],
    tag: &str,
) -> Result<Option<bool>, MapError> {
    match extra.iter().find(|n| n.name == tag) {
        Some(n) => parse_yes_no(object, tag, &n.text).map(Some),
        None => Ok(None),
    }
}

/// A Yes/No child of a voucher that must be present. An absent flag is unknown, not `No`: the
/// pull requests every such flag, so a response without one is refused (rule A1).
fn required_node_flag(object: &str, extra: &[RawNode], tag: &str) -> Result<bool, MapError> {
    node_flag(object, extra, tag)?.ok_or_else(|| MapError::Unsupported {
        what: format!("{object} has no <{tag}> in the export"),
        reason: format!(
            "an absent <{tag}> is unknown, not No, so the voucher is refused until the flag is \
             read (pending an observed capture)"
        ),
    })
}

fn check_opening_is_zero(object: &str, extra: &[RawElement]) -> Result<(), MapError> {
    // An absent or empty OPENINGBALANCE is unknown, not zero: the pull requests the field, so a
    // ledger without it is refused rather than imported with an opening of zero (rule A1).
    let Some(text) = extra_text(extra, "OPENINGBALANCE") else {
        return Err(MapError::Unsupported {
            what: format!("{object} has no OPENINGBALANCE in the export"),
            reason: "an absent opening balance is unknown, not zero; whether the other program omits zero \
                     openings is pending an observed capture"
                .to_owned(),
        });
    };
    let value = Decimal::from_str(text).map_err(|_| {
        bad_value(
            object,
            "OPENINGBALANCE",
            text,
            "is not a plain decimal amount",
        )
    })?;
    if value.is_zero() {
        Ok(())
    } else {
        Err(MapError::Unsupported {
            what: format!("{object} has an opening balance of {text}"),
            reason: "the debit/credit sign of a master's OPENINGBALANCE is not documented (R8 \
                     covers voucher lines only), so it is pending"
                .to_owned(),
        })
    }
}

/// Base kind from a Tally voucher type name (names from research R1).
pub(crate) fn base_kind(name: &str) -> Option<BaseVoucherKind> {
    Some(match name {
        "Contra" => BaseVoucherKind::Contra,
        "Payment" => BaseVoucherKind::Payment,
        "Receipt" => BaseVoucherKind::Receipt,
        "Journal" => BaseVoucherKind::Journal,
        "Sales" => BaseVoucherKind::Sales,
        "Purchase" => BaseVoucherKind::Purchase,
        "Credit Note" => BaseVoucherKind::CreditNote,
        "Debit Note" => BaseVoucherKind::DebitNote,
        "Memorandum" => BaseVoucherKind::Memorandum,
        "Reversing Journal" => BaseVoucherKind::ReversingJournal,
        "Receipt Note" => BaseVoucherKind::ReceiptNote,
        "Delivery Note" => BaseVoucherKind::DeliveryNote,
        // The type's name on <https://help.tallysolutions.com/sales-return-tally/> (read
        // 2026-12-25) is Rejections In; the singular is this app's own.
        "Rejection In" | "Rejections In" => BaseVoucherKind::RejectionIn,
        "Rejection Out" | "Rejections Out" => BaseVoucherKind::RejectionOut,
        "Stock Journal" => BaseVoucherKind::StockJournal,
        "Physical Stock" => BaseVoucherKind::PhysicalStock,
        "Sales Order" => BaseVoucherKind::SalesOrder,
        "Purchase Order" => BaseVoucherKind::PurchaseOrder,
        _ => return None,
    })
}

pub(crate) fn voucher_label(v: &TVoucher) -> String {
    format!(
        "{} voucher {} dated {}",
        v.voucher_type,
        v.number.as_deref().unwrap_or("(no number)"),
        v.date
    )
}

/// Status from the `ISCANCELLED`, `ISOPTIONAL` and `ISPOSTDATED` flags, all three of which must be
/// present. A voucher with none of them set is regular; with more than one set it is refused.
fn status_of(label: &str, extra: &[RawNode]) -> Result<VoucherStatus, MapError> {
    let flags = [
        ("ISCANCELLED", VoucherStatus::Cancelled),
        ("ISOPTIONAL", VoucherStatus::Optional),
        ("ISPOSTDATED", VoucherStatus::PostDated),
    ];
    let mut set: Vec<VoucherStatus> = Vec::new();
    for (tag, status) in flags {
        if required_node_flag(label, extra, tag)? {
            set.push(status);
        }
    }
    match set.as_slice() {
        [] => Ok(VoucherStatus::Regular),
        [one] => Ok(*one),
        [..] => Err(MapError::Unsupported {
            what: format!("{label} is flagged cancelled, optional or post-dated more than once"),
            reason: "the combination has no single status in the books (pending)".to_owned(),
        }),
    }
}

/// How a voucher was entered: an invoice with stock, an invoice without, or plain Dr/Cr lines.
fn voucher_mode(invoice: bool, has_stock: bool) -> VoucherMode {
    match (invoice, has_stock) {
        (true, true) => VoucherMode::ItemInvoice,
        (true, false) => VoucherMode::AccountingInvoice,
        (false, _) => VoucherMode::AsVoucher,
    }
}

/// Every unmodelled element and attribute of the voucher, keyed by tag (attributes as `@NAME`).
/// A repeated key gets `#2`, `#3`, ... so nothing is overwritten.
pub(crate) fn voucher_extra(v: &TVoucher) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (key, value) in &v.attrs {
        insert_unique(&mut out, &format!("@{key}"), value.clone());
    }
    // A stock journal's lines are given a second time in the lists of its two sides (round s111):
    // they are its stock ([`crate::journal`]), not a detail to keep as text.
    for node in v
        .extra
        .iter()
        .filter(|n| !crate::journal::is_side_list(&n.name))
    {
        insert_unique(&mut out, &node.name, node_value(node));
    }
    out
}

pub(crate) fn insert_unique(map: &mut BTreeMap<String, String>, key: &str, value: String) {
    if !map.contains_key(key) {
        map.insert(key.to_owned(), value);
        return;
    }
    let mut n: u64 = 2;
    loop {
        let candidate = format!("{key}#{n}");
        if let std::collections::btree_map::Entry::Vacant(e) = map.entry(candidate) {
            e.insert(value);
            return;
        }
        n = n.saturating_add(1);
    }
}

/// A leaf's text, or the element written back as XML when it has attributes or children.
fn node_value(node: &RawNode) -> String {
    if node.attrs.is_empty() && node.children.is_empty() {
        return node.text.clone();
    }
    let mut out = String::new();
    write_node(node, &mut out);
    out
}

fn write_node(node: &RawNode, out: &mut String) {
    out.push('<');
    out.push_str(&node.name);
    for (key, value) in &node.attrs {
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        out.push_str(&escape(value));
        out.push('"');
    }
    out.push('>');
    out.push_str(&escape(&node.text));
    for child in &node.children {
        write_node(child, out);
    }
    out.push_str("</");
    out.push_str(&node.name);
    out.push('>');
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
