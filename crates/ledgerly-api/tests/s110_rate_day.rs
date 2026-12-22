//! Round s110: the rate of tax a note and a purchase take when the rate changed in between.
//!
//! Provenance: `derived`. The Widget is taxed at 18 per cent until 31 October 2026 and at 5 per
//! cent from 1 November (made up for the test). A credit note takes off the tax "charged in that
//! tax invoice" (CGST Act s.34(1)); where "the invoice has been issued prior to the change in rate
//! of tax" for goods supplied before it, the time of supply is "the date of issue of invoice"
//! (s.14(a)(ii)). Both in <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read
//! 2026-12-21. Half of 18 is 9 per cent on each of CGST and SGST, half of 5 is 2.5.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Decimal, Paise, Period, Rate, VoucherId};
use ledgerly_model::{BaseVoucherKind, GstHistory, LedgerLine, Taxability, Voucher};
use s23_fixture::{
    COMPANY, KA_BUYER, PURCHASE, SUPPLIER, company_file, gstin_of, note_of, ok, save_note, widget,
};
use time::macros::date;

fn rate_falls(api: &mut Api) {
    let mut item = widget();
    item.gst_history.push(GstHistory {
        effective_from: date!(2026 - 11 - 01),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
    });
    ok(api.execute(Command::AlterStockItem(item)));
}

/// A purchase of 1,000.00 of the Widget entered on 5 November, on the supplier's bill of `billed`.
fn purchase(billed: Date) -> Voucher {
    let mut v = note_of(BaseVoucherKind::Purchase, SUPPLIER, Some(29), 1, 100_000);
    v.date = date!(2026 - 11 - 05);
    v.reference = Some("S-1".into());
    v.reference_date = Some(billed);
    for l in &mut v.inventory_lines {
        l.ledger = Some(PURCHASE);
    }
    v
}

// The bill of 31 October has 9 per cent of 1,000.00 = 90.00 a head, that of 1 November 2.5 per
// cent = 25.00, whenever they are entered.
#[test]
fn a_purchase_has_the_rate_of_the_suppliers_bill() {
    let (_dir, mut api) = company_file();
    rate_falls(&mut api);
    for (billed, head) in [
        (date!(2026 - 10 - 31), 9_000),
        (date!(2026 - 11 - 01), 2_500),
    ] {
        let built = ok(api.invoice_gst(&purchase(billed)));
        assert_eq!(built.breakup.totals.cgst, Paise::new(head), "{billed}");
        assert_eq!(built.breakup.totals.sgst, Paise::new(head), "{billed}");
        // Supplier 1,000.00 and the two heads.
        let party: Vec<&LedgerLine> = built
            .ledger_lines
            .iter()
            .filter(|l| l.ledger == SUPPLIER)
            .collect();
        assert_eq!(party[0].amount.amount, Paise::new(100_000 + 2 * head));
    }
}

// The sale of 5 October is at 18 per cent. The note of 10 November on 400.00 of it takes back
// 400.00 x 9 / 100 = 36.00 a head, and is in November's GSTR-1 at 18 per cent.
#[test]
fn a_credit_note_takes_back_the_tax_of_its_invoice() {
    let (_dir, mut api) = company_file();
    rate_falls(&mut api);
    let sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 100_000);
    let _ = save_note(&mut api, "INV/0001", sale);
    let mut note = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 40_000);
    note.id = VoucherId(2);
    note.date = date!(2026 - 11 - 10);
    note.reference = Some("INV/0001".into());
    note.reference_date = Some(date!(2026 - 10 - 05));
    let built = ok(api.invoice_gst(&note));
    assert_eq!(built.breakup.totals.cgst, Paise::new(3_600));
    assert_eq!(built.breakup.totals.sgst, Paise::new(3_600));
    let _ = save_note(&mut api, "CN/0001", note);
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let ret = ok(api.gstr1(&gstin_of(COMPANY), november));
    assert_eq!(ret.gstr1.cdnr.len(), 1);
    let item = &ret.gstr1.cdnr[0].notes[0].items[0];
    assert_eq!(item.rate, Rate(Decimal::from(18)));
    assert_eq!(item.taxable, Paise::new(40_000));
}
