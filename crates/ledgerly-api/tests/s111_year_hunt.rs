//! Round s111: faults found by working a trader's year of books out by hand.
//!
//! Provenance: every figure is `derived` by hand beside it. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Api;
use ledgerly_core::{FinancialYear, Outcome, Paise, VoucherId};
use ledgerly_gst::gstr9::{Gstr9Amounts, Table4Row};
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherMode};
use s23_fixture::{
    COMPANY, KA_BUYER, SALES, company_file, gstin_of, invoice, items, ok, save_note,
};
use time::Date;
use time::macros::date;

/// An item invoice or credit note of `qty` Widgets for `paise` to the Karnataka buyer.
fn supply(api: &mut Api, id: u64, base: BaseVoucherKind, on: Date, qty: i64, paise: i64) {
    let draft = Voucher {
        id: VoucherId(id),
        date: on,
        reference: (base == BaseVoucherKind::CreditNote).then(|| "SI/1".into()),
        inventory_lines: items(qty, paise, SALES).into(),
        ..invoice(
            base,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        )
    };
    let _ = save_note(
        api,
        &format!("{}/{id}", if id == 1 { "SI" } else { "CN" }),
        draft,
    );
}

/// derived: one sale in May 2026, 10 for Rs 1,000.00 at 18%: CGST = SGST = 90.00. In June nothing
/// but the return of 2 of them, Rs 200.00 and 18.00 a head. June's GSTR-3B has no figure for
/// 3.1(a), but nothing was bought under reverse charge in the year, so GSTR-9 row 4G is nil, 4H
/// (A to G1) is the sale, and 4I is the note.
#[test]
fn a_month_with_only_a_credit_note_does_not_hold_back_the_reverse_charge_of_the_year() {
    let (_dir, mut api) = company_file();
    let gstin = gstin_of(COMPANY);
    supply(
        &mut api,
        1,
        BaseVoucherKind::Sales,
        date!(2026 - 05 - 10),
        10,
        100_000,
    );
    supply(
        &mut api,
        2,
        BaseVoucherKind::CreditNote,
        date!(2026 - 06 - 10),
        2,
        20_000,
    );
    ok(api.set_pays_as_operator(&gstin, Some(false)));
    let year = FinancialYear::containing(date!(2026 - 05 - 10)).unwrap();
    let w = ok(api.gstr9(&gstin, year, date!(2027 - 05 - 01)));
    let row = |taxable: i64, tax: i64| Gstr9Amounts {
        taxable: Paise::new(taxable),
        central: Paise::new(tax),
        state_ut: Paise::new(tax),
        ..Gstr9Amounts::default()
    };
    assert_eq!(w.row4(Table4Row::G), Some(&Outcome::Value(row(0, 0))));
    assert_eq!(
        w.row4(Table4Row::H),
        Some(&Outcome::Value(row(100_000, 9_000)))
    );
    assert_eq!(
        w.row4(Table4Row::I),
        Some(&Outcome::Value(row(20_000, 1_800)))
    );
}
