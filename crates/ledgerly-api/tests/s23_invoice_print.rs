//! S23: what a printed sales invoice carries once the IRP and the e-way bill portal answered, and
//! the UPI payment QR code.
//!
//! provenance: derived. The accounting product prints the IRN, Ack No., Ack Date and the signed
//! QR code on an e-invoice (<https://help.tallysolutions.com/e-invoice-faq/>, read 2026-11-27),
//! and the e-way bill number on an invoice with one. The UPI QR code encodes `upi://pay` with the
//! company's UPI address (`ledgerly-bank` `upi.rs`, card K5), printed as "Pay to: <address>".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, EDOC_QR_BOX, PageItem, PrintedDocument, parse_ewb_response, parse_irp_response,
};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::IrnSource;
use s23_fixture::{IRN, KA_BUYER, company_file, note_of, ok, qr, save_note};
use time::macros::datetime;

fn sold(api: &mut Api) -> VoucherId {
    save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    )
}

fn texts(doc: &PrintedDocument) -> Vec<String> {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

fn fills(doc: &PrintedDocument) -> usize {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter(|i| matches!(i, PageItem::Fill { .. }))
        .count()
}

fn printed(api: &Api, id: VoucherId) -> PrintedDocument {
    match api.print_voucher_document(id).unwrap() {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn an_invoice_without_an_irn_prints_no_irn_and_no_qr_code() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let doc = printed(&api, id);
    assert!(!texts(&doc).iter().any(|t| t.starts_with("IRN")));
    assert_eq!(fills(&doc), 0);
}

#[test]
fn an_invoice_with_an_irn_prints_it_with_the_ack_and_the_e_way_bill_number() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn_manual(
        id,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    ));
    ok(api.record_ewb(
        id,
        &parse_ewb_response(
            r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:20:00 PM","validUpto":"06/10/2026 11:59:00 PM"}"#,
        )
        .unwrap(),
    ));
    let t = texts(&printed(&api, id));
    assert!(t.contains(&format!("IRN: {IRN}")), "{t:?}");
    assert!(t.contains(&"Ack No.: 112610000002315".to_owned()), "{t:?}");
    assert!(
        t.contains(&"Ack Date: 05-Oct-2026 15:18".to_owned()),
        "{t:?}"
    );
    assert!(
        t.contains(&"e-Way Bill No.: 191008688443".to_owned()),
        "{t:?}"
    );
}

#[test]
fn a_signed_qr_code_is_drawn_within_its_box() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let text = format!(
        r#"{{"AckNo":1,"AckDt":"2026-10-05 15:18:00","Irn":"{IRN}","SignedQRCode":"{}","Status":"ACT"}}"#,
        qr("SI/0001", "11800")
    );
    let answer = parse_irp_response(&text).unwrap();
    ok(api.record_irn(id, &answer, IrnSource::ApiResponse));
    let doc = printed(&api, id);
    let boxes: Vec<(i32, i32, i32, i32)> = doc
        .pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Fill { x, y, w, h } => Some((*x, *y, *w, *h)),
            PageItem::Text { .. } | PageItem::Rule { .. } => None,
        })
        .collect();
    assert_ne!(boxes.len(), 0);
    let left = boxes.iter().map(|b| b.0).min().unwrap();
    let right = boxes.iter().map(|b| b.0 + b.2).max().unwrap();
    let top = boxes.iter().map(|b| b.1).min().unwrap();
    let bottom = boxes.iter().map(|b| b.1 + b.3).max().unwrap();
    assert!(right - left <= EDOC_QR_BOX, "{}", right - left);
    assert!(bottom - top <= EDOC_QR_BOX, "{}", bottom - top);
}

#[test]
fn a_upi_address_prints_the_payment_qr_code_on_a_sales_invoice() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.set_upi_address(Some("testtraders@okbank")));
    assert_eq!(
        api.upi_address().unwrap().as_deref(),
        Some("testtraders@okbank")
    );
    let doc = printed(&api, id);
    assert!(texts(&doc).contains(&"Pay to: testtraders@okbank".to_owned()));
    assert!(fills(&doc) > 0);
}

#[test]
fn a_upi_address_without_an_at_sign_is_refused() {
    let (_dir, mut api) = company_file();
    match api.set_upi_address(Some("not-an-address")) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("UPI"), "{u:?}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
}
