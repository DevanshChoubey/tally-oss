//! Tracking numbers of notes, rejections and invoices in an export or a file (round s111).
//!
//! A delivery or receipt note moves the stock, and the invoice with the same tracking number moves
//! none (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29; the rules of
//! [`ledgerly_stock::tracking`]). An import that left the number out made both move it, so the same
//! goods left or arrived twice.
//!
//! The number is `TRACKINGNUMBER` of a batch allocation: the import sheet's "Item Allocations -
//! Tracking No.", alias "Tracking Number"
//! (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//! 2026-12-25), under the `BATCHALLOCATIONS.LIST` whose batch is Primary Batch "Incase batch is not
//! enabled but godown / tracking number is used" (<https://help.tallysolutions.com/sample-xml/>, read
//! 2026-12-25). Empty and `Not Applicable` are no number.
//!
//! - A line here has one number. A line whose allocations have several becomes one line for each, with
//!   its own allocations: their quantities and amounts are the export's, so nothing is divided.
//! - The bills pending list counts the item's own unit, so a tracked line in the alternate unit goes
//!   to the item's own when its rate is exact there.
//! - A credit note takes no tracking number here, and it and its rejection in would both bring the
//!   goods back, so one with a number is refused.
//! - An invoice whose note is not there moves no stock, as one typed here does; it is named, since the
//!   goods are then missing from the stock until the note is entered ([`without_note`]).

use ledgerly_core::{Decimal, Paise, Qty, Rate, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, Masters, StockItem, Voucher, VoucherStatus,
};
use ledgerly_tally_xml::vouchers::{RawNode, TInventoryEntry};

use crate::alt_unit::says_nothing;
use crate::mapping::{MapError, describe_voucher};
use crate::quantity::exact_div;
use crate::stock::{clean, unsupported};

/// The tracking number of a batch allocation or a line.
pub(crate) const TAG: &str = "TRACKINGNUMBER";

fn number_in(nodes: &[RawNode]) -> Option<String> {
    nodes
        .iter()
        .find(|n| n.name == TAG && !says_nothing(&n.text))
        .map(|n| clean(&n.text))
}

/// Whether a voucher of `kind` has tracking numbers on its lines here.
fn takes_numbers(kind: BaseVoucherKind) -> bool {
    match kind {
        BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

/// `line` in its item's own unit, when its rate is exact there.
fn in_own_unit(line: InventoryLine, item: Option<&StockItem>) -> InventoryLine {
    let converted = item.filter(|i| i.unit != line.unit).and_then(|i| {
        let per = i.alt_unit.filter(|a| a.unit == line.unit)?.base_per_alt;
        let godowns = line
            .godowns
            .iter()
            .map(|g| {
                Some(GodownAllocation {
                    qty: Qty(g.qty.0.checked_mul(per)?),
                    ..*g
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(InventoryLine {
            unit: i.unit,
            qty: Qty(line.qty.0.checked_mul(per)?),
            rate: Rate(exact_div(line.rate.0, per)?),
            godowns,
            ..line.clone()
        })
    });
    converted.unwrap_or(line)
}

/// `line`, read from `entry` of a voucher of `kind`, with its tracking number; one line for each
/// number when its allocations have several (see the module docs).
///
/// # Errors
/// [`MapError::Unsupported`] for a number on a voucher that takes none here, and
/// [`MapError::Money`] on overflow.
pub(crate) fn with_numbers(
    label: &str,
    kind: BaseVoucherKind,
    entry: &TInventoryEntry,
    line: InventoryLine,
    m: &Masters,
    dropped: &mut Vec<String>,
) -> Result<Vec<InventoryLine>, MapError> {
    let of_line = number_in(&entry.extra);
    let numbers: Vec<Option<String>> = if entry.batches.is_empty() {
        vec![of_line]
    } else {
        entry
            .batches
            .iter()
            .map(|b| number_in(&b.extra).or_else(|| of_line.clone()))
            .collect()
    };
    let Some(any) = numbers.iter().flatten().next() else {
        return Ok(vec![line]);
    };
    if !takes_numbers(kind) {
        return Err(unsupported(
            format!("{label}: '{}' has tracking number {any}", entry.stock_item),
            "the goods move with the note or rejection of that number, and this kind of voucher \
             takes no tracking number here, so importing it would move them a second time",
        ));
    }
    let item = m.stock_items.get(&line.item);
    let line = in_own_unit(line, item);
    let mut groups: Vec<(Option<String>, Vec<GodownAllocation>)> = Vec::new();
    for (number, place) in numbers.into_iter().zip(&line.godowns) {
        match groups.iter_mut().find(|(n, _)| *n == number) {
            Some((_, places)) => places.push(*place),
            None => groups.push((number, vec![*place])),
        }
    }
    if groups.len() > 1 && !line.refs.cost.is_empty() {
        dropped.push(format!(
            "the cost centres of '{}' are kept on its ledger line only: the item is on several \
             lines here, one for each tracking number",
            entry.stock_item
        ));
    }
    let several = groups.len() > 1;
    groups
        .into_iter()
        .map(|(number, godowns)| {
            let mut one = line.clone();
            if several {
                one.refs.cost = Vec::new().into();
                one.qty = Qty(godowns.iter().map(|g| g.qty.0).sum::<Decimal>());
                one.amount = godowns
                    .iter()
                    .try_fold(Paise::ZERO, |t, g| t.checked_add(g.amount))
                    .map_err(|source| MapError::Money {
                        context: label.to_owned(),
                        source,
                    })?;
            }
            one.refs.tracking = number;
            one.godowns = godowns;
            Ok(one)
        })
        .collect()
}

/// The kind of note a voucher of `kind` is an invoice against, and its name; `None` for any other.
fn note_of(kind: BaseVoucherKind) -> Option<(BaseVoucherKind, &'static str)> {
    if kind == BaseVoucherKind::Sales {
        Some((BaseVoucherKind::DeliveryNote, "delivery note"))
    } else if kind == BaseVoucherKind::Purchase {
        Some((BaseVoucherKind::ReceiptNote, "receipt note"))
    } else {
        None
    }
}

fn counts(v: &Voucher) -> bool {
    matches!(v.status, VoucherStatus::Regular | VoucherStatus::PostDated)
}

/// The invoices among `vouchers` that `wanted` picks with a tracking number no note of the same
/// party and item has: each with what to say. They move no stock.
pub fn without_note(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
    wanted: impl Fn(&Voucher) -> bool,
) -> Vec<(String, String)> {
    let kind = |v: &Voucher| masters.voucher_types.get(&v.type_id).map(|t| t.base);
    let mut noted = std::collections::BTreeSet::new();
    for v in vouchers.values().filter(|v| counts(v)) {
        let Some(k) = kind(v) else { continue };
        for l in &v.inventory_lines {
            if let Some(n) = l.refs.tracking.as_deref()
                && let BaseVoucherKind::DeliveryNote | BaseVoucherKind::ReceiptNote = k
            {
                noted.insert((k == BaseVoucherKind::DeliveryNote, v.party, l.item, n));
            }
        }
    }
    let mut out = Vec::new();
    for v in vouchers.values().filter(|v| counts(v) && wanted(v)) {
        let Some((note, name)) = kind(v).and_then(note_of) else {
            continue;
        };
        let sales = note == BaseVoucherKind::DeliveryNote;
        for l in &v.inventory_lines {
            let Some(n) = l.refs.tracking.as_deref() else {
                continue;
            };
            if noted.contains(&(sales, v.party, l.item, n)) {
                continue;
            }
            out.push((
                describe_voucher(masters, v),
                format!(
                    "'{}' has tracking number {n}, and no {name} of this party has the item under \
                     it. The invoice moves no stock: the goods move with the {name}, so enter or \
                     import it if they have moved",
                    masters.item_name(l.item)
                ),
            ));
        }
    }
    out
}
