//! Round s111: a debit note raised on a customer for exempt goods, in GSTR-1 and GSTR-3B.
//!
//! Provenance: `derived`, by hand. On a sale in India the note is named by both returns: the pages
//! this repository has read make GSTR-1 Table 8 and GSTR-3B 3.1(c) net of credit notes (see
//! `s111_exempt_in_returns.rs`), and none places a debit note there. Exempt goods to an SEZ unit are
//! a Table 6B supply without payment (CBIC Circular 125/44/2019-GST para 49), and GSTR-3B 3.1(b)
//! takes the Table 9B debit notes "pertaining to invoices declared in Table-6A,6B" (GSTR-3B help,
//! <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-25).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, StockItemId, VoucherId};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_gst_formats::gstr1::{B2bInvoiceType, ItemTax, NoteKind};
use ledgerly_model::{BaseVoucherKind, RegistrationType, StockItem, Taxability, Voucher};
use s23_fixture::{
    COMPANY, KA_BUYER, MH_BUYER, company_file, gstin_of, items, note_of, ok, save_note, widget,
};
use time::macros::date;

const GRAIN: StockItemId = StockItemId(2);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// The company file with an exempt item, Grain (HSN 1001).
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut grain: StockItem = widget();
    grain.id = GRAIN;
    "Grain".clone_into(&mut grain.name);
    grain.hsn = Some(ledgerly_core::Hsn::parse("1001").unwrap());
    for h in &mut grain.gst_history {
        h.taxability = Taxability::Exempt;
        h.rate_percent = None;
    }
    ok(api.execute(Command::CreateStockItem(grain)));
    (dir, api)
}

/// A voucher of `base` to `party` in State `pos` for `grain` paise of Grain and `widgets` paise of
/// Widgets.
fn mixed(
    id: u64,
    base: BaseVoucherKind,
    party: LedgerId,
    pos: u8,
    grain: i64,
    widgets: i64,
) -> Voucher {
    let mut v = note_of(base, party, Some(pos), 1, grain);
    v.id = VoucherId(id);
    let mut lines = v.inventory_lines.to_vec();
    lines[0].item = GRAIN;
    if widgets > 0 {
        lines.extend(items(1, widgets, s23_fixture::SALES));
    }
    v.inventory_lines = lines.into();
    v
}

fn note_on(mut note: Voucher, invoice: &str) -> Voucher {
    note.date = date!(2026 - 10 - 20);
    note.reference = Some(invoice.into());
    note.reference_date = Some(date!(2026 - 10 - 05));
    note
}

/// Sells Grain for 10,000.00 to `party` and raises its value by 1,000.00, moving no goods.
fn sale_and_debit_note(api: &mut Api, party: LedgerId, pos: u8) {
    let sale = mixed(1, BaseVoucherKind::Sales, party, pos, 1_000_000, 0);
    let _ = save_note(api, "INV/1", sale);
    let mut note = mixed(2, BaseVoucherKind::DebitNote, party, pos, 100_000, 0);
    note.rare.customer_debit_note = true;
    let mut lines = note.inventory_lines.to_vec();
    lines[0].qty = Qty(Decimal::ZERO);
    lines[0].rate = Rate(Decimal::ZERO);
    for g in &mut lines[0].godowns {
        g.qty = Qty(Decimal::ZERO);
    }
    note.inventory_lines = lines.into();
    let _ = save_note(api, "DN/1", note_on(note, "INV/1"));
}

#[test]
fn a_debit_note_on_exempt_goods_sold_in_india_is_named() {
    let (_dir, mut api) = file();
    sale_and_debit_note(&mut api, KA_BUYER, 29);
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = ret
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_ne!(held.bucket, Bucket::Ready, "{held:?}");
    match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("DN/1"), "{}", u.reason),
        Outcome::Value(w) => panic!("3.1(c) {:?}", w.outward_nil_exempt_value),
    }
}

#[test]
fn a_debit_note_on_exempt_goods_to_an_sez_unit_adds_to_the_zero_rated_value() {
    // derived: 10,000.00 + 1,000.00 = 11,000.00 in 3.1(b), no tax; 3.1(a) and 3.1(c) nil. Table 9B
    // has the debit note's one line of 1,000.00 at 0%.
    let (_dir, mut api) = file();
    let mut unit = ok(api.books())
        .masters
        .ledgers
        .get(&MH_BUYER)
        .cloned()
        .unwrap();
    if let Some(p) = unit.party.as_mut() {
        p.registration = RegistrationType::Sez;
    }
    ok(api.execute(Command::AlterLedger(unit)));
    sale_and_debit_note(&mut api, MH_BUYER, 27);
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(ret.is_complete(), "{:?}", ret.buckets);
    let note = &ret.gstr1.cdnr[0].notes[0];
    assert_eq!(note.kind, NoteKind::Debit);
    assert_eq!(note.inv_type, B2bInvoiceType::SezWithoutPayment);
    assert_eq!(note.items.len(), 1);
    assert_eq!(note.items[0].rate.0, Decimal::ZERO);
    assert_eq!(note.items[0].taxable, Paise::new(100_000));
    assert_eq!(note.items[0].tax, ItemTax::Igst(Paise::ZERO));
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.zero_rated_value, Paise::new(1_100_000));
    assert_eq!(w.zero_rated_tax.integrated, Paise::ZERO);
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_nil_exempt_value, Paise::ZERO);
}
