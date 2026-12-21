//! Goods the company moves itself, which may be a supply between two of its registrations
//! (round s110).
//!
//! Goods moved from one of the company's States to another go between distinct persons (CGST Act
//! s.25(4)), and Schedule I para 2 makes that a supply even without consideration
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21). It is
//! outward supply of the one and inward supply of the other, with a tax invoice.
//!
//! The books record such a movement as a stock journal between godowns. A [`ledgerly_model::Godown`]
//! holds no address and no State, so nothing in the books shows that two godowns are in different
//! States, or that they are in one. So no return can be refused on that ground, and none may stay
//! silent either: [`unchecked_stock_journals`] gives the vouchers, and every return of a company
//! with several GSTINs names them as not checked.

use ledgerly_core::{Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, VoucherStatus};

use crate::error::GstError;

/// The stock journals dated in `period` of a company with several GSTINs, in the order of their
/// ids; none for a company with at most one. A cancelled or optional one moves nothing.
///
/// # Errors
/// [`GstError::NotFound`] when a voucher type is not in the masters.
pub fn unchecked_stock_journals(books: &Books, period: Period) -> Result<Vec<VoucherId>, GstError> {
    let mut out = Vec::new();
    if !books.company.features.gst || books.company.registrations.len() < 2 {
        return Ok(out);
    }
    for v in books.vouchers.values() {
        let live = match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => true,
            VoucherStatus::Cancelled | VoucherStatus::Optional => false,
        };
        if !live || !period.contains(v.date) {
            continue;
        }
        let kind =
            books
                .masters
                .voucher_types
                .get(&v.type_id)
                .ok_or_else(|| GstError::NotFound {
                    what: format!("voucher type {}", v.type_id.0),
                })?;
        if kind.base == BaseVoucherKind::StockJournal {
            out.push(v.id);
        }
    }
    Ok(out)
}
