//! Round s111: exempt goods in the returns. A credit note on them comes off GSTR-3B 3.1(c); its
//! table in GSTR-1 is not settled by the official texts, so GSTR-1 names the note and gives the
//! rest. A supply of them to an SEZ unit or abroad is zero-rated, without payment.
//!
//! Provenance: `derived`, by hand, beside each case. Sources, read 2026-12-25: GSTR-3B help,
//! FAQ 6 (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>: "Negative values may arise in
//! these tables due to credit notes", beside 3.1(c) and 3.1(e) among others), the texts on Table 8 and
//! Table 9B quoted in `ledgerly_gst::gstr1` (module `nil_notes`), FORM GSTR-1's instructions in Notification
//! 26/2022-Central Tax (<https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>: 6A "Exports with or
//! without IGST", 6B SEZ supplies "with or without IGST") and CBIC Circular 125/44/2019-GST para 49
//! (<https://cbic-gst.gov.in/pdf/circular-cgst-125.pdf>: exempted goods go "without payment of
//! Integrated tax; LUT/bond is not required").

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, StockItemId, VoucherId};
use ledgerly_gst::gstr1::{Bucket, UntaxedNote};
use ledgerly_gst_formats::gstr1::{B2bInvoiceType, ItemTax};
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

/// The entry of voucher 2, the note, which must be in its tables and yet name what is open.
fn open_note(ret: &ledgerly_api::Gstr1Return) -> UntaxedNote {
    let held = ret.buckets.iter().find(|b| b.voucher == VoucherId(2));
    let held = held.unwrap();
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert!(held.in_tables);
    assert!(!held.table_12_short());
    let note = held.untaxed_note.clone().unwrap();
    assert_eq!(held.reason.as_deref(), Some(note.reason.as_str()));
    for words in ["CN/1", "Table 8", "Table 9B", "3.1(c)"] {
        assert!(note.reason.contains(words), "{words}: {}", note.reason);
    }
    note
}

#[test]
fn a_note_on_exempt_goods_comes_off_3_1_c_and_is_named_in_gstr_1() {
    // derived: 10,000.00 of Grain sold within Karnataka to a registered buyer, 2,000.00 returned.
    // 3.1(c): 8,000.00 and 3.1(a) nil. GSTR-1: Table 8B stays at the 10,000.00 sold, the note is in
    // no Table 9B and is named with its 2,000.00, and the file is refused.
    let (_dir, mut api) = file();
    let sale = mixed(1, BaseVoucherKind::Sales, KA_BUYER, 29, 1_000_000, 0);
    let _ = save_note(&mut api, "INV/1", sale);
    let note = mixed(2, BaseVoucherKind::CreditNote, KA_BUYER, 29, 200_000, 0);
    let _ = save_note(&mut api, "CN/1", note_on(note, "INV/1"));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(!ret.is_complete());
    assert_eq!(open_note(&ret).value, Paise::new(200_000));
    assert_eq!(ret.gstr1.nil.len(), 1);
    assert_eq!(ret.gstr1.nil[0].exempt, Paise::new(1_000_000));
    assert_eq!(ret.gstr1.cdnr.len(), 0);
    let sections = ret.sections().unwrap();
    let status = |code: &str| sections.iter().find(|s| s.code == code).unwrap().status;
    assert_eq!(status("8"), Bucket::NeedsCorrection);
    assert_eq!(status("12"), Bucket::Ready);
    assert!(sections.iter().all(|s| s.code != "held"));
    assert!(matches!(
        api.gstr1_json(&gstin_of(COMPANY), october()).unwrap(),
        Outcome::Unsupported(_)
    ));
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(800_000));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
}

#[test]
fn a_note_on_both_kinds_has_its_taxable_lines_in_9b_and_names_the_rest() {
    // derived: sale of 10,000.00 Grain and 5,000.00 Widgets (18 per cent), note of 1,000.00 Grain
    // and 2,000.00 Widgets. Table 9B: taxable 2,000.00, CGST and SGST 180.00 each. The 1,000.00 of
    // Grain has no settled table: Table 8 stays at 10,000.00. 3.1(a): 5,000.00 - 2,000.00 =
    // 3,000.00, CGST = SGST = 270.00. 3.1(c): 10,000.00 - 1,000.00 = 9,000.00.
    let (_dir, mut api) = file();
    let sale = mixed(1, BaseVoucherKind::Sales, KA_BUYER, 29, 1_000_000, 500_000);
    let _ = save_note(&mut api, "INV/1", sale);
    let note = mixed(
        2,
        BaseVoucherKind::CreditNote,
        KA_BUYER,
        29,
        100_000,
        200_000,
    );
    let _ = save_note(&mut api, "CN/1", note_on(note, "INV/1"));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let line = &ret.gstr1.cdnr[0].notes[0].items;
    assert_eq!(line.len(), 1);
    assert_eq!(line[0].taxable, Paise::new(200_000));
    assert_eq!(
        line[0].tax,
        ItemTax::CgstSgst {
            cgst: Paise::new(18_000),
            sgst: Paise::new(18_000)
        }
    );
    assert_eq!(open_note(&ret).value, Paise::new(100_000));
    assert_eq!(ret.gstr1.nil[0].exempt, Paise::new(1_000_000));
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_taxable_value, Paise::new(300_000));
    assert_eq!(w.outward_tax.central, Paise::new(27_000));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(900_000));
}

#[test]
fn a_note_that_takes_3_1_c_below_zero_gives_the_figure_with_its_sign() {
    // derived: 1,000.00 of Grain sold, 2,000.00 returned in the month (the rest on an older sale):
    // 3.1(c) is -1,000.00. FAQ 6 above has these tables go below zero through credit notes, and the
    // portal's manual has "negative values in Table 3.1" allowed from September 2024
    // (https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm, read 2026-12-25).
    let (_dir, mut api) = file();
    let sale = mixed(1, BaseVoucherKind::Sales, KA_BUYER, 29, 100_000, 0);
    let _ = save_note(&mut api, "INV/1", sale);
    let note = mixed(2, BaseVoucherKind::CreditNote, KA_BUYER, 29, 200_000, 0);
    let _ = save_note(&mut api, "CN/1", note_on(note, "INV/1"));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert_eq!(open_note(&ret).value, Paise::new(200_000));
    assert_eq!(ret.gstr1.nil[0].exempt, Paise::new(100_000));
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(-100_000));
    assert!(w.untaxed_below_zero());
    assert!(!w.outward_below_zero());
}

#[test]
fn a_customer_debit_note_on_exempt_goods_is_refused_by_name() {
    // derived: FORM GSTR-9 row 5I looks for the debit notes on 5D to 5F in Table 9B, while Table 9 is
    // headed for the supplies of Tables 4, 5 and 6 (both in the CGST Rules Part B): not settled, and
    // no page read puts a debit note in 3.1(c). Both returns say so of DN/1.
    let (_dir, mut api) = file();
    let sale = mixed(1, BaseVoucherKind::Sales, KA_BUYER, 29, 1_000_000, 0);
    let _ = save_note(&mut api, "INV/1", sale);
    let mut note = mixed(2, BaseVoucherKind::DebitNote, KA_BUYER, 29, 100_000, 0);
    note.rare.customer_debit_note = true;
    let mut lines = note.inventory_lines.to_vec();
    for l in &mut lines {
        // A price rise: value and no quantity.
        l.qty = ledgerly_core::Qty::ZERO;
        l.rate = ledgerly_core::Rate(ledgerly_core::Decimal::ZERO);
        l.godowns = Vec::new();
    }
    note.inventory_lines = lines.into();
    let _ = save_note(&mut api, "DN/1", note_on(note, "INV/1"));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = ret.buckets.iter().find(|b| b.voucher == VoucherId(2));
    let held = held.unwrap();
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert!(!held.in_tables);
    let why = held.reason.as_deref().unwrap_or_default();
    assert!(why.contains("DN/1") && why.contains("row 5I"), "{why}");
    match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("DN/1"), "{}", u.reason),
        Outcome::Value(w) => panic!("{:?}", w.outward_nil_exempt_value),
    }
}

#[test]
fn exempt_goods_to_an_sez_are_zero_rated_without_a_choice() {
    // derived: 10,000.00 of Grain to an SEZ unit in Maharashtra: IGST Act s.16(1)(b) and (2) make
    // it zero-rated, Circular 125 para 49 without payment and without LUT. Table 6B "without
    // payment", one line at 0% of 10,000.00; 3.1(b) 10,000.00 with no tax; nothing in Table 8 or
    // 3.1(c).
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
    let sale = mixed(1, BaseVoucherKind::Sales, MH_BUYER, 27, 1_000_000, 0);
    let _ = save_note(&mut api, "INV/1", sale);
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(ret.is_complete(), "{:?}", ret.buckets);
    let inv = &ret.gstr1.b2b[0].invoices[0];
    assert_eq!(inv.inv_type, B2bInvoiceType::SezWithoutPayment);
    assert_eq!(inv.items.len(), 1);
    assert_eq!(inv.items[0].rate.0, ledgerly_core::Decimal::ZERO);
    assert_eq!(inv.items[0].taxable, Paise::new(1_000_000));
    assert_eq!(inv.items[0].tax, ItemTax::Igst(Paise::ZERO));
    assert_eq!(ret.gstr1.nil.len(), 0);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.zero_rated_value, Paise::new(1_000_000));
    assert_eq!(w.zero_rated_tax.integrated, Paise::ZERO);
    assert_eq!(w.outward_nil_exempt_value, Paise::ZERO);
}
