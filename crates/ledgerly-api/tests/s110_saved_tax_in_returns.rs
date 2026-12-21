//! Round s110: an invoice whose masters were changed after it was saved. GSTR-1 leaves it out and says
//! why; GSTR-3B must not count the tax worked out again, which neither the ledgers nor the invoice
//! hold.
//!
//! Provenance: `derived`, by hand, beside each case. CGST Act s.37 and s.39: both returns report the
//! tax charged on the supplies made, the tax on the invoice the recipient has.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Period, Rate, VoucherId};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{BaseVoucherKind, StockItem, Voucher, VoucherMode};
use s23_fixture::{
    COMPANY, KA_BUYER, PURCHASE, SALES, SUPPLIER, classify_purchases, company_file, gstin_of,
    invoice, items, ok, widget,
};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// Posts 10,000.00 of Widgets within Karnataka on 5 October 2026, with its GST.
fn post(api: &mut Api, base: BaseVoucherKind, party: LedgerId, ledger: LedgerId) {
    let mut v = Voucher {
        inventory_lines: items(1, 1_000_000, ledger).into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new())
    };
    v.number = Some("S/1".to_owned().into());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(v)));
}

/// Changes the Widget's rate from 18 to 5 per cent, from the same day.
fn change_the_rate(api: &mut Api) {
    let mut item: StockItem = widget();
    item.gst_history[0].rate_percent = Some(Rate(Decimal::from(5)));
    ok(api.execute(Command::AlterStockItem(item)));
}

fn gstr3b_refusal(api: &Api) -> String {
    match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("expected a refusal, got {:?}", w.outward_tax),
    }
}

#[test]
fn a_sale_saved_at_another_rate_is_named_and_not_counted() {
    // derived: 10,000.00 at 18 per cent within the State is CGST 900.00 + SGST 900.00, which the
    // invoice and the ledgers hold. At 5 per cent the masters now give 250.00 + 250.00: the return
    // must show neither as if the books agreed.
    let (_dir, mut api) = company_file();
    post(&mut api, BaseVoucherKind::Sales, KA_BUYER, SALES);
    let before = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(before.outward_tax.central, Paise::new(90_000));
    assert_eq!(before.outward_tax.state_ut, Paise::new(90_000));

    change_the_rate(&mut api);
    let gstr1 = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = gstr1
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(1))
        .unwrap();
    assert_eq!(held.bucket, Bucket::Mismatch);
    let why = gstr3b_refusal(&api);
    assert!(why.contains("S/1"), "{why}");
    assert!(why.contains("CGST of Rs 900.00"), "{why}");
    assert!(why.contains("Rs 250.00"), "{why}");
}

#[test]
fn a_purchase_saved_at_another_rate_is_named_and_gives_no_credit() {
    // derived: the supplier charged 900.00 + 900.00; the credit is the tax charged (CGST Act
    // s.16(1)), not the 250.00 + 250.00 the changed item gives.
    let (_dir, mut api) = company_file();
    classify_purchases(&mut api);
    post(&mut api, BaseVoucherKind::Purchase, SUPPLIER, PURCHASE);
    let before = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(before.itc_all_other.central, Paise::new(90_000));

    change_the_rate(&mut api);
    let why = gstr3b_refusal(&api);
    assert!(why.contains("CGST of Rs 900.00"), "{why}");
}
