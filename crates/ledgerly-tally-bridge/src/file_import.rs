//! Import from a file in the other program's XML import form into a company that is already open
//! (S22).
//!
//! The help page on importing (<https://help.tallysolutions.com/import-data-from-xml-or-json/>,
//! read 2026-11-27) imports masters or transactions from a file into the open company. For
//! masters it asks how to treat a master that already exists, with the three choices on
//! <https://help.tallysolutions.com/import-data-faq/> (read 2026-11-27): Combine Opening Balance,
//! Ignore Duplicates and Modify with New Data ([`MasterBehaviour`]). Transactions need their
//! masters in the company already; anything that cannot be imported is listed as an exception.
//!
//! This module turns one master or voucher into the change the facade should make, resolved by
//! name against the books as they are at that moment. The facade runs each change through the
//! engine (so the period lock and the voucher checks apply) and counts the outcome.
//!
//! # Derived defaults
//!
//! The sample import file on <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27)
//! marks only `NAME` and `PARENT` as mandatory for a ledger, and its sales voucher carries no
//! `GUID` and none of the `ISCANCELLED`, `ISOPTIONAL`, `ISPOSTDATED` or `ISINVOICE` flags. So, in a
//! file (unlike the live pull, which asks for every field):
//! - an absent `OPENINGBALANCE` on a new ledger is no opening balance (zero);
//! - an absent status flag means the voucher is not cancelled, optional or post-dated;
//! - an absent `ISINVOICE` means the voucher is in voucher mode, as the sample's "As Voucher";
//! - an absent `GUID` means the object carries no identity from the other program.
//!
//! A master's `OPENINGBALANCE` is negative for a debit and positive for a credit (the same
//! derived convention as [`crate::import`]).
//!
//! # Bill-wise details
//!
//! The sample file creates the party ledger "Customer ABC" under Sundry Debtors with only `NAME`
//! and `PARENT`, and its sales voucher carries `BILLALLOCATIONS` on that ledger, which the page
//! says are mandatory "only for party ledger". So a ledger the file creates under Sundry Debtors
//! or Sundry Creditors, or a group under them, with no `ISBILLWISEON`, keeps balances
//! bill-by-bill; an explicit `ISBILLWISEON` wins, and other ledgers are not bill-wise unless the
//! file says so. (Created by hand, a ledger is bill-wise only when the user sets "Maintain
//! balances bill-by-bill" to Yes, <https://help.tallysolutions.com/set-up-party-ledger/>, read
//! 2026-11-27; that is the masters screen's default, not this module's.)
//!
//! On a voucher line:
//! - bills on a ledger that is not bill-wise are left out and said: the Bill Allocations
//!   collection "won't be available" for such a ledger (TDL reference appendix,
//!   <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
//!   read 2026-11-27);
//! - a line on a bill-wise ledger with no bills is one On Account allocation of the whole line,
//!   and said: On Account records "an amount without linking it to a specific invoice or bill"
//!   (<https://help.tallysolutions.com/receivables-payables-tracking-methods/>, read 2026-11-27).
//!
//! The FAQ says a voucher type with automatic numbering numbers the imported vouchers itself; the
//! number from the file is then kept in the voucher's `extra` under `VOUCHERNUMBER`.
//! (`ledgerly-api` gives a sales invoice and a credit or debit note the file's number back, since
//! the law makes it a particular of the document.)

use std::collections::BTreeMap;
use std::str::FromStr;

pub use crate::tracked::without_note;
use ledgerly_core::format::format_inr;
use ledgerly_core::{
    BatchId, Decimal, DrCr, GroupId, LedgerId, MoneyError, Paise, RoundingRule, SignedAmount,
    StateCode, StockItemId, TallyRef, VoucherId, VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::cash_buyer::kept_gstin_note;
use ledgerly_model::{
    Batch, BillAllocation, BillRefKind, BillWiseConfig, Books, CostCategory, CostCentre, Godown,
    Group, GstClassification, Ledger, LedgerLine, Masters, NumberingConfig, NumberingMethod,
    OpeningStock, ReservedGroup, ReservedLedger, RestartPeriod, StockGroup, StockItem, TaxDetails,
    Unit, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
pub use ledgerly_tally_xml::masters::{ImportMaster, ImportMasterKind};
use ledgerly_tally_xml::masters::{RawElement, decode_xml_bytes, parse_import_masters_bytes};
pub use ledgerly_tally_xml::vouchers::TVoucher;
use ledgerly_tally_xml::vouchers::{
    TLedgerEntry, action_asked, check_envelope_root, parse_vouchers_listed,
};

use crate::customer_note::{self, NoteSide};
use crate::mapping::{
    MapError, bill_kind, element_flag, extra_text, insert_unique, is_profit_and_loss_in, node_flag,
    normalize_parent, voucher_extra, voucher_label,
};
use crate::stock::{self, Built, Fields};

/// How a master that already exists in the company is treated (the import screen's "Behaviour
/// of import if masters already exists").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MasterBehaviour {
    /// Add the file's opening balance to the existing ledger's opening balance.
    CombineOpeningBalance,
    /// Keep the existing master as it is.
    IgnoreDuplicates,
    /// Replace the existing master's group and opening balance with the file's.
    ModifyWithNewData,
}

/// The change one master asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "a step lives only while one import runs"
)]
pub enum MasterStep {
    /// Create this group (its id is 0: the facade numbers it).
    CreateGroup(Group),
    /// Alter the existing group to this.
    AlterGroup(Group),
    /// Create this ledger (its id is 0: the facade numbers it).
    CreateLedger(Ledger),
    /// Alter the existing ledger to this; `combined` when only the opening balance was added to.
    AlterLedger {
        /// The ledger after the change.
        ledger: Ledger,
        /// Whether this is Combine Opening Balance.
        combined: bool,
    },
    /// Create this unit (id 0).
    CreateUnit(Unit),
    /// Alter the existing unit to this.
    AlterUnit(Unit),
    /// Create this stock group (id 0).
    CreateStockGroup(StockGroup),
    /// Alter the existing stock group to this.
    AlterStockGroup(StockGroup),
    /// Create this godown (id 0).
    CreateGodown(Godown),
    /// Alter the existing godown to this.
    AlterGodown(Godown),
    /// Create this cost category (id 0).
    CreateCostCategory(CostCategory),
    /// Alter the existing cost category to this.
    AlterCostCategory(CostCategory),
    /// Create this cost centre (id 0).
    CreateCostCentre(CostCentre),
    /// Alter the existing cost centre to this.
    AlterCostCentre(CostCentre),
    /// Create this stock item, then its batches and its openings in them.
    CreateStockItem(StockItemPlan),
    /// Alter the existing stock item to this.
    AlterStockItem(StockItem),
    /// Create this voucher type (id 0), numbered by hand (round s32).
    CreateVoucherType(VoucherType),
    /// Nothing to change, and why.
    Ignore(String),
}

/// A stock item to create. Its openings in named batches need the batch masters, which need the
/// item's id: create [`StockItemPlan::item`] first, then the batches and the altered item that
/// [`StockItemPlan::after_create`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockItemPlan {
    /// The item with its openings outside batches (id 0).
    pub item: StockItem,
    batch_openings: Vec<stock::BatchOpening>,
}

impl StockItemPlan {
    /// Whether the item has openings in named batches, to add after it is created.
    #[must_use]
    pub fn has_batch_openings(&self) -> bool {
        !self.batch_openings.is_empty()
    }

    /// The batches to create, numbered from `first_batch`, and the item `created` (as the
    /// company holds it now) with its openings in them.
    ///
    /// # Errors
    /// An [`Exception`] when the batch ids run out.
    pub fn after_create(
        &self,
        created: &StockItem,
        first_batch: BatchId,
    ) -> Result<(Vec<Batch>, StockItem), Exception> {
        let plan = stock::ItemPlan {
            item: self.item.clone(),
            batch_openings: self.batch_openings.clone(),
            dropped: Vec::new(),
            reverse_charge: Some(self.item.reverse_charge),
            priced: !self.item.gst_history.is_empty(),
            gst_unread: None,
        };
        let object = format!("stock item '{}'", created.name);
        let batches = plan
            .batches(created.id, first_batch.0)
            .map_err(|e| from_map(&object, &e))?;
        let after = plan.with_batch_openings(created, &batches);
        Ok((batches, after))
    }
}

/// Something in the file that was not imported, and why (the import's exceptions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    /// The object, such as `ledger 'Kumar Textiles'`.
    pub object: String,
    /// Why it was not imported.
    pub reason: String,
}

/// A master's step and the fields of it that were not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterPlan {
    /// The change to make.
    pub step: MasterStep,
    /// Fields in the file that are not imported, as messages.
    pub dropped: Vec<String>,
}

/// A non-fatal problem the reader met, at a byte offset of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWarning {
    /// Byte offset in the file.
    pub offset: usize,
    /// What the reader met.
    pub message: String,
}

/// What a file holds, with the reader's warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileContents<T> {
    /// The objects, in document order.
    pub items: Vec<T>,
    /// Non-fatal problems the reader met.
    pub warnings: Vec<FileWarning>,
    /// Objects of the file that could not be read, or are not ones to create. The others are in
    /// `items`.
    pub unread: Vec<Exception>,
}

/// Reads the masters of an import file.
///
/// # Errors
/// The reader's error as text when the file is not a readable XML document of masters.
pub fn read_masters(bytes: &[u8]) -> Result<FileContents<ImportMaster>, String> {
    let parsed = parse_import_masters_bytes(bytes).map_err(|e| e.to_string())?;
    Ok(FileContents {
        items: parsed.masters,
        warnings: parsed
            .warnings
            .iter()
            .map(|w| FileWarning {
                offset: w.offset,
                message: w.message.clone(),
            })
            .collect(),
        unread: Vec::new(),
    })
}

/// Reads the vouchers of an import file. A voucher that cannot be read is listed in
/// [`FileContents::unread`] and the others are read.
///
/// # Errors
/// The reader's error as text when the file is not a readable XML document.
pub fn read_vouchers(bytes: &[u8]) -> Result<FileContents<TVoucher>, String> {
    let text = decode_xml_bytes(bytes).map_err(|e| e.to_string())?;
    check_envelope_root(&text).map_err(|e| e.to_string())?;
    let listed = parse_vouchers_listed(&text).map_err(|e| e.to_string())?;
    let beside = (listed.masters > 0).then(|| FileWarning {
        offset: 0,
        message: format!(
            "the file also holds {} master(s), which an import of transactions does not read: \
             import the file as masters too",
            listed.masters
        ),
    });
    Ok(FileContents {
        items: listed.vouchers,
        warnings: beside.into_iter().collect(),
        unread: listed
            .unread
            .into_iter()
            .map(|u| exception(&u.object, u.reason))
            .collect(),
    })
}

/// `ledger 'Name'`, `group 'Name'` and so on.
#[must_use]
pub fn master_label(m: &ImportMaster) -> String {
    format!("{} '{}'", kind_word(m.kind), m.name)
}

/// `Sales voucher SO-12 dated 2026-10-05`.
#[must_use]
pub fn voucher_object(v: &TVoucher) -> String {
    voucher_label(v)
}

fn kind_word(kind: ImportMasterKind) -> &'static str {
    match kind {
        ImportMasterKind::Group => "group",
        ImportMasterKind::Ledger => "ledger",
        ImportMasterKind::StockItem => "stock item",
        ImportMasterKind::Unit => "unit",
        ImportMasterKind::Godown => "godown",
        ImportMasterKind::VoucherType => "voucher type",
        ImportMasterKind::CostCentre => "cost centre",
        ImportMasterKind::CostCategory => "cost category",
        ImportMasterKind::StockGroup => "stock group",
    }
}

fn exception(object: &str, reason: impl Into<String>) -> Exception {
    Exception {
        object: object.to_owned(),
        reason: reason.into(),
    }
}

fn from_map(object: &str, error: &MapError) -> Exception {
    exception(object, error.to_string())
}

/// The identity in the other program of a record with `guid`, when it has one.
pub(crate) fn tally_ref(guid: Option<&str>, alter_id: Option<u64>) -> Option<TallyRef> {
    guid.map(|g| TallyRef {
        guid: g.to_owned(),
        alter_id,
    })
}

fn group_named(masters: &Masters, name: &str) -> Option<GroupId> {
    masters
        .groups
        .values()
        .find(|g| g.name == name)
        .map(|g| g.id)
}

fn ledger_named(masters: &Masters, name: &str) -> Option<LedgerId> {
    masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
}

/// The change master `m` asks for in `masters` under `behaviour`.
///
/// # Errors
/// An [`Exception`] when the master cannot be imported: an unknown parent group, a kind of master
/// that is not supported yet, a value that cannot be read.
pub fn master_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    company_state: Option<StateCode>,
) -> Result<MasterPlan, Exception> {
    let object = master_label(m);
    if let Some(why) = not_to_create(m) {
        return Err(exception(&object, why));
    }
    match m.kind {
        ImportMasterKind::Group => group_step(m, masters, behaviour, &object),
        ImportMasterKind::Ledger => ledger_step(m, masters, behaviour, &object, company_state),
        ImportMasterKind::VoucherType => {
            if masters.voucher_types.values().any(|t| t.name == m.name) {
                Ok(MasterPlan {
                    step: MasterStep::Ignore(
                        "the company already has a voucher type of this name".to_owned(),
                    ),
                    dropped: Vec::new(),
                })
            } else {
                voucher_type_step(m, &object)
            }
        }
        ImportMasterKind::Unit => unit_step(m, masters, behaviour, &object),
        ImportMasterKind::StockGroup => stock_group_step(m, masters, behaviour, &object),
        ImportMasterKind::Godown => godown_step(m, masters, behaviour, &object),
        ImportMasterKind::CostCategory => {
            let existing = masters.cost_categories.values().find(|c| named(&c.name, m));
            simple_step(
                existing,
                behaviour,
                &object,
                || Ok(stock::cost_category(&fields(m, "cost category"))),
                |after, before| after.id = before.id,
                MasterStep::CreateCostCategory,
                MasterStep::AlterCostCategory,
            )
        }
        ImportMasterKind::CostCentre => cost_centre_step(m, masters, behaviour, &object),
        ImportMasterKind::StockItem => stock_item_step(m, masters, behaviour, &object),
    }
}

/// Why a master of the file is not one to bring in: the file deletes it. (An `Alter` names a master
/// that is there, and goes by the behaviour chosen for those.)
fn not_to_create(m: &ImportMaster) -> Option<String> {
    let delete = m
        .attributes
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("ACTION") && v.trim().eq_ignore_ascii_case("Delete"));
    if delete {
        return action_asked(&m.attributes);
    }
    let marked = extra_text(&m.extra, "ISDELETED").is_some_and(|t| t.eq_ignore_ascii_case("Yes"));
    marked.then(|| "the file marks it as deleted".to_owned())
}

/// The step for a stock group of the file.
fn stock_group_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = masters.stock_groups.values().find(|g| named(&g.name, m));
    simple_step(
        existing,
        behaviour,
        object,
        || stock::stock_group(&fields(m, "stock group"), masters),
        |after, before| {
            after.id = before.id;
            after.ineligible_itc = before.ineligible_itc;
            if m.parent.is_none() {
                after.parent = before.parent;
            }
            if after.tally.is_none() {
                after.tally.clone_from(&before.tally);
            }
        },
        MasterStep::CreateStockGroup,
        MasterStep::AlterStockGroup,
    )
}

/// The step for a godown of the file.
fn godown_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = masters.godowns.values().find(|g| named(&g.name, m));
    simple_step(
        existing,
        behaviour,
        object,
        || stock::godown(&fields(m, "godown"), masters),
        |after, before| {
            after.id = before.id;
            after.gst_place.clone_from(&before.gst_place);
            if m.parent.is_none() {
                after.parent = before.parent;
            }
            if after.tally.is_none() {
                after.tally.clone_from(&before.tally);
            }
        },
        MasterStep::CreateGodown,
        MasterStep::AlterGodown,
    )
}

/// The step for a cost centre of the file.
fn cost_centre_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = masters.cost_centres.values().find(|c| named(&c.name, m));
    simple_step(
        existing,
        behaviour,
        object,
        || stock::cost_centre(&fields(m, "cost centre"), masters),
        |after, before| {
            after.id = before.id;
            if !m.extra.iter().any(|e| e.name == "CATEGORY") {
                after.category = before.category;
            }
            if m.parent.is_none() && after.category == before.category {
                after.parent = before.parent;
            }
        },
        MasterStep::CreateCostCentre,
        MasterStep::AlterCostCentre,
    )
}

fn named(existing: &str, m: &ImportMaster) -> bool {
    existing.trim().to_lowercase() == m.name.trim().to_lowercase()
}

fn fields<'a>(m: &'a ImportMaster, kind: &'static str) -> Fields<'a> {
    Fields {
        kind,
        name: &m.name,
        parent: m.parent.as_deref(),
        attributes: &m.attributes,
        extra: &m.extra,
        tally: tally_ref(m.guid.as_deref(), m.alter_id),
    }
}

/// The step for a master with no opening balance: create it, or treat the one of its name as
/// `behaviour` says. Combine Opening Balance has nothing to combine, so it keeps the master as
/// Ignore Duplicates does.
fn simple_step<T: Clone + PartialEq>(
    existing: Option<&T>,
    behaviour: MasterBehaviour,
    object: &str,
    make: impl FnOnce() -> Result<Built<T>, MapError>,
    keep_identity: impl Fn(&mut T, &T),
    create: fn(T) -> MasterStep,
    alter: fn(T) -> MasterStep,
) -> Result<MasterPlan, Exception> {
    let ignore = |why: &str| {
        Ok(MasterPlan {
            step: MasterStep::Ignore(why.to_owned()),
            dropped: Vec::new(),
        })
    };
    match (existing, behaviour) {
        (
            None,
            MasterBehaviour::IgnoreDuplicates
            | MasterBehaviour::CombineOpeningBalance
            | MasterBehaviour::ModifyWithNewData,
        ) => {
            let read = make().map_err(|e| from_map(object, &e))?;
            Ok(MasterPlan {
                step: create(read.value),
                dropped: read.dropped,
            })
        }
        (Some(_), MasterBehaviour::IgnoreDuplicates) => {
            ignore("a master of this name exists; it is kept")
        }
        (Some(_), MasterBehaviour::CombineOpeningBalance) => {
            ignore("a master of this name exists and has no opening balance to combine; it is kept")
        }
        (Some(before), MasterBehaviour::ModifyWithNewData) => {
            let read = make().map_err(|e| from_map(object, &e))?;
            let mut new = read.value;
            keep_identity(&mut new, before);
            if new == *before {
                return ignore("a master of this name exists and the file changes nothing in it");
            }
            Ok(MasterPlan {
                step: alter(new),
                dropped: read.dropped,
            })
        }
    }
}

fn unit_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = masters.units.values().find(|u| named(&u.symbol, m));
    let mut plan = simple_step(
        existing,
        behaviour,
        object,
        || stock::unit(&fields(m, "unit"), masters),
        |after, before| {
            after.id = before.id;
            if after.formal_name.is_empty() {
                after.formal_name.clone_from(&before.formal_name);
            }
            if after.kind == before.kind && !m.extra.iter().any(|e| e.name == "DECIMALPLACES") {
                after.decimals = before.decimals;
            }
            if after.uqc.is_none() {
                after.uqc.clone_from(&before.uqc);
            }
            if after.tally.is_none() {
                after.tally.clone_from(&before.tally);
            }
        },
        MasterStep::CreateUnit,
        MasterStep::AlterUnit,
    )?;
    if let MasterStep::CreateUnit(unit) | MasterStep::AlterUnit(unit) = &plan.step {
        plan.dropped.extend(stock::no_unit_code_note(unit));
    }
    Ok(plan)
}

/// What Ignore Duplicates says of a stock item that exists, naming an opening quantity the file
/// gives and the item does not have.
fn kept_item_note(held: &StockItem, m: &ImportMaster) -> String {
    let kept = "a stock item of this name exists; it is kept";
    let given = extra_text(&m.extra, "OPENINGBALANCE").unwrap_or_default();
    let number = given.split_whitespace().next().unwrap_or_default();
    let ours: Decimal = held.opening.iter().map(|o| o.qty.0).sum();
    if Decimal::from_str(number).is_ok_and(|q| q == ours) || number.is_empty() {
        return kept.to_owned();
    }
    format!(
        "{kept} with its own opening stock. The file's opening stock of {given} was not brought in"
    )
}

/// Gives `after`, a stock item as the file has it, what `before`, the one in the books, holds and
/// the file says nothing of (round s110). A field the file leaves out is not new data: read as
/// empty it would take away the item's opening stock, GST rates or costing method. Returns a note
/// for an opening stock kept so.
fn keep_unsaid(m: &ImportMaster, before: &StockItem, after: &mut StockItem) -> Option<String> {
    let says = |tag: &str| m.extra.iter().any(|e| e.name == tag);
    if m.parent.is_none() {
        after.group = before.group;
    }
    if after.aliases.is_empty() {
        after.aliases.clone_from(&before.aliases);
    }
    if after.hsn.is_none() {
        after.hsn.clone_from(&before.hsn);
    }
    if !says("COSTINGMETHOD") {
        after.valuation = before.valuation;
    }
    after.track_mfg_date |= before.track_mfg_date;
    after.use_expiry_dates |= before.use_expiry_dates;
    let opening = ["OPENINGBALANCE", "OPENINGVALUE", "BATCHALLOCATIONS.LIST"];
    if opening.into_iter().any(says) || before.opening.is_empty() {
        return None;
    }
    after.opening.clone_from(&before.opening);
    Some("the file gives no opening stock; the item keeps the one it has here".to_owned())
}

/// Whether the openings of `held` are the ones a file gives, in batches (`batched`) and outside them
/// (`plain`), in any order (round s111): a file that says the same again replaces nothing.
fn same_batch_openings(
    masters: &Masters,
    held: &StockItem,
    plain: &[OpeningStock],
    batched: &[stock::BatchOpening],
) -> bool {
    let name = |id: BatchId| masters.batches.get(&id).map(|b| b.name.as_str());
    let is_held = |godown, batch: Option<&str>, qty, rate| {
        held.opening.iter().any(|h| {
            let theirs = h.batch.and_then(name);
            let same_batch = match (theirs, batch) {
                (Some(a), Some(b)) => stock::same(a, b),
                (None, None) => h.batch.is_none(),
                (Some(_), None) | (None, Some(_)) => false,
            };
            same_batch && h.godown == godown && h.qty == qty && h.rate == rate
        })
    };
    held.opening.len() == plain.len().saturating_add(batched.len())
        && plain.iter().all(|o| is_held(o.godown, None, o.qty, o.rate))
        && batched
            .iter()
            .all(|o| is_held(o.godown, Some(&o.batch), o.qty, o.rate))
}

/// Keeps the openings of `before` when the ones in batches the file gives are the same, and names
/// the batches whose dates differ; `after` has the file's openings outside batches.
fn keep_batch_openings(
    masters: &Masters,
    object: &str,
    before: &StockItem,
    after: &mut StockItem,
    batched: &[stock::BatchOpening],
) -> Result<Vec<String>, Exception> {
    if batched.is_empty() {
        return Ok(Vec::new());
    }
    if !same_batch_openings(masters, before, &after.opening, batched) {
        return Err(exception(
            object,
            "replacing the opening stock in batches of a stock item that exists is not supported \
             yet (pending)",
        ));
    }
    after.opening.clone_from(&before.opening);
    Ok(batched
        .iter()
        .filter_map(|o| {
            let held = masters
                .batches
                .values()
                .find(|b| b.item == before.id && stock::same(&b.name, &o.batch))?;
            crate::batch_dates::differs(held, &o.dates)
        })
        .collect())
}

/// Keeps the alternate unit of `before`, or none: an item that a voucher uses takes no other, so
/// none is given to an item that is here already (round s111).
fn keep_alternate_unit(before: &StockItem, after: &mut StockItem) -> Option<String> {
    let given = after.alt_unit;
    after.alt_unit = before.alt_unit;
    (given.is_some() && given != before.alt_unit).then(|| {
        "its alternate unit in the file is not taken: the item is here already, and one that a \
         voucher uses cannot change its units"
            .to_owned()
    })
}

fn stock_item_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = stock::item_named(masters, &m.name);
    let build = || stock::stock_item(&fields(m, "stock item"), masters, false);
    let ignore = |why: &str| {
        Ok(MasterPlan {
            step: MasterStep::Ignore(why.to_owned()),
            dropped: Vec::new(),
        })
    };
    match (existing, behaviour) {
        (
            None,
            MasterBehaviour::IgnoreDuplicates
            | MasterBehaviour::CombineOpeningBalance
            | MasterBehaviour::ModifyWithNewData,
        ) => {
            let plan = build().map_err(|e| from_map(object, &e))?;
            plan.check_new(object).map_err(|e| from_map(object, &e))?;
            Ok(MasterPlan {
                step: MasterStep::CreateStockItem(StockItemPlan {
                    item: plan.item,
                    batch_openings: plan.batch_openings,
                }),
                dropped: plan.dropped,
            })
        }
        (Some(held), MasterBehaviour::IgnoreDuplicates) => ignore(&kept_item_note(held, m)),
        (Some(_), MasterBehaviour::CombineOpeningBalance) => Err(exception(
            object,
            "combining the opening stock of a stock item that exists is not supported yet \
             (pending); import with Ignore Duplicates or Modify with New Data",
        )),
        (Some(before), MasterBehaviour::ModifyWithNewData) => {
            modify_stock_item(m, masters, object, before)
        }
    }
}

/// Modify with New Data for the stock item `before`: the file's fields, with what it does not say
/// kept.
fn modify_stock_item(
    m: &ImportMaster,
    masters: &Masters,
    object: &str,
    before: &StockItem,
) -> Result<MasterPlan, Exception> {
    let plan = stock::stock_item(&fields(m, "stock item"), masters, false)
        .map_err(|e| from_map(object, &e))?;
    let mut after = plan.item;
    let mut other_dates =
        keep_batch_openings(masters, object, before, &mut after, &plan.batch_openings)?;
    // What was kept is said also when the file then changes nothing.
    let mut kept: Vec<String> = keep_unsaid(m, before, &mut after).into_iter().collect();
    kept.append(&mut other_dates);
    let (rates, note) = crate::kept_here::rates(
        &before.gst_history,
        after.gst_history,
        plan.gst_unread.as_deref(),
    );
    after.gst_history = rates;
    kept.extend(note);
    after.id = before.id;
    kept.extend(crate::prices::keep(before, &mut after));
    kept.extend(keep_alternate_unit(before, &mut after));
    after.ineligible_itc = before.ineligible_itc;
    after.batches_enabled |= before.batches_enabled;
    // The file's bill of materials is not read (round s25), so the ones entered here are
    // kept.
    after.boms.clone_from(&before.boms);
    // A file that does not say keeps the company's flag (an item set here stays set).
    after.reverse_charge = plan.reverse_charge.unwrap_or(before.reverse_charge);
    if after.tally.is_none() {
        after.tally.clone_from(&before.tally);
    }
    if after == *before {
        return Ok(MasterPlan {
            step: MasterStep::Ignore(
                "a stock item of this name exists and the file changes nothing in it".to_owned(),
            ),
            dropped: kept,
        });
    }
    let mut dropped = plan.dropped;
    dropped.extend(kept);
    Ok(MasterPlan {
        step: MasterStep::AlterStockItem(after),
        dropped,
    })
}

/// The fields of `m` other than `consumed` that are not imported.
fn dropped(m: &ImportMaster, consumed: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for element in &m.extra {
        if !consumed.contains(&element.name.as_str()) {
            out.push(format!("field <{}> is not imported", element.name));
        }
    }
    for (key, value) in &m.attributes {
        // An empty RESERVEDNAME marks an ordinary master; a reserved name is read by the ledger
        // and group steps.
        let reserved = key == "RESERVEDNAME"
            && (value.trim().is_empty() || consumed.contains(&"RESERVEDNAME"));
        // Files write both `ACTION` and `Action` (round s78); it says only what to do.
        if key != "NAME" && key != "ACTION" && key != "Action" && !reserved {
            out.push(format!("attribute {key} is not imported"));
        }
    }
    out
}

fn parent_id(m: &ImportMaster, masters: &Masters, object: &str) -> Result<GroupId, Exception> {
    let Some(parent) = normalize_parent(m.parent.as_deref()) else {
        return Err(exception(
            object,
            "it has no parent group, so it cannot be placed in the chart of accounts here (a new \
             primary group needs its nature, which is not read from a file yet)",
        ));
    };
    group_named(masters, &parent).ok_or_else(|| {
        exception(
            object,
            format!("its parent group '{parent}' is not in the company or the file"),
        )
    })
}

fn group_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
) -> Result<MasterPlan, Exception> {
    let existing = masters.groups.values().find(|g| g.name == m.name);
    let Some(existing) = existing else {
        let parent = parent_id(m, masters, object)?;
        return Ok(MasterPlan {
            step: MasterStep::CreateGroup(Group {
                ineligible_itc: None,
                id: GroupId(0),
                name: m.name.clone(),
                aliases: Vec::new(),
                parent: Some(parent),
                reserved: None,
                nature: None,
                affects_gross_profit: false,
                tally: tally_ref(m.guid.as_deref(), m.alter_id),
            }),
            dropped: dropped(m, &[]),
        });
    };
    let ignore = |why: &str| {
        Ok(MasterPlan {
            step: MasterStep::Ignore(why.to_owned()),
            dropped: Vec::new(),
        })
    };
    match behaviour {
        MasterBehaviour::IgnoreDuplicates => ignore("a group of this name exists; it is kept"),
        MasterBehaviour::CombineOpeningBalance => {
            ignore("a group of this name exists; a group has no opening balance to combine")
        }
        MasterBehaviour::ModifyWithNewData => {
            let parent = match normalize_parent(m.parent.as_deref()) {
                None => existing.parent,
                Some(_) => Some(parent_id(m, masters, object)?),
            };
            if parent == existing.parent {
                return ignore("a group of this name exists and the file changes nothing in it");
            }
            if existing.reserved.is_some() {
                return Err(exception(
                    object,
                    "it is a reserved group, which cannot be moved under another group",
                ));
            }
            let mut after = existing.clone();
            after.parent = parent;
            Ok(MasterPlan {
                step: MasterStep::AlterGroup(after),
                dropped: dropped(m, &[]),
            })
        }
    }
}

/// The file's `OPENINGBALANCE`: `None` when absent or empty, negative for a debit.
fn opening(object: &str, extra: &[RawElement]) -> Result<Option<SignedAmount>, Exception> {
    let Some(text) = extra_text(extra, "OPENINGBALANCE") else {
        return Ok(None);
    };
    let value = Decimal::from_str(text).map_err(|_| {
        exception(
            object,
            format!("its opening balance '{text}' is not a plain decimal amount"),
        )
    })?;
    if value.normalize().scale() > 2 {
        return Err(exception(
            object,
            format!("its opening balance '{text}' has more than two decimal places"),
        ));
    }
    let amount = round_rupees_to_paise(value.abs(), RoundingRule::Truncate)
        .map_err(|_| exception(object, format!("its opening balance '{text}' is too large")))?;
    let side = if value.is_sign_negative() {
        DrCr::Dr
    } else {
        DrCr::Cr
    };
    Ok(Some(SignedAmount { amount, side }))
}

/// Refuses a new ledger whose opening balance the file gives only under a name that an answer to a
/// request has and a masters file does not: taking it as nil would be a wrong opening balance. The
/// vendor's demo answer (`CollLedgers Without TDL - Response.txt`, linked from
/// <https://help.tallysolutions.com/getting-started-with-tally-integrations/>, read 2026-12-25)
/// has these two names and no `OPENINGBALANCE`.
fn no_other_opening(m: &ImportMaster, object: &str) -> Result<(), Exception> {
    for tag in ["LEDOPENINGBALANCE", "TBALOPENING"] {
        let Some(text) = extra_text(&m.extra, tag) else {
            continue;
        };
        if !Decimal::from_str(text).is_ok_and(|d| d.is_zero()) {
            return Err(exception(
                object,
                format!(
                    "the file gives no <OPENINGBALANCE> but {text} as <{tag}>, so its opening \
                     balance is not known: export the masters from the other program and import that"
                ),
            ));
        }
    }
    Ok(())
}

const LEDGER_FIELDS: [&str; 4] = [
    "OPENINGBALANCE",
    "ISBILLWISEON",
    "ISCOSTCENTRESON",
    "RESERVEDNAME",
];

/// The fields a new ledger reads: [`LEDGER_FIELDS`], the party details and the GST details.
const LEDGER_CONSUMED: [&str; 21] = [
    LEDGER_FIELDS[0],
    LEDGER_FIELDS[1],
    LEDGER_FIELDS[2],
    LEDGER_FIELDS[3],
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
];

fn ledger_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
    company_state: Option<StateCode>,
) -> Result<MasterPlan, Exception> {
    let (gst, mut gst_notes) =
        stock::ledger_gst(object, &m.extra).map_err(|e| from_map(object, &e))?;
    let tax_read = stock::ledger_tax(&m.extra, company_state);
    gst_notes.extend(tax_read.notes);
    let file_opening = opening(object, &m.extra)?;
    let bill_wise =
        element_flag(object, &m.extra, "ISBILLWISEON").map_err(|e| from_map(object, &e))?;
    let cost_centres =
        element_flag(object, &m.extra, "ISCOSTCENTRESON").map_err(|e| from_map(object, &e))?;
    let existing = masters
        .ledgers
        .values()
        .find(|l| l.name == m.name)
        .or_else(|| profit_and_loss_of_file(m, masters));
    let Some(existing) = existing else {
        if file_opening.is_none() {
            no_other_opening(m, object)?;
        }
        let group = parent_id(m, masters, object)?;
        let (mut party, mut party_notes) = crate::party_history::party_details(object, &m.extra)
            .map_err(|e| from_map(object, &e))?;
        let level = crate::prices::party_level(&m.extra);
        party_notes.extend(crate::prices::set_level(level, &mut party));
        let mut notes = dropped(m, &LEDGER_CONSUMED);
        notes.append(&mut party_notes);
        notes.extend(gst_notes);
        notes.extend(no_bank_details_note(masters, Some(group)));
        let names = masters.ledgers.values().map(|l| l.name.as_str());
        notes.extend(look_alike_note(names, &m.name));
        let bill_wise = bill_wise.unwrap_or_else(|| under_parties(masters, group));
        return Ok(MasterPlan {
            step: MasterStep::CreateLedger(Ledger {
                ineligible_itc: None,
                id: LedgerId(0),
                name: m.name.clone(),
                aliases: Vec::new(),
                group: Some(group),
                opening: file_opening.unwrap_or_else(|| SignedAmount::dr(Paise::ZERO)),
                bill_wise: bill_wise.then_some(BillWiseConfig {
                    default_credit_days: None,
                }),
                cost_centres_applicable: cost_centres.unwrap_or(false),
                party,
                bank: None,
                tax: tax_read.tax,
                gst,
                reserved: None,
                tally: tally_ref(m.guid.as_deref(), m.alter_id),
                closing_values: Vec::new(),
            }),
            dropped: notes,
        });
    };
    existing_ledger_step(
        m,
        masters,
        behaviour,
        object,
        existing,
        LedgerFile {
            opening: file_opening,
            bill_wise,
            cost_centres,
            gst,
            gst_notes,
            tax: tax_read.tax,
        },
    )
}

/// The company's Profit & Loss A/c when the file's ledger under Primary is that ledger under
/// another name: its reserved name says so, or its GUID is the one the company's Profit & Loss
/// A/c carries from an earlier import. Matched by name otherwise.
fn profit_and_loss_of_file<'a>(m: &ImportMaster, masters: &'a Masters) -> Option<&'a Ledger> {
    if normalize_parent(m.parent.as_deref()).is_some() {
        return None;
    }
    let pl = masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ReservedLedger::ProfitAndLoss))?;
    let by_reserved_name = is_profit_and_loss_in(&m.name, &m.attributes, &m.extra);
    let by_guid = matches!(
        (m.guid.as_deref(), pl.tally.as_ref()),
        (Some(file), Some(ours)) if !file.trim().is_empty() && file.trim() == ours.guid
    );
    (by_reserved_name || by_guid).then_some(pl)
}

/// Whether `group` is Sundry Debtors or Sundry Creditors, or a group under one of them: a party
/// group, whose new ledgers keep balances bill-by-bill when the file does not say (see the module
/// docs).
fn under_parties(masters: &Masters, group: GroupId) -> bool {
    customer_note::under(
        masters,
        Some(group),
        &[ReservedGroup::SundryDebtors, ReservedGroup::SundryCreditors],
    )
}

/// What the file says about a ledger.
struct LedgerFile {
    opening: Option<SignedAmount>,
    bill_wise: Option<bool>,
    cost_centres: Option<bool>,
    /// Its GST details (`stock::ledger_gst`), and what of them was not imported.
    gst: Option<GstClassification>,
    gst_notes: Vec<String>,
    /// Its type of tax (`stock::ledger_tax`); the notes on what was not imported are in
    /// `gst_notes`.
    tax: Option<TaxDetails>,
}

/// What Ignore Duplicates says of a ledger that exists. An opening balance the file gives and the
/// ledger does not have is named with its amount: the books are short of it until the user enters
/// it.
fn kept_ledger_note(existing: &Ledger, file: Option<SignedAmount>) -> String {
    let words = |a: SignedAmount| {
        let side = match a.side {
            DrCr::Dr => "Dr",
            DrCr::Cr => "Cr",
        };
        format!("{} {side}", format_inr(a.amount))
    };
    let kept = "a ledger of this name exists; it is kept";
    match file {
        Some(f) if !f.amount.is_zero() && f != existing.opening => {
            let ours = if existing.opening.amount.is_zero() {
                "no opening balance".to_owned()
            } else {
                format!("its own opening balance of {}", words(existing.opening))
            };
            format!(
                "{kept} with {ours}. The file's opening balance of {} was not brought in: import \
                 with Modify with New Data or Combine Opening Balance, or enter it on the ledger",
                words(f)
            )
        }
        Some(_) | None => kept.to_owned(),
    }
}

/// What to tell the user about a new ledger under `group` that comes in with no bank details when
/// it is under Bank Accounts or Bank OD A/c (round s110).
#[must_use]
pub fn no_bank_details_note(masters: &Masters, group: Option<GroupId>) -> Option<String> {
    let bank = [ReservedGroup::BankAccounts, ReservedGroup::BankOd];
    customer_note::under(masters, group, &bank).then(|| {
        "it is a bank ledger and comes in with no account number, IFSC or bank name, which bank \
         reconciliation needs: open it in Masters and fill Bank details"
            .to_owned()
    })
}

/// What to tell the user about a new ledger called `name` when one of `names` differs from it only
/// in capitals (round s110). Both are kept: the help says names are unique
/// (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-21) and no public page read
/// says whether capitals make a name another one, so the two are named and not merged.
pub fn look_alike_note<'a>(names: impl Iterator<Item = &'a str>, name: &str) -> Option<String> {
    let key = name.trim().to_lowercase();
    let like = names
        .map(str::trim)
        .find(|n| *n != name.trim() && n.to_lowercase() == key)?;
    Some(format!(
        "a ledger '{like}' is there too, the same name in other capitals. Both are kept: if they \
         are one party, move the entries to one of them"
    ))
}

#[allow(
    clippy::too_many_lines,
    reason = "one match over the three documented behaviours"
)]
fn existing_ledger_step(
    m: &ImportMaster,
    masters: &Masters,
    behaviour: MasterBehaviour,
    object: &str,
    existing: &Ledger,
    file: LedgerFile,
) -> Result<MasterPlan, Exception> {
    let LedgerFile {
        opening: file_opening,
        bill_wise,
        cost_centres,
        gst,
        gst_notes,
        tax,
    } = file;
    let ignore = |why: &str| {
        Ok(MasterPlan {
            step: MasterStep::Ignore(why.to_owned()),
            dropped: Vec::new(),
        })
    };
    match behaviour {
        MasterBehaviour::IgnoreDuplicates => ignore(&kept_ledger_note(existing, file_opening)),
        MasterBehaviour::CombineOpeningBalance => {
            let Some(add) = file_opening else {
                return ignore(
                    "a ledger of this name exists and the file has no opening balance to combine",
                );
            };
            if add.amount.is_zero() {
                return ignore(
                    "a ledger of this name exists and the file's opening balance is zero",
                );
            }
            let money = |e: MoneyError| exception(object, format!("the combined opening: {e}"));
            let sum = existing
                .opening
                .to_signed()
                .map_err(money)?
                .checked_add(add.to_signed().map_err(money)?)
                .map_err(money)?;
            let mut after = existing.clone();
            after.opening = SignedAmount::from_signed(sum).map_err(money)?;
            Ok(MasterPlan {
                step: MasterStep::AlterLedger {
                    ledger: after,
                    combined: true,
                },
                dropped: Vec::new(),
            })
        }
        MasterBehaviour::ModifyWithNewData => {
            let mut after = existing.clone();
            // Only the Profit & Loss A/c is matched under another name; the file's name is new
            // data for it.
            after.name.clone_from(&m.name);
            if normalize_parent(m.parent.as_deref()).is_some() {
                after.group = Some(parent_id(m, masters, object)?);
            }
            if let Some(o) = file_opening {
                after.opening = o;
            }
            if let Some(on) = bill_wise {
                after.bill_wise = on.then(|| {
                    existing.bill_wise.unwrap_or(BillWiseConfig {
                        default_credit_days: None,
                    })
                });
            }
            if let Some(on) = cost_centres {
                after.cost_centres_applicable = on;
            }
            if gst.is_some() {
                after.gst = gst;
            }
            let mut tax_notes = Vec::new();
            match (existing.tax, tax) {
                // Ours has none: the file's type is set.
                (None, Some(from_file)) => after.tax = Some(from_file),
                // The importer has no rule that overwrites a type the user set (the file's type
                // is not "new data" for a ledger that has postings under its own), so ours is
                // kept and the difference named.
                (Some(ours), Some(theirs)) if ours != theirs => tax_notes.push(
                    "its type of tax in the file differs from the one set here; the one set here \
                     is kept"
                        .to_owned(),
                ),
                (Some(_) | None, _) => {}
            }
            let (party, mut notes) = crate::party_history::party_details(object, &m.extra)
                .map_err(|e| from_map(object, &e))?;
            if let Some(p) = party {
                let not_taken = existing
                    .party
                    .as_ref()
                    .and_then(|kept| crate::party_history::address_not_taken(kept, &p));
                tax_notes.extend(not_taken);
                after.party = Some(match &existing.party {
                    Some(held) => {
                        notes.extend(crate::kept_here::registration_note(held, &p));
                        crate::kept_here::party(held, p)
                    }
                    None => p,
                });
            }
            let ours = crate::prices::level_of(existing.party.as_ref());
            let (level, note) =
                crate::prices::keep_level(ours, crate::prices::party_level(&m.extra));
            tax_notes.extend(note);
            tax_notes.extend(crate::prices::set_level(level, &mut after.party));
            if after == *existing {
                return Ok(MasterPlan {
                    step: MasterStep::Ignore(
                        "a ledger of this name exists and the file changes nothing in it"
                            .to_owned(),
                    ),
                    dropped: tax_notes,
                });
            }
            Ok(MasterPlan {
                step: MasterStep::AlterLedger {
                    ledger: after,
                    combined: false,
                },
                dropped: {
                    let mut all = dropped(m, &LEDGER_CONSUMED);
                    all.append(&mut notes);
                    all.extend(gst_notes);
                    all.extend(tax_notes);
                    all
                },
            })
        }
    }
}

/// A voucher to post, with the masters it needs first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherPlan {
    /// The voucher, ready to post once the batches below exist.
    pub voucher: Voucher,
    /// Batches the voucher receives stock into that the company does not have yet; create them
    /// (with these ids) before the voucher.
    pub new_batches: Vec<Batch>,
    /// Stock items to mark as kept in batches before the batches are created.
    pub enable_batches: Vec<StockItemId>,
    /// The fields of the voucher that were not imported.
    pub dropped: Vec<String>,
}

/// A new voucher type (round s32): its behaviour is the base kind its `PARENT` names (or its own
/// name, for a base type), the rule of the live pull (`mapping`, Voucher types). Numbering is not
/// read: the type numbers by hand, so each voucher keeps the number the file gives it.
fn voucher_type_step(m: &ImportMaster, object: &str) -> Result<MasterPlan, Exception> {
    let base_name = m.parent.clone().unwrap_or_else(|| m.name.clone());
    let base = crate::mapping::base_kind(base_name.trim()).ok_or_else(|| {
        exception(
            object,
            format!(
                "it is made from the voucher type {base_name:?}, which is not one this build has"
            ),
        )
    })?;
    if m.name.trim().is_empty() {
        return Err(exception(object, "a voucher type needs a name"));
    }
    Ok(MasterPlan {
        step: MasterStep::CreateVoucherType(VoucherType {
            id: VoucherTypeId(0),
            name: m.name.trim().to_owned(),
            base,
            abbreviation: m.name.trim().to_owned(),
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
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        }),
        dropped: vec![
            "numbering settings are not imported; numbers from the file are kept as typed"
                .to_owned(),
        ],
    })
}

/// Voucher `v` as a voucher of `books` with id `id`, ready to post, and the fields of it that
/// were not imported.
///
/// # Errors
/// An [`Exception`] when the voucher cannot be imported: a voucher type, ledger, stock item,
/// godown or cost centre the company does not have, bills or cost centres that do not add up,
/// stock issued from a batch never received, a value that cannot be read.
#[allow(
    clippy::too_many_lines,
    reason = "builds the voucher field by field, in the order of the model"
)]
pub fn voucher_step(v: &TVoucher, books: &Books, id: VoucherId) -> Result<VoucherPlan, Exception> {
    let label = voucher_label(v);
    let masters = &books.masters;
    let vt = masters
        .voucher_types
        .values()
        .find(|t| t.name == v.voucher_type)
        .ok_or_else(|| {
            exception(
                &label,
                format!(
                    "the company has no voucher type '{}'; create it first",
                    v.voucher_type
                ),
            )
        })?;
    let party = v
        .party
        .as_deref()
        .or_else(|| marked_party(v))
        .map(|name| known_ledger(masters, &label, name))
        .transpose()?;
    let (mut ledger_lines, mut dropped) = lines(&label, v, masters)?;
    let first_batch = masters
        .batches
        .keys()
        .map(|b| b.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| exception(&label, "the batch ids have run out"))?;
    let ledger_of = |name: &str| {
        ledger_named(masters, name).ok_or_else(|| MapError::UnknownMaster {
            object: label.clone(),
            kind: "ledger",
            name: name.to_owned(),
        })
    };
    let stock = {
        let named = v.party.as_deref().or_else(|| marked_party(v));
        stock::voucher_stock(
            &label,
            v,
            (vt.base, named),
            masters,
            &ledger_of,
            first_batch,
        )
    }
    .map_err(|e| from_map(&label, &e))?;
    ledger_lines.extend(stock.ledger_lines);
    dropped.extend(stock.dropped);
    let status = status(&label, v)?;
    let invoice = node_flag(&label, &v.extra, "ISINVOICE")
        .map_err(|e| from_map(&label, &e))?
        .unwrap_or(false);
    let supply = crate::supply::read_supply(&v.extra);
    dropped.extend(supply.notes.iter().cloned());
    let mut extra = voucher_extra(v);
    supply.consume(&mut extra);
    crate::tracked::keep_numbers(&mut extra, &stock.credit_tracking);
    let number = match vt.numbering.method {
        // A Manual Override type takes a typed number, so the file's number is kept (round s38).
        NumberingMethod::Manual | NumberingMethod::AutomaticManualOverride => v.number.clone(),
        NumberingMethod::Automatic | NumberingMethod::MultiUserAuto | NumberingMethod::None => {
            if let Some(n) = &v.number {
                insert_unique(&mut extra, "VOUCHERNUMBER", n.clone());
            }
            None
        }
    };
    let has_stock = !stock.inventory.is_empty();
    let mode = match (invoice, has_stock) {
        (true, true) => VoucherMode::ItemInvoice,
        (true, false) => VoucherMode::AccountingInvoice,
        (false, _) => VoucherMode::AsVoucher,
    };
    let mut voucher = Voucher {
        id,
        type_id: vt.id,
        number: number.map(Into::into),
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
        tally: (tally_ref(v.guid.as_deref(), v.alter_id)).map(Box::new),
    };
    match customer_note::judge(masters, vt.base, &voucher) {
        NoteSide::NotCustomer => {}
        NoteSide::Customer => voucher.rare.customer_debit_note = true,
        NoteSide::Unsure(note) => dropped.push(note),
    }
    dropped.extend(kept_gstin_note(masters, vt.base, &voucher));
    crate::tracked::check_brought_back(masters, &books.vouchers, &voucher)
        .map_err(|e| from_map(&label, &e))?;
    Ok(VoucherPlan {
        voucher,
        new_batches: stock.new_batches,
        enable_batches: stock.enable_batches,
        dropped,
    })
}

/// The invoices among a file's `vouchers`, by position, that may bill goods a delivery or receipt
/// note of the file has moved already, and nothing in the file says whether they do, with the
/// reason each is refused (round s111, `crate::tracked`).
#[must_use]
pub fn untold_movements(vouchers: &[TVoucher], masters: &Masters) -> BTreeMap<usize, String> {
    let kinds: BTreeMap<&str, ledgerly_model::BaseVoucherKind> = masters
        .voucher_types
        .values()
        .map(|t| (t.name.as_str(), t.base))
        .collect();
    crate::tracked::untold(vouchers, &|name| kinds.get(name).copied())
}

/// Gives `after`, the file's voucher that overwrites `before`, what `before` holds here and no
/// file carries: a line's bank date and input credit mark, a bill's due date, a TDS or payroll
/// working and the like (round s110). Returns a note for each detail that has no line left.
///
/// # Errors
/// Why `before` cannot be overwritten: a detail rests on amounts that the file changes.
pub fn keep_what_the_file_lacks(
    masters: &Masters,
    before: &Voucher,
    after: &mut Voucher,
) -> Result<Vec<String>, String> {
    crate::kept_here::keep(masters, before, after)
}

/// The party of a voucher with no `PARTYLEDGERNAME`: the one ledger whose line says
/// `ISPARTYLEDGER` Yes ("To identify whether the ledger is a party ledger or not",
/// <https://help.tallysolutions.com/sample-xml/>, read 2026-12-25; the page's sales samples name
/// their party only so). Lines that mark two ledgers name none.
fn marked_party(v: &TVoucher) -> Option<&str> {
    let mut marked = v.ledger_entries.iter().filter(|e| {
        let mut fields = e.extra.iter();
        fields.any(|n| n.name == "ISPARTYLEDGER" && n.text.eq_ignore_ascii_case("Yes"))
    });
    let first = marked.next()?.ledger_name.as_str();
    marked.all(|e| e.ledger_name == first).then_some(first)
}

fn known_ledger(masters: &Masters, label: &str, name: &str) -> Result<LedgerId, Exception> {
    ledger_named(masters, name).ok_or_else(|| {
        exception(
            label,
            format!("the company has no ledger '{name}'; import the masters first"),
        )
    })
}

/// The voucher's ledger lines, and the line fields that are not imported.
fn lines(
    label: &str,
    v: &TVoucher,
    masters: &Masters,
) -> Result<(Vec<LedgerLine>, Vec<String>), Exception> {
    let mut dropped = Vec::new();
    let mut out = Vec::new();
    for entry in &v.ledger_entries {
        for node in entry.extra.iter().filter(|n| !stock::is_read_here(n)) {
            dropped.push(format!(
                "<{}> on the line for '{}' is not imported",
                node.name, entry.ledger_name
            ));
        }
        let ledger = known_ledger(masters, label, &entry.ledger_name)?;
        let amount = SignedAmount {
            amount: entry.amount,
            side: entry.side,
        };
        let bill_wise = masters
            .ledgers
            .get(&ledger)
            .is_some_and(|l| l.bill_wise.is_some());
        let bills = match (bill_wise, entry.bill_allocations.is_empty()) {
            (true, false) => bills(label, entry, &mut dropped)?,
            (true, true) => {
                dropped.push(format!(
                    "the line for '{}' has no bill allocations; its amount is recorded On Account",
                    entry.ledger_name
                ));
                vec![BillAllocation {
                    kind: BillRefKind::OnAccount,
                    name: String::new(),
                    due_date: None,
                    credit_days: None,
                    amount,
                }]
            }
            (false, true) => Vec::new(),
            (false, false) => {
                dropped.push(format!(
                    "the bill allocations on the line for '{}' are not imported: the ledger does \
                     not keep balances bill-by-bill",
                    entry.ledger_name
                ));
                Vec::new()
            }
        };
        out.push(LedgerLine {
            rare: ledgerly_model::LineRare::new(),
            ledger,
            amount,
            bills: bills.into(),
            cost: (stock::line_cost(label, entry, masters).map_err(|e| from_map(label, &e))?)
                .into(),
        });
    }
    Ok((out, dropped))
}

/// The status from the flags present; an absent flag is not set (see the module docs).
fn status(label: &str, v: &TVoucher) -> Result<VoucherStatus, Exception> {
    let flags = [
        ("ISCANCELLED", VoucherStatus::Cancelled),
        ("ISOPTIONAL", VoucherStatus::Optional),
        ("ISPOSTDATED", VoucherStatus::PostDated),
    ];
    let mut set = Vec::new();
    for (tag, status) in flags {
        if node_flag(label, &v.extra, tag)
            .map_err(|e| from_map(label, &e))?
            .unwrap_or(false)
        {
            set.push(status);
        }
    }
    match set.as_slice() {
        [] => Ok(VoucherStatus::Regular),
        [one] => Ok(*one),
        [..] => Err(exception(
            label,
            "it is flagged cancelled, optional or post-dated more than once",
        )),
    }
}

/// Bill allocations, as the live import maps them: they must total the line in the file's
/// convention (debit negative), and each one's side follows from its sign.
fn bills(
    label: &str,
    entry: &TLedgerEntry,
    dropped: &mut Vec<String>,
) -> Result<Vec<BillAllocation>, Exception> {
    if entry.bill_allocations.is_empty() {
        return Ok(Vec::new());
    }
    let money = |e: MoneyError| exception(label, format!("bills on '{}': {e}", entry.ledger_name));
    let line = match entry.side {
        DrCr::Dr => entry.amount.checked_neg().map_err(money)?,
        DrCr::Cr => entry.amount,
    };
    let mut total = Paise::ZERO;
    for bill in &entry.bill_allocations {
        total = total.checked_add(bill.amount).map_err(money)?;
    }
    if total != line {
        return Err(from_map(
            label,
            &MapError::BillSumMismatch {
                voucher: label.to_owned(),
                ledger: entry.ledger_name.clone(),
                allocated: total.get(),
                line: line.get(),
            },
        ));
    }
    let mut out = Vec::new();
    for bill in &entry.bill_allocations {
        for node in &bill.extra {
            dropped.push(format!(
                "<{}> on bill '{}' is not imported",
                node.name, bill.name
            ));
        }
        let kind = bill_kind(label, bill).map_err(|e| from_map(label, &e))?;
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
