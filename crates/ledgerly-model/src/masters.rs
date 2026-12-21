use std::collections::BTreeMap;

use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, CurrencyId, GodownId, GroupId, LedgerId, StockGroupId,
    StockItemId, UnitId, VoucherTypeId,
};
use serde::{Deserialize, Serialize};

use crate::credit_terms::CreditTerms;
use crate::currency::{Currency, LedgerCurrency};
use crate::group::{Group, ReservedGroup};
use crate::inventory::{Batch, CostCategory, CostCentre, Godown, StockGroup, StockItem, Unit};
use crate::ledger::Ledger;
use crate::opening_bills::OpeningBills;
use crate::voucher_class::VoucherClasses;
use crate::voucher_type::VoucherType;

/// All masters of a company.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Masters {
    /// Groups.
    pub groups: BTreeMap<GroupId, Group>,
    /// Ledgers.
    pub ledgers: BTreeMap<LedgerId, Ledger>,
    /// Voucher types.
    pub voucher_types: BTreeMap<VoucherTypeId, VoucherType>,
    /// Units.
    pub units: BTreeMap<UnitId, Unit>,
    /// Stock groups.
    pub stock_groups: BTreeMap<StockGroupId, StockGroup>,
    /// Stock items.
    pub stock_items: BTreeMap<StockItemId, StockItem>,
    /// Godowns.
    pub godowns: BTreeMap<GodownId, Godown>,
    /// Batches.
    pub batches: BTreeMap<BatchId, Batch>,
    /// Cost categories.
    pub cost_categories: BTreeMap<CostCategoryId, CostCategory>,
    /// Cost centres.
    pub cost_centres: BTreeMap<CostCentreId, CostCentre>,
    /// Foreign currencies (round s26). Left out of the stored form while empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub currencies: BTreeMap<CurrencyId, Currency>,
    /// The ledgers kept in a foreign currency (round s26). Left out of the stored form while
    /// empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ledger_currencies: BTreeMap<LedgerId, LedgerCurrency>,
    /// The bills that bill-wise ledgers' opening balances are made of (round s26). Left out of
    /// the stored form while empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub opening_bills: BTreeMap<LedgerId, OpeningBills>,
    /// The voucher classes of each voucher type that has any, by voucher type (round s26).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub voucher_classes: BTreeMap<VoucherTypeId, VoucherClasses>,
    /// The credit terms of the party ledgers that have any, by ledger (round s110). Left out of
    /// the stored form while empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub credit_terms: BTreeMap<LedgerId, CreditTerms>,
}

impl Masters {
    /// Whether `group` is the Stock-in-Hand group or sits under it (`None`, Primary, is not).
    #[must_use]
    pub fn under_stock_in_hand(&self, group: Option<GroupId>) -> bool {
        let mut current = group;
        // The hop bound stops a cyclic chart.
        for _ in 0..=self.groups.len() {
            let Some(id) = current else {
                return false;
            };
            let Some(g) = self.groups.get(&id) else {
                return false;
            };
            if g.reserved == Some(ReservedGroup::StockInHand) {
                return true;
            }
            current = g.parent;
        }
        false
    }
}

/// A full copy of one master, as stored in audit events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::large_enum_variant,
    reason = "a snapshot lives only while its event is committed or replayed; the books hold the \
              masters themselves, so the size of the ledger variant costs nothing there"
)]
pub enum MasterSnapshot {
    /// A group.
    Group(Group),
    /// A ledger.
    Ledger(Ledger),
    /// A voucher type.
    VoucherType(VoucherType),
    /// A unit.
    Unit(Unit),
    /// A stock group.
    StockGroup(StockGroup),
    /// A stock item.
    StockItem(StockItem),
    /// A godown.
    Godown(Godown),
    /// A batch.
    Batch(Batch),
    /// A cost category.
    CostCategory(CostCategory),
    /// A cost centre.
    CostCentre(CostCentre),
    /// A foreign currency, with its rates of exchange (round s26).
    Currency(Currency),
    /// The currency a ledger is kept in, with its opening balance in it (round s26).
    LedgerCurrency(LedgerCurrency),
    /// The bills a ledger's opening balance is made of (round s26).
    OpeningBills(OpeningBills),
    /// The voucher classes of a voucher type (round s26).
    VoucherClasses(VoucherClasses),
    /// The credit terms of a party ledger (round s110).
    CreditTerms(CreditTerms),
}
