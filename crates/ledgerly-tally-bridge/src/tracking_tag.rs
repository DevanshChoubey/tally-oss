//! The tracking number of an imported stock line (round s111).
//!
//! An invoice with the tracking number of a delivery or receipt note is the bill for goods the note
//! has moved already (<https://help.tallysolutions.com/delivery-note/> and
//! <https://help.tallysolutions.com/receipt-note/>, read 2026-11-29;
//! [`ledgerly_stock::tracking`]), so such an invoice moves no stock here
//! (`InventoryLine::moves_stock`). The sample file's table of tags says that a line without a batch
//! has Primary Batch when a "tracking number is used"
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25), so the number is with the
//! batch allocation.
//!
//! **Pending observation:** no page read shows the tag of the number. [`TRACKING_TAG`] is assumed,
//! and so is its value `Not Applicable` for a line without one. Were the tag another one, the
//! import would see no number, and a note and its invoice would both move the goods. So an import
//! that holds a note and an invoice of the same party for the same item, neither with the tag, is
//! refused by [`untold`]: nothing in it says whether the goods moved once or twice.
//!
//! A credit or debit note against a tracked rejection is refused: the rejection moved the goods,
//! and here a credit or debit note's line always moves stock.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_model::BaseVoucherKind;
use ledgerly_tally_xml::vouchers::{RawNode, TInventoryEntry, TVoucher, inventory_entry_of};

use crate::stock::clean;

/// The assumed tag of a tracking number.
pub(crate) const TRACKING_TAG: &str = "TRACKINGNUMBER";

/// The assumed value of a line without a tracking number.
const NO_TRACKING: &str = "Not Applicable";

/// The tracking number written in `nodes`: `None` with no tag, an empty one or Not Applicable.
fn number_in(nodes: &[RawNode]) -> Option<String> {
    nodes
        .iter()
        .filter(|n| n.name == TRACKING_TAG)
        .map(|n| clean(&n.text))
        .find(|t| !t.is_empty() && !t.eq_ignore_ascii_case(NO_TRACKING))
}

/// The tracking number of `entry`, a stock line of `v`, a voucher of `kind`.
///
/// # Errors
/// Why the line is refused: its allocations do not all have one number, its voucher names no
/// party, or it is a credit or debit note's.
pub(crate) fn read(
    kind: BaseVoucherKind,
    v: &TVoucher,
    entry: &TInventoryEntry,
) -> Result<Option<String>, String> {
    let of_line = number_in(&entry.extra);
    let mut numbers: BTreeSet<Option<String>> = entry
        .batches
        .iter()
        .map(|b| number_in(&b.extra).or_else(|| of_line.clone()))
        .collect();
    if numbers.is_empty() {
        numbers.insert(of_line);
    }
    let mut each = numbers.into_iter();
    let (first, more) = (each.next().flatten(), each.next());
    if let Some(other) = more {
        let name = |n: &Option<String>| n.clone().unwrap_or_else(|| "none".to_owned());
        return Err(format!(
            "its allocations have different tracking numbers ({}, {}), and a line has one here",
            name(&first),
            name(&other)
        ));
    }
    let Some(number) = first else {
        return Ok(None);
    };
    let rejection = match kind {
        BaseVoucherKind::DebitNote => Some("Rejections Out"),
        BaseVoucherKind::CreditNote => Some("Rejections In"),
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    };
    if let Some(rejection) = rejection {
        return Err(format!(
            "its goods are tracked with a {rejection} (tracking number {number}), and both would \
             move them"
        ));
    }
    if v.party.as_deref().is_none_or(|p| p.trim().is_empty()) {
        return Err(format!(
            "it has tracking number {number}, and the voucher names no party the number belongs to"
        ));
    }
    Ok(Some(number))
}

/// The kind of voucher whose goods an invoice or a note of `kind` may be for.
fn moved_by(kind: BaseVoucherKind) -> Option<(BaseVoucherKind, &'static str)> {
    match kind {
        BaseVoucherKind::Sales => Some((BaseVoucherKind::DeliveryNote, "Delivery Note")),
        BaseVoucherKind::Purchase => Some((BaseVoucherKind::ReceiptNote, "Receipt Note")),
        BaseVoucherKind::CreditNote => Some((BaseVoucherKind::RejectionIn, "Rejections In")),
        BaseVoucherKind::DebitNote => Some((BaseVoucherKind::RejectionOut, "Rejections Out")),
        BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

/// The items of `v`'s stock lines that have no tracking tag at all, not even Not Applicable. A
/// line that cannot be read is left to the import itself, which refuses it.
fn silent_items(v: &TVoucher) -> BTreeSet<String> {
    let nested: Vec<TInventoryEntry> = v
        .ledger_entries
        .iter()
        .flat_map(|e| e.extra.iter())
        .filter(|n| n.name == "INVENTORYALLOCATIONS.LIST")
        .filter_map(|n| inventory_entry_of(n).ok())
        .collect();
    v.inventory_entries
        .iter()
        .chain(&nested)
        .filter(|e| {
            !e.batches
                .iter()
                .flat_map(|b| b.extra.iter())
                .chain(&e.extra)
                .any(|n| n.name == TRACKING_TAG)
        })
        .map(|e| clean(&e.stock_item).to_lowercase())
        .collect()
}

/// The invoices among `vouchers`, by position, that may bill goods a note among them has moved
/// already, with the reason each is refused: both name the same party and item, and neither has
/// the tracking tag (see the module docs). `kind_of` gives the kind of a voucher type by name.
pub(crate) fn untold(
    vouchers: &[TVoucher],
    kind_of: &dyn Fn(&str) -> Option<BaseVoucherKind>,
) -> BTreeMap<usize, String> {
    let party = |v: &TVoucher| v.party.as_deref().map(|p| clean(p).to_lowercase());
    let counts = |v: &TVoucher| {
        !v.extra.iter().any(|n| {
            (n.name == "ISCANCELLED" || n.name == "ISOPTIONAL")
                && n.text.trim().eq_ignore_ascii_case("Yes")
        })
    };
    let mut noted: BTreeMap<_, String> = BTreeMap::new();
    let mut bills = Vec::new();
    for (at, v) in vouchers.iter().enumerate().filter(|(_, v)| counts(v)) {
        let Some(kind) = kind_of(&v.voucher_type) else {
            continue;
        };
        if let Some(by) = moved_by(kind) {
            bills.push((at, v, by));
            continue;
        }
        if matches!(
            kind,
            BaseVoucherKind::DeliveryNote
                | BaseVoucherKind::ReceiptNote
                | BaseVoucherKind::RejectionIn
                | BaseVoucherKind::RejectionOut
        ) {
            for item in silent_items(v) {
                noted.entry((kind, party(v), item)).or_insert_with(|| {
                    v.number.clone().unwrap_or_else(|| "(no number)".to_owned())
                });
            }
        }
    }
    let mut out = BTreeMap::new();
    if noted.is_empty() {
        return out;
    }
    for (at, v, (kind, name)) in bills {
        let found = silent_items(v).into_iter().find_map(|item| {
            let number = noted.get(&(kind, party(v), item.clone()))?;
            Some((item, number.clone()))
        });
        if let Some((item, number)) = found {
            out.insert(
                at,
                format!(
                    "{name} {number} of the same party moves '{item}' too, and the export has no \
                     tracking number on either, not even Not Applicable, so whether the goods \
                     moved once or twice is not known"
                ),
            );
        }
    }
    out
}
