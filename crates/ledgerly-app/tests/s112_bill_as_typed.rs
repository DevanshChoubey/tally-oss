//! Round s112: a bill the assistant read and the same bill typed in the purchase form become the
//! same voucher.
//!
//! provenance: derived. Two ways to enter one bill are compared with each other, so no amount is
//! expected here; the amounts are worked out by hand in `ledgerly-api/tests/s112_bill_items.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s112_fixture/mod.rs"]
mod s112_fixture;

use ledgerly_api::{
    Accepted, AiFeature, Api, BillEdits, Command, DraftDiscount, DraftEdits, DraftItem, NewAiDraft,
    PartyBill, Proposal, SourceRef, Transcribed, VoucherDraft,
};
use ledgerly_app::screens::item_invoice::{BillRow, ParticularRow};
use ledgerly_app::screens::item_invoice::{InvoiceDraft, InvoiceKind, InvoiceMode, InvoiceRow};
use ledgerly_core::{Decimal, FinancialYear, Outcome, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s112_fixture::*;
use time::macros::date;

fn t<T>(value: T) -> Transcribed<T> {
    Transcribed {
        value,
        source: SourceRef::Typed { start: 0, end: 0 },
        confidence_permille: 940,
    }
}

/// The purchase as a person types it, saved the way the form's host saves it: the engine's lines
/// for the typed entry, its tax at source, then the post.
fn typed(api: &mut Api, fill: impl FnOnce(&mut InvoiceDraft)) -> Voucher {
    let books = ok(api.books());
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Purchase)
        .unwrap()
        .id;
    let mut form = InvoiceDraft::new(
        type_id,
        InvoiceKind::Purchase,
        false,
        "17-11-2026".to_owned(),
    );
    form.party = Some(LOCAL);
    "29".clone_into(&mut form.place_text);
    "TE/130".clone_into(&mut form.reference_text);
    "17-11-2026".clone_into(&mut form.reference_date_text);
    "Purchase bill TE/130".clone_into(&mut form.narration);
    form.bills = vec![BillRow {
        kind_text: "New Ref".to_owned(),
        name: "TE/130".to_owned(),
        amount_text: String::new(),
    }];
    fill(&mut form);
    let fy = FinancialYear::containing(date!(2026 - 11 - 17)).unwrap();
    let mut voucher = form.build_voucher(&books.masters, fy).unwrap();
    let bills: Vec<PartyBill> = form.party_bills(&books.masters).unwrap();
    let gst = ok(api.invoice_gst_with_bills(&voucher, &bills));
    voucher.ledger_lines = gst.ledger_lines.into();
    voucher.gst = Some(Box::new(gst.stored));
    let voucher = ok(api.apply_tax_at_source(voucher));
    ok(api.execute(Command::PostVoucher(voucher)))
        .posted
        .unwrap()
}

/// The bill read and accepted in a second company file with the same masters.
fn accepted(api: &mut Api, items: Vec<DraftItem>, edits: &DraftEdits) -> Voucher {
    let gstin = format!("GSTIN: {}", gstin_of(LOCAL_GSTIN));
    let (first, read) = read_bill(
        api,
        &[
            "Supplier: Tungabhadra Electricals",
            &gstin,
            "Invoice No: TE/130",
            "Date: 17/11/2026",
            "Taxable Value 10,000.00",
            "CGST @ 9% 900.00",
            "SGST @ 9% 900.00",
            "Total 11,800.00",
        ],
    );
    api.reject_ai_draft(first, None).unwrap();
    let draft = VoucherDraft { items, ..read };
    let id = api
        .record_ai_draft(NewAiDraft {
            feature: AiFeature::BillReading,
            provider: "Test provider".to_owned(),
            model_version: "1".to_owned(),
            prompt_template_version: "ocr/1".to_owned(),
            input_label: "bill.png".to_owned(),
            input_hash: "00".to_owned(),
            proposal: Proposal::VoucherDraft(Box::new(draft)),
            confidence_permille: 940,
        })
        .unwrap();
    match api.accept_ai_draft(id, edits).unwrap() {
        Outcome::Value(Accepted::Posted(v)) => *v,
        other @ (Outcome::Value(_) | Outcome::Unsupported(_)) => panic!("{other:?}"),
    }
}

fn item(name: &str, id: ledgerly_core::StockItemId, qty: i64, unit: &str, rate: i64) -> DraftItem {
    DraftItem {
        name: t(name.to_owned()),
        qty: Some(t(Qty(Decimal::from(qty)))),
        rate: Some(t(Rate(Decimal::from(rate)))),
        amount: None,
        hsn: None,
        unit: Some(t(unit.to_owned())),
        gst_rate: None,
        discount: None,
        stock_item: Some(id),
    }
}

#[test]
fn a_bill_with_items_is_the_voucher_a_person_would_have_typed() {
    let (_a, mut by_hand) = books(true);
    let typed = typed(&mut by_hand, |form| {
        form.account = Some(PURCHASES);
        form.rows = vec![
            InvoiceRow {
                item: Some(LAMP),
                qty_text: "100".to_owned(),
                rate_text: "60".to_owned(),
                ..InvoiceRow::default()
            },
            InvoiceRow {
                item: Some(CABLE),
                qty_text: "40".to_owned(),
                rate_text: "125".to_owned(),
                discount_text: "20".to_owned(),
                ..InvoiceRow::default()
            },
        ];
    });
    let (_b, mut read) = books(true);
    let cable = DraftItem {
        discount: Some(t(DraftDiscount::Percent(Rate(Decimal::from(20))))),
        amount: Some(t(Paise::new(400_000))),
        ..item("Copper Cable", CABLE, 40, "mtr", 125)
    };
    let from_bill = accepted(
        &mut read,
        vec![item("LED Lamp 9W", LAMP, 100, "pcs", 60), cable],
        &DraftEdits {
            place_of_supply: Some(state(29)),
            bill: BillEdits {
                account: Some(PURCHASES),
                ..BillEdits::default()
            },
            ..DraftEdits::default()
        },
    );
    assert_eq!(typed.inventory_lines.len(), 2);
    assert_eq!(from_bill, typed);
    assert_eq!(
        ok(read.books()).stock_moves,
        ok(by_hand.books()).stock_moves
    );
}

#[test]
fn a_bill_on_a_ledger_is_the_voucher_a_person_would_have_typed() {
    let (_a, mut by_hand) = books(true);
    let typed = typed(&mut by_hand, |form| {
        form.mode = InvoiceMode::Accounting;
        form.particulars = vec![ParticularRow {
            ledger: Some(PURCHASES),
            amount_text: "10000".to_owned(),
            ..ParticularRow::default()
        }];
    });
    let (_b, mut read) = books(true);
    let from_bill = accepted(&mut read, Vec::new(), &given(29, PURCHASES));
    assert_eq!(typed.id, VoucherId(1));
    assert_eq!(from_bill, typed);
}
