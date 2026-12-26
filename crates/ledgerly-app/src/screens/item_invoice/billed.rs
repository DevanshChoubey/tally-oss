//! The Actual and Billed quantities of an item invoice (round s111): the goods supplied and the part
//! of them the customer is billed for
//! (<https://help.tallysolutions.com/sales-with-free-items/>, read 2026-12-25; the rules are in
//! `ledgerly_model::billed`).
//!
//! The columns show in a company that uses them (F11), and whenever a line has a billed quantity, so
//! that no line hides one. A blank Billed bills the whole quantity.

use ledgerly_core::{Decimal, Outcome, Qty};

use super::draft::{InvoiceRow, PriceKey};
use super::price::PriceReply;
use super::{Field, ItemInvoiceScreen, parse_decimal};

impl InvoiceRow {
    /// The quantity billed when it is not `actual`, the line's quantity.
    pub(super) fn billed(&self, actual: Decimal) -> Result<Option<Decimal>, String> {
        if self.billed_text.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(parse_decimal(&self.billed_text)?).filter(|b| *b != actual))
    }
}

impl ItemInvoiceScreen {
    /// Whether the quantity is asked as Actual and Billed.
    #[must_use]
    pub fn billed_column(&self) -> bool {
        let held = |r: &InvoiceRow| !r.billed_text.trim().is_empty();
        self.draft.actual_billed || self.draft.rows.iter().any(held)
    }

    /// The boxes of the stock lines in Enter order.
    pub(super) fn item_fields(&self) -> Vec<Field> {
        let (billed, discount) = (self.billed_column(), self.discount_columns());
        (0..self.draft.rows.len())
            .flat_map(|i| {
                [
                    Some(Field::Item(i)),
                    Some(Field::Qty(i)),
                    billed.then_some(Field::Billed(i)),
                    Some(Field::Rate(i)),
                    discount.then_some(Field::Discount(i)),
                ]
            })
            .flatten()
            .collect()
    }

    /// The box after the quantity of line `i`.
    pub(super) fn after_quantity(&self, i: usize) -> Field {
        if self.billed_column() {
            Field::Billed(i)
        } else {
            Field::Rate(i)
        }
    }
}

/// The price list's rate for `key`. A slab is chosen by quantity, and no page read says by which of
/// the two, so a line with both takes a rate only when both choose the same one.
pub(super) fn price(key: &PriceKey, mut ask: impl FnMut(Qty) -> PriceReply) -> PriceReply {
    let by_actual = ask(Qty(key.qty))?;
    let Some(billed) = key.billed.filter(|b| !b.is_zero()) else {
        return Ok(by_actual);
    };
    if ask(Qty(billed))? == by_actual {
        return Ok(by_actual);
    }
    Ok(Outcome::unsupported(
        "the price list rate",
        "the actual and the billed quantity have different rates in the price list, and no page \
         read says which applies; type the rate",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledgerly_api::{ListedPrice, PriceSource};
    use ledgerly_core::{Rate, StockItemId};
    use time::macros::date;

    /// 100.00 below 10 of the item, 90.00 from 10 on.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "it stands for the engine's call, which can fail"
    )]
    fn list(qty: Qty) -> PriceReply {
        let rate = if qty.0 < Decimal::TEN { 100 } else { 90 };
        Ok(Outcome::Value(Some(ListedPrice {
            rate: Rate(Decimal::from(rate)),
            discount_percent: None,
            source: PriceSource::PriceList,
            applicable_from: date!(2026 - 04 - 01),
        })))
    }

    fn key(qty: i64, billed: Option<i64>) -> PriceKey {
        PriceKey {
            item: StockItemId(1),
            qty: Decimal::from(qty),
            billed: billed.map(Decimal::from),
            level: None,
            date: date!(2026 - 10 - 05),
        }
    }

    // derived: 12 and 10 are both in the slab from 10; 12 and 8 are in two slabs, and no page read says
    // which of them prices the line.
    #[test]
    fn two_quantities_take_a_rate_only_when_both_give_it() {
        assert_eq!(price(&key(12, Some(10)), list), list(Qty(Decimal::TEN)));
        assert_eq!(price(&key(12, Some(0)), list), list(Qty(Decimal::TEN)));
        assert!(matches!(
            price(&key(12, Some(8)), list),
            Ok(Outcome::Unsupported(_))
        ));
    }
}
