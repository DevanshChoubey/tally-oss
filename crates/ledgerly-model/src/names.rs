//! The names a message calls masters and vouchers by (round s110): what the user gave them, and
//! never the program's own ids alone. A master that is gone is called by its number.

use ledgerly_core::{BatchId, GodownId, StockItemId, UnitId, VoucherTypeId};

use crate::masters::Masters;
use crate::voucher::Voucher;

impl Masters {
    /// The stock item's name.
    #[must_use]
    pub fn item_name(&self, id: StockItemId) -> String {
        self.stock_items
            .get(&id)
            .map_or_else(|| format!("stock item no. {}", id.0), |i| i.name.clone())
    }

    /// The unit's symbol.
    #[must_use]
    pub fn unit_name(&self, id: UnitId) -> String {
        self.units
            .get(&id)
            .map_or_else(|| format!("unit no. {}", id.0), |u| u.symbol.clone())
    }

    /// The godown's name.
    #[must_use]
    pub fn godown_name(&self, id: GodownId) -> String {
        self.godowns
            .get(&id)
            .map_or_else(|| format!("godown no. {}", id.0), |g| g.name.clone())
    }

    /// The batch's name.
    #[must_use]
    pub fn batch_name(&self, id: BatchId) -> String {
        self.batches
            .get(&id)
            .map_or_else(|| format!("batch no. {}", id.0), |b| b.name.clone())
    }

    /// The voucher type's name.
    #[must_use]
    pub fn voucher_type_name(&self, id: VoucherTypeId) -> String {
        self.voucher_types
            .get(&id)
            .map_or_else(|| format!("voucher type no. {}", id.0), |t| t.name.clone())
    }

    /// The voucher as its type and number: "Delivery Note 12"; "Delivery Note of 2026-06-01" when
    /// it has no number yet.
    #[must_use]
    pub fn voucher_name(&self, v: &Voucher) -> String {
        let kind = self.voucher_type_name(v.type_id);
        match v.number.as_deref() {
            Some(number) => format!("{kind} {number}"),
            None => format!("{kind} of {}", v.date),
        }
    }
}
