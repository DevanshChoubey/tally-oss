//! S111: receipt notes, rejections, stock and manufacturing journals and physical stock print with
//! what they hold.
//!
//! provenance: derived. No page read gives a printed layout for them; the vouchers' fields are those
//! of <https://help.tallysolutions.com/receipt-notes/>, `/stock-journal/`, `/manufacturing-journal/`
//! and `/physical-stock/` (read 2026-12-25), and none is a tax document (CGST Act s.31, s.34; CGST
//! Rules, rule 55), so no heading calls it one. Every figure below is the voucher's own. All data is
//! fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{AdditionalCost, Api, Command, PageItem};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Rate, VoucherId};
use ledgerly_model::{BaseVoucherKind, JournalSide, Voucher, VoucherMode, VoucherStatus};
use s23_fixture::{PURCHASE, SALES, SUPPLIER, company_file, gstin_of, invoice, items, note_of, ok};

fn post(api: &mut Api, id: u64, number: &str, mut v: Voucher) -> VoucherId {
    v.id = VoucherId(id);
    v.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id
}

fn texts(api: &Api, id: VoucherId) -> Vec<String> {
    let doc = ok(api.print_voucher_document(id));
    let items = doc.pages.iter().flat_map(|p| &p.items);
    items
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

fn has(texts: &[String], wanted: &[&str]) {
    for w in wanted {
        assert!(texts.iter().any(|t| t == w), "{w} not in {texts:?}");
    }
}

/// A receipt note of 10 Widgets for 10,000.00, so that there is stock to move.
fn stocked() -> (tempfile::TempDir, Api, VoucherId) {
    let (dir, mut api) = company_file();
    let mut note = note_of(BaseVoucherKind::ReceiptNote, SUPPLIER, None, 10, 1_000_000);
    note.inventory_lines[0].refs.tracking = Some("RN/1".to_owned());
    let id = post(&mut api, 1, "RN/1", note);
    (dir, api, id)
}

#[test]
fn a_receipt_note_and_a_rejection_print_as_no_tax_document() {
    let (_dir, mut api, note) = stocked();
    let mut back = note_of(BaseVoucherKind::RejectionOut, SUPPLIER, None, 2, 200_000);
    back.inventory_lines[0].refs.tracking = Some("RN/1".to_owned());
    let back = post(&mut api, 2, "RO/1", back);
    for (id, title, number, party, value) in [
        (
            note,
            "Receipt Note",
            "Voucher No: RN/1",
            "Received from",
            "10,000.00",
        ),
        (
            back,
            "Rejections Out",
            "Voucher No: RO/1",
            "Returned to",
            "2,000.00",
        ),
    ] {
        let t = texts(&api, id);
        has(
            &t,
            &[
                "Test Traders",
                title,
                number,
                "Date: 05-10-2026",
                party,
                "Name: Supplier",
                &format!("GSTIN: {}", gstin_of("29LMNOP9012Q1Z").as_str()),
                "Widget",
                "Main Location",
                "RN/1",
                "Total value",
                value,
            ],
        );
        assert!(!t.iter().any(|x| x.starts_with("Tax Invoice")), "{t:?}");
        let said = t.join(" ");
        assert!(said.contains("This is not a tax invoice"), "{said}");
    }
}

/// A journal that turns 4 Widgets of 4,000.00 into the same item on the other side.
fn journal() -> Voucher {
    let mut v = invoice(
        BaseVoucherKind::StockJournal,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        None,
        Vec::new(),
    );
    v.party = None;
    let mut lines = items(4, 400_000, PURCHASE);
    lines.extend(items(4, 400_000, PURCHASE));
    for (line, side) in lines
        .iter_mut()
        .zip([JournalSide::Source, JournalSide::Destination])
    {
        line.ledger = None;
        line.refs.side = Some(side);
    }
    v.inventory_lines = lines.into();
    v
}

#[test]
fn a_stock_journal_prints_its_two_sides() {
    let (_dir, mut api, _) = stocked();
    let id = post(&mut api, 2, "SJ/1", journal());
    let t = texts(&api, id);
    has(
        &t,
        &[
            "Stock Journal",
            "Source (Consumption)",
            "Destination (Production)",
        ],
    );
    let totals = t.iter().filter(|x| *x == "Total value").count();
    assert_eq!(totals, 2);
    // 4 Widgets at 1,000.00 are 4,000.00: a line and a total on each side.
    assert_eq!(t.iter().filter(|x| *x == "4,000.00").count(), 4);
}

#[test]
fn a_journal_with_an_additional_cost_is_a_manufacturing_journal() {
    // The renderer reads the voucher alone, so the books need not hold the journal: 4,000.00 of
    // components and 300.00 of cost.
    let (_dir, api, _) = stocked();
    let mut v = journal();
    v.id = VoucherId(9);
    v.number = Some("MJ/1".to_owned().into());
    v.inventory_lines[1].refs.cost_allocation = Some(Rate(Decimal::from(10)));
    v.rare.additional_costs = vec![AdditionalCost {
        ledger: LedgerId(SALES.0),
        amount: Paise::new(30_000),
    }]
    .into();
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books load");
    };
    let doc = ledgerly_print::pdf::render_goods_pages(
        &v,
        &books,
        &ledgerly_print::letterhead::Letterhead::default(),
        &ledgerly_print::setup::PrintSetup::default(),
    )
    .unwrap();
    let t: Vec<String> = doc.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect();
    has(
        &t,
        &[
            "Manufacturing Journal",
            "Additional costs",
            "300.00",
            "Total additional costs",
            "10%",
        ],
    );
}

#[test]
fn a_physical_stock_voucher_prints_the_count_and_no_value() {
    let (_dir, mut api, _) = stocked();
    let mut v = invoice(
        BaseVoucherKind::PhysicalStock,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        None,
        Vec::new(),
    );
    v.party = None;
    let mut counted = items(8, 800, PURCHASE);
    counted[0].ledger = None;
    counted[0].rate = Rate(Decimal::ZERO);
    counted[0].amount = Paise::ZERO;
    counted[0].godowns[0].amount = Paise::ZERO;
    v.inventory_lines = counted.into();
    let id = post(&mut api, 2, "PS/1", v);
    let t = texts(&api, id);
    has(
        &t,
        &["Physical Stock", "Voucher No: PS/1", "Widget", "8", "pcs"],
    );
    assert!(
        !t.iter().any(|x| x == "Total value" || x == "Rate"),
        "{t:?}"
    );
}

#[test]
fn an_optional_receipt_note_does_not_print() {
    let (_dir, mut api, _) = stocked();
    let mut note = note_of(BaseVoucherKind::ReceiptNote, SUPPLIER, None, 1, 100_000);
    note.status = VoucherStatus::Optional;
    let id = post(&mut api, 2, "RN/2", note);
    assert!(matches!(
        api.print_voucher_document(id),
        Ok(Outcome::Unsupported(_))
    ));
}
