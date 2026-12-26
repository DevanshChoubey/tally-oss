//! Whether an export has the same goods for the same money as the voucher held here, and differs
//! only in the tracking numbers it gives them (round s111).
//!
//! Pulls before round s111 did not read `TRACKINGNUMBER` (`crate::tracked`). Books pulled then hold
//! a note and its invoice without the number, so both move the goods. A pull again reads it: that is
//! a fuller reading of the same voucher, not a change of it.

use std::collections::BTreeMap;

use ledgerly_core::{BatchId, Decimal, GodownId, LedgerId, Paise, StockItemId, UnitId, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{ForexTarget, InventoryLine, Masters, Voucher};

use crate::tracked::{counts, in_own_unit, note_of};

/// What lines that can be added up have in common: item, unit, ledger, rate and discount.
type Key = (
    StockItemId,
    UnitId,
    Option<LedgerId>,
    Decimal,
    Option<Decimal>,
);

/// A quantity and its amount.
type Part = (Decimal, Paise);

/// The lines of one [`Key`], in all and by godown and batch, and the quantity they bill.
#[derive(Default, PartialEq)]
struct Goods {
    all: Part,
    billed: Decimal,
    places: BTreeMap<(GodownId, Option<BatchId>), Part>,
}

fn add(to: &mut Part, qty: Decimal, amount: Paise) -> Option<()> {
    to.0 = to.0.checked_add(qty)?;
    to.1 = to.1.checked_add(amount).ok()?;
    Some(())
}

/// The goods of `lines`; `None` when a sum is too large.
fn goods(m: &Masters, lines: &[InventoryLine]) -> Option<BTreeMap<Key, Goods>> {
    let mut out: BTreeMap<Key, Goods> = BTreeMap::new();
    for line in lines {
        let line = in_own_unit(line.clone(), m.stock_items.get(&line.item));
        let key = (
            line.item,
            line.unit,
            line.ledger,
            line.rate.0.normalize(),
            line.discount_percent.map(|d| d.0.normalize()),
        );
        let at = out.entry(key).or_default();
        add(&mut at.all, line.qty.0, line.amount)?;
        at.billed = at.billed.checked_add(line.billed_qty().0)?;
        for g in &line.godowns {
            let place = at.places.entry((g.godown, g.batch)).or_default();
            add(place, g.qty.0, g.amount)?;
        }
    }
    Some(out)
}

/// Whether `a` and `b` hold the same goods for the same money, however tracking numbers split them
/// into lines. What else the lines refer to (an order, cost centres) is not compared.
pub(crate) fn same_goods(m: &Masters, a: &[InventoryLine], b: &[InventoryLine]) -> bool {
    a == b || goods(m, a).is_some_and(|held| goods(m, b) == Some(held))
}

/// Whether each line of `a` is the same goods as the line of `b` at its position.
fn line_by_line(m: &Masters, a: &[InventoryLine], b: &[InventoryLine]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| same_goods(m, std::slice::from_ref(x), std::slice::from_ref(y)))
}

/// Whether the foreign currency amounts of `before`, which are kept by the position of their line,
/// are still on the same lines in `after`.
pub(crate) fn forex_stays(m: &Masters, before: &Voucher, after: &Voucher) -> bool {
    let by_item = before
        .rare
        .forex
        .iter()
        .any(|f| matches!(f.target, ForexTarget::Item(_)));
    let (a, b) = (&before.inventory_lines, &after.inventory_lines);
    before.ledger_lines == after.ledger_lines
        && (line_by_line(m, a, b) || (!by_item && same_goods(m, a, b)))
}

/// Whether `after` gives tracking numbers to the goods of `before`, which has none, and changes
/// nothing else of its lines.
pub(crate) fn only_numbered(m: &Masters, before: &Voucher, after: &Voucher) -> bool {
    let none = |v: &Voucher| v.inventory_lines.iter().all(|l| l.refs.tracking.is_none());
    none(before) && !none(after) && same_goods(m, &before.inventory_lines, &after.inventory_lines)
}

/// What to say of the stock when a voucher that was [`only_numbered`] keeps no number. `after` is
/// the export's, among `export`, all its vouchers.
pub(crate) fn unnumbered_note(
    m: &Masters,
    after: &Voucher,
    export: &SharedMap<VoucherId, Voucher>,
) -> String {
    let base = |v: &Voucher| m.voucher_types.get(&v.type_id).map(|t| t.base);
    let mut numbers: Vec<&str> = after
        .inventory_lines
        .iter()
        .filter_map(|l| l.refs.tracking.as_deref())
        .collect();
    numbers.dedup();
    let named = numbers.join(", ");
    let Some((note, name)) = base(after).and_then(note_of) else {
        return format!(
            "Its tracking number {named} is not kept either: while its invoice has none here, the \
             goods are counted twice in the stock"
        );
    };
    let same_line = |n: &InventoryLine| {
        after.inventory_lines.iter().any(|l| {
            l.refs.tracking.is_some() && l.refs.tracking == n.refs.tracking && l.item == n.item
        })
    };
    let noted = export
        .values()
        .filter(|v| counts(v) && base(v) == Some(note) && v.party == after.party)
        .flat_map(|v| v.inventory_lines.iter())
        .any(same_line);
    if noted {
        format!(
            "Its stock still moves here, and the {name} of its tracking number {named} moves the \
             same goods, so they are counted twice in the stock until then"
        )
    } else {
        format!(
            "Its tracking number {named} is not kept, so its stock still moves here, and again \
             with the {name} of that number, until then"
        )
    }
}
