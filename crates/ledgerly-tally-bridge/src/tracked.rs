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
//! 2026-12-25), and it is in the native voucher sample on
//! <https://help.tallysolutions.com/tally-prime-integration-using-json-1/> (read 2026-12-25), under the `BATCHALLOCATIONS.LIST` whose batch is Primary Batch "Incase batch is not
//! enabled but godown / tracking number is used" (<https://help.tallysolutions.com/sample-xml/>, read
//! 2026-12-25). Empty and `Not Applicable` are no number.
//!
//! - A line here has one number. A line whose allocations have several becomes one line for each, with
//!   its own allocations: their quantities and amounts are the export's, so nothing is divided.
//! - The bills pending list counts the item's own unit, so a tracked line in the alternate unit goes
//!   to the item's own when its rate is exact there.
//! - A number belongs to a party, so a voucher that names none is refused one.
//! - A debit note's number is its receipt note's: the goods went back with the rejection out, so the
//!   line moves none ([`ledgerly_stock::tracking`]).
//! - A credit note brings its goods back itself, and its lines have no number here. "You can record a
//!   Rejections In voucher against the Delivery Note", and "the stock quantity increases by the
//!   quantity entered in the Rejections In voucher" (the delivery note page and
//!   <https://help.tallysolutions.com/sales-return-tally/>, read 2026-12-25). So a credit note's
//!   numbers are kept with its other tags, and of a credit note and a rejection in of the same party,
//!   item and number the later one is not taken ([`brought_back_twice`]).
//! - A note and an invoice of one party and item with no tracking tag on either, not even Not
//!   Applicable, may be for the same goods or not, and nothing in the export says which. The invoice
//!   is named and not taken ([`untold`]).
//! - An invoice whose note is not there moves no stock, as one typed here does; it is named, since the
//!   goods are then missing from the stock until the note is entered ([`without_note`]).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, LedgerId, Paise, Qty, Rate, StockItemId, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, Masters, StockItem, Voucher, VoucherStatus,
};
use ledgerly_tally_xml::vouchers::{RawNode, TInventoryEntry, TVoucher, inventory_entry_of};

use crate::alt_unit::says_nothing;
use crate::mapping::{MapError, describe_voucher, insert_unique};
use crate::quantity::exact_div;
use crate::stock::{VoucherStock, clean, unsupported};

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
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::DebitNote => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

/// `line` in its item's own unit, when its rate is exact there.
pub(crate) fn in_own_unit(line: InventoryLine, item: Option<&StockItem>) -> InventoryLine {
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
            refs: ledgerly_model::LineRefs {
                billed: match line.refs.billed {
                    Some(b) => Some(Qty(b.0.checked_mul(per)?)),
                    None => None,
                },
                ..line.refs.clone()
            },
            ..line.clone()
        })
    });
    converted.unwrap_or(line)
}

/// `line`, read from `entry` of a voucher of `kind`, with its tracking number; one line for each
/// number when its allocations have several (see the module docs). `party_named` says whether the
/// voucher has a party.
///
/// # Errors
/// [`MapError::Unsupported`] for a number on a voucher that takes none here, and
/// [`MapError::Money`] on overflow.
pub(crate) fn with_numbers(
    label: &str,
    (kind, party_named): (BaseVoucherKind, bool),
    entry: &TInventoryEntry,
    line: InventoryLine,
    m: &Masters,
    out: &mut VoucherStock,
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
    if kind == BaseVoucherKind::CreditNote {
        let mine: BTreeSet<String> = numbers.iter().flatten().cloned().collect();
        for number in mine {
            out.dropped.push(format!(
                "tracking number '{number}' of stock item '{}' is not set on its line: the credit \
                 note brings the goods back itself",
                entry.stock_item
            ));
            if !out.credit_tracking.contains(&number) {
                out.credit_tracking.push(number);
            }
        }
        return Ok(vec![line]);
    }
    if !party_named {
        return Err(unsupported(
            format!("{label}: '{}' has tracking number {any}", entry.stock_item),
            "the voucher names no party the number belongs to",
        ));
    }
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
        out.dropped.push(format!(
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
pub(crate) fn note_of(kind: BaseVoucherKind) -> Option<(BaseVoucherKind, &'static str)> {
    if kind == BaseVoucherKind::Sales {
        Some((BaseVoucherKind::DeliveryNote, "delivery note"))
    } else if kind == BaseVoucherKind::Purchase {
        Some((BaseVoucherKind::ReceiptNote, "receipt note"))
    } else {
        None
    }
}

pub(crate) fn counts(v: &Voucher) -> bool {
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

/// The kind of voucher that may have moved the goods of an invoice or note of `kind`, and its name.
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
            let mut fields = e
                .batches
                .iter()
                .flat_map(|b| b.extra.iter())
                .chain(&e.extra);
            !fields.any(|n| n.name == TAG)
        })
        .map(|e| clean(&e.stock_item).to_lowercase())
        .collect()
}

/// The invoices among `vouchers`, by position, that may bill goods a note among them has moved
/// already, with the reason each is not taken: both name the same party and item, and neither has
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
        } else if matches!(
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

/// Keeps a credit note's tracking numbers with its other tags, numbered when there are several.
pub(crate) fn keep_numbers(extra: &mut BTreeMap<String, String>, numbers: &[String]) {
    for number in numbers {
        insert_unique(extra, TAG, number.clone());
    }
}

/// Whether `key` is a tag [`keep_numbers`] writes.
pub(crate) fn is_kept_number(key: &str) -> bool {
    key.split('#').next() == Some(TAG)
}

/// Goods brought back under a tracking number: the party, the number and the item.
type Goods = (Option<LedgerId>, String, StockItemId);

/// The goods `v` brings back under a tracking number, when it is a credit note (`true`) or a
/// rejection in (`false`) that moves stock.
fn brought_back(masters: &Masters, v: &Voucher) -> Option<(bool, Vec<Goods>)> {
    let base = masters.voucher_types.get(&v.type_id).map(|t| t.base);
    let credit_note = base == Some(BaseVoucherKind::CreditNote);
    if !counts(v) || !(credit_note || base == Some(BaseVoucherKind::RejectionIn)) {
        return None;
    }
    let mut goods = Vec::new();
    for line in &v.inventory_lines {
        if credit_note {
            let kept = v.rare.extra.iter().filter(|(k, _)| is_kept_number(k));
            goods.extend(kept.map(|(_, number)| (v.party, number.clone(), line.item)));
        } else if let Some(number) = &line.refs.tracking {
            goods.push((v.party, number.clone(), line.item));
        }
    }
    (!goods.is_empty()).then_some((credit_note, goods))
}

/// Whether `before`, the voucher in the books, moves goods that `after`, the same voucher as read
/// now, does not: its tracking number was not read when it was imported.
pub(crate) fn moved_unnumbered(masters: &Masters, before: &Voucher, after: &Voucher) -> bool {
    let Some(base) = masters.voucher_types.get(&after.type_id).map(|t| t.base) else {
        return false;
    };
    let rests = |v: &Voucher| v.inventory_lines.iter().any(|l| !l.moves_stock(base));
    rests(after) && !rests(before) && !before.inventory_lines.is_empty()
}

fn twice(masters: &Masters, other: &Voucher, number: &str) -> String {
    format!(
        "it brings back goods under tracking number '{number}' that {} brings back already, so they \
         would be counted twice",
        describe_voucher(masters, other)
    )
}

/// Refuses `v` when a voucher of `books`, other than the one it replaces, already brings its goods
/// back.
pub(crate) fn check_brought_back(
    masters: &Masters,
    books: &SharedMap<VoucherId, Voucher>,
    v: &Voucher,
) -> Result<(), MapError> {
    let Some((credit_note, goods)) = brought_back(masters, v) else {
        return Ok(());
    };
    for other in books.values().filter(|o| o.id != v.id) {
        if let Some((kind, theirs)) = brought_back(masters, other)
            && kind != credit_note
            && let Some((_, number, _)) = goods.iter().find(|g| theirs.contains(g))
        {
            return Err(MapError::Unsupported {
                what: describe_voucher(masters, v),
                reason: twice(masters, other, number),
            });
        }
    }
    Ok(())
}

/// The vouchers not to take because a credit note and a rejection in bring the same goods back:
/// of the two the later one, by date and then as entered, or the one the import brought (`may`)
/// when the later one is the company's own.
pub(crate) fn brought_back_twice(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
    may: impl Fn(VoucherId) -> bool,
) -> BTreeMap<VoucherId, String> {
    let mut all: Vec<(Date, VoucherId, &Voucher, bool, Vec<Goods>)> = vouchers
        .values()
        .filter_map(|v| {
            brought_back(masters, v).map(|(credit, goods)| (v.date, v.id, v, credit, goods))
        })
        .collect();
    all.sort_by_key(|(date, id, ..)| (*date, *id));
    let mut out: BTreeMap<VoucherId, String> = BTreeMap::new();
    let mut credited: BTreeMap<Goods, &Voucher> = BTreeMap::new();
    let mut rejected: BTreeMap<Goods, &Voucher> = BTreeMap::new();
    for (_, id, v, credit, goods) in all {
        let others = if credit { &rejected } else { &credited };
        let clash = goods.iter().find_map(|g| {
            let other = others.get(g).filter(|o| !out.contains_key(&o.id))?;
            Some((g.1.clone(), *other))
        });
        if let Some((number, other)) = clash {
            if may(id) {
                out.insert(id, twice(masters, other, &number));
                continue;
            }
            if may(other.id) {
                out.insert(other.id, twice(masters, v, &number));
            }
        }
        let mine = if credit { &mut credited } else { &mut rejected };
        for g in goods {
            mine.insert(g, v);
        }
    }
    out
}
