//! Round s110: an invoice with two rates of tax whose parts, each rounded alone, miss the head's
//! total by a paisa is entered, and its rows add up in the tax box, the books and GSTR-1.
//!
//! Provenance: `derived`. 100.15 at 5 per cent and 200.71 at 18 per cent, in the State:
//! 100.15 x 2.5 / 100 = 2.50375 and 200.71 x 9 / 100 = 18.0639, together 20.56765, so CGST and SGST
//! are 20.57 each. Alone they are 2.50 and 18.06 = 20.56: the paisa goes to the larger fraction
//! (0.0039 against 0.00375), so 18.07. The invoice is 300.86 + 41.14 = 342.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Command;
use ledgerly_core::{Decimal, Paise, Period, Rate, StockItemId};
use ledgerly_model::{BaseVoucherKind, StockItem};
use s23_fixture::{
    CGST, COMPANY, KA_BUYER, SGST, company_file, gstin_of, items, note_of, ok, save_note, widget,
};
use time::macros::date;

#[test]
fn two_rates_that_round_a_paisa_short_are_entered_and_add_up() {
    let (_dir, mut api) = company_file();
    let mut low = StockItem {
        id: StockItemId(2),
        name: "Low".to_owned(),
        ..widget()
    };
    low.gst_history[0].rate_percent = Some(Rate(Decimal::from(5)));
    ok(api.execute(Command::CreateStockItem(low)));

    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 20_071);
    let mut second = items(1, 10_015, s23_fixture::SALES);
    second[0].item = StockItemId(2);
    let mut lines = second;
    lines.extend(sale.inventory_lines.iter().cloned());
    sale.inventory_lines = lines.into();

    let built = ok(api.invoice_gst(&sale));
    assert_eq!(built.invoice_total, Paise::new(34_200));
    assert_eq!(built.breakup.totals.cgst, Paise::new(2_057));
    for ledger in [CGST, SGST] {
        let taxes: Vec<Paise> = built
            .stored
            .lines
            .iter()
            .filter(|l| l.ledger == ledger)
            .map(|l| l.tax)
            .collect();
        assert_eq!(taxes, vec![Paise::new(250), Paise::new(1_807)]);
    }
    let shown: Vec<Paise> = built.rate_rows.iter().map(|r| r.amount).collect();
    assert_eq!(shown, [250, 250, 1_807, 1_807].map(Paise::new).to_vec());

    let _ = save_note(&mut api, "INV/0001", sale);
    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october));
    assert!(ret.is_complete());
    let invoice = &ret.gstr1.b2b[0].invoices[0];
    let taxable: Vec<Paise> = invoice.items.iter().map(|i| i.taxable).collect();
    assert_eq!(taxable, vec![Paise::new(10_015), Paise::new(20_071)]);
}

// derived: a voucher whose tax lines are taken off posts no tax, so it holds no tax details either
// (the tax on a voucher is worked out from its own lines, never taken from who sends it).
#[test]
fn a_block_sent_with_no_tax_line_is_not_kept() {
    let (_dir, mut api) = company_file();
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 100_000);
    let built = ok(api.invoice_gst(&sale));
    // Party 1,000.00 against sales 1,000.00: the CGST and SGST of 90.00 each are left out.
    let mut lines = built.ledger_lines.clone();
    lines.retain(|l| l.ledger != CGST && l.ledger != SGST);
    lines[0].amount.amount = Paise::new(100_000);
    for bill in &mut lines[0].bills {
        bill.amount.amount = Paise::new(100_000);
    }
    sale.ledger_lines = lines.into();
    sale.gst = Some(Box::new(built.stored));
    sale.number = Some("INV/0001".into());
    let posted = ok(api.execute(Command::PostVoucher(sale))).posted.unwrap();
    assert_eq!(posted.gst, None);
}
