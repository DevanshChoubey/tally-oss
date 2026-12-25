//! Round s111: a sale on a taxable item saved with no tax line. GSTR-1 lists it as a mismatch and
//! GSTR-3B names it; neither shows the tax the masters give as if the books held it.
//!
//! Provenance: `derived`, by hand, beside each case. CGST Act s.37 and s.39 have the returns report
//! the supplies and the tax charged on them; engineering rule A1 allows no figure the books lack.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{BaseVoucherKind, LedgerLine, StockItem, Taxability, Voucher, VoucherMode};
use s23_fixture::{COMPANY, KA_BUYER, SALES, company_file, gstin_of, invoice, items, ok, widget};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// Posts 10,000.00 of Widgets within Karnataka on 5 October 2026: the buyer owes 10,000.00, the
/// sales ledger has 10,000.00, and no tax ledger has anything.
fn post_untaxed(api: &mut Api, base: BaseVoucherKind) {
    let amount = Paise::new(1_000_000);
    let (buyer, sales) = if base == BaseVoucherKind::CreditNote {
        (SignedAmount::cr(amount), SignedAmount::dr(amount))
    } else {
        (SignedAmount::dr(amount), SignedAmount::cr(amount))
    };
    let mut v = Voucher {
        inventory_lines: items(1, 1_000_000, SALES).into(),
        ..invoice(
            base,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            vec![line(KA_BUYER, buyer), line(SALES, sales)],
        )
    };
    v.number = Some("S/1".to_owned().into());
    ok(api.execute(Command::PostVoucher(v)));
}

fn assert_named(api: &Api) {
    let gstr1 = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = gstr1
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(1))
        .unwrap();
    assert_eq!(held.bucket, Bucket::Mismatch, "{held:?}");
    let why = held.reason.as_deref().unwrap_or_default();
    // derived: 10,000.00 at 18 per cent within the State is 900.00 + 900.00.
    assert!(why.contains("posts no GST"), "{why}");
    assert!(
        why.contains("CGST of Rs 900.00 and SGST of Rs 900.00"),
        "{why}"
    );
    assert!(gstr1.gstr1.b2b.is_empty(), "{:?}", gstr1.gstr1.b2b);
    match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("S/1"), "{}", u.reason);
            assert!(u.reason.contains("posts no GST"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("a tax the books lack was counted: {:?}", w.outward_tax),
    }
}

#[test]
fn a_taxable_sale_with_no_tax_line_is_a_mismatch_and_not_counted() {
    let (_dir, mut api) = company_file();
    post_untaxed(&mut api, BaseVoucherKind::Sales);
    assert_named(&api);
}

#[test]
fn a_credit_note_with_no_tax_line_is_named_too() {
    // derived: the note would take 900.00 + 900.00 off the tax, which its ledgers do not.
    let (_dir, mut api) = company_file();
    post_untaxed(&mut api, BaseVoucherKind::CreditNote);
    assert_named(&api);
}

#[test]
fn an_exempt_sale_with_no_tax_line_agrees() {
    // derived: an exempt supply bears no tax (CGST Act s.2(47)), so no tax line is right; its
    // 10,000.00 is in GSTR-3B 3.1(c).
    let (_dir, mut api) = company_file();
    let mut item: StockItem = widget();
    for h in &mut item.gst_history {
        h.taxability = Taxability::Exempt;
        h.rate_percent = None;
    }
    ok(api.execute(Command::AlterStockItem(item)));
    post_untaxed(&mut api, BaseVoucherKind::Sales);
    let gstr1 = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(gstr1.is_complete(), "{:?}", gstr1.buckets);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(1_000_000));
    assert_eq!(w.outward_tax.central, Paise::ZERO);
}
