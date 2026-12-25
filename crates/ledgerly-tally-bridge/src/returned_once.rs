//! Goods a customer returns come back once (round s111).
//!
//! A Rejections In against a delivery note takes the note's tracking number, and "the stock
//! quantity increases by the quantity entered" (<https://help.tallysolutions.com/sales-return-tally/>
//! and <https://help.tallysolutions.com/delivery-note/>, read 2026-12-25). A credit note brings goods
//! back too, and the books have no link that would keep it from doing so: a tracking number is not
//! on its lines (`ledgerly_stock::tracking`). So one that carries the number of a rejection of the
//! same party and item is refused, and so is a rejection that comes after such a credit note. The
//! number of a credit note that is imported is kept with its other tags, to know it by.

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, StockItemId, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{BaseVoucherKind, Masters, Voucher, VoucherStatus};

use crate::mapping::{MapError, describe_voucher, insert_unique};

/// The tag a credit note's tracking numbers are kept under, numbered when there are several.
const TAG: &str = "TRACKINGNUMBER";

type Goods = (Option<LedgerId>, String, StockItemId);

/// Keeps a credit note's tracking numbers with its other tags.
pub(crate) fn keep_numbers(extra: &mut BTreeMap<String, String>, numbers: &[String]) {
    for number in numbers {
        insert_unique(extra, TAG, number.clone());
    }
}

/// Whether `key` is a tag [`keep_numbers`] writes.
pub(crate) fn is_kept_number(key: &str) -> bool {
    key.split('#').next() == Some(TAG)
}

/// The goods `v` brings back under a tracking number, when it is a credit note (`true`) or a
/// rejection in (`false`) that moves stock.
fn brought_back(masters: &Masters, v: &Voucher) -> Option<(bool, Vec<Goods>)> {
    let live = match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    let base = masters.voucher_types.get(&v.type_id).map(|t| t.base);
    let credit_note = base == Some(BaseVoucherKind::CreditNote);
    if !live || !(credit_note || base == Some(BaseVoucherKind::RejectionIn)) {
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
    Some((credit_note, goods))
}

fn refusal(masters: &Masters, v: &Voucher, other: &Voucher, number: &str) -> MapError {
    MapError::Unsupported {
        what: describe_voucher(masters, v),
        reason: format!(
            "it brings back goods under tracking number '{number}' that {} brings back already, so \
             they would be counted twice",
            describe_voucher(masters, other)
        ),
    }
}

/// Refuses `v` when a voucher of `books`, other than the one it replaces, already brings its goods
/// back.
pub(crate) fn check_voucher(
    masters: &Masters,
    books: &SharedMap<VoucherId, Voucher>,
    v: &Voucher,
) -> Result<(), MapError> {
    let Some((credit_note, goods)) = brought_back(masters, v) else {
        return Ok(());
    };
    if goods.is_empty() {
        return Ok(());
    }
    for other in books.values().filter(|o| o.id != v.id) {
        if let Some((kind, theirs)) = brought_back(masters, other)
            && kind != credit_note
            && let Some((_, number, _)) = goods.iter().find(|g| theirs.contains(g))
        {
            return Err(refusal(masters, v, other, number));
        }
    }
    Ok(())
}

/// Refuses `vouchers` when a credit note brings back goods a rejection in brings back.
pub(crate) fn check_all(
    masters: &Masters,
    vouchers: &SharedMap<VoucherId, Voucher>,
) -> Result<(), MapError> {
    let mut rejected: BTreeMap<Goods, &Voucher> = BTreeMap::new();
    let mut credited: Vec<(Goods, &Voucher)> = Vec::new();
    for v in vouchers.values() {
        match brought_back(masters, v) {
            Some((true, goods)) => credited.extend(goods.into_iter().map(|g| (g, v))),
            Some((false, goods)) => rejected.extend(goods.into_iter().map(|g| (g, v))),
            None => {}
        }
    }
    for (goods, note) in credited {
        if let Some(rejection) = rejected.get(&goods) {
            return Err(refusal(masters, note, rejection, &goods.1));
        }
    }
    Ok(())
}
