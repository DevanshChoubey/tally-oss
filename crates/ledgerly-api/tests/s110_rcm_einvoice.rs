//! Round s110: the e-invoice of the recipient's invoice for a reverse-charge purchase (`RCMDOM`).
//!
//! Provenance: `derived`.
//! * Notification 04/2026-Central Tax (26 Oct 2026), in force 1 January 2027: e-invoicing covers a
//!   supply "received from an unregistered person where the tax is payable on reverse charge basis
//!   by the recipient". Notification 05/2026-Central Tax, rule 67, from the same day: the form's
//!   version 1.2 and supply type `RCMDOM`. Both read 2026-12-21 on tutorial.gst.gov.in
//!   (`/einvoice/files/Notification_No._04_2026.pdf` and `..._05_2026.pdf`).
//! * Tax: GTA freight, SAC 996791 at 5 per cent, Karnataka supplier and place of supply:
//!   10,000.00 x 2.5% = 250.00 CGST and 250.00 SGST; value 10,000 + 250 + 250 = 10,500.00 (the
//!   derivation of `s71_rcm_issued.rs`, whose books this file shares).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, EInvoiceRow, EInvoiceSection};
use ledgerly_core::{Date, VoucherId};
use ledgerly_model::VoucherStatus;
use ledgerly_model::edoc::IrnCancelReason;
use serde_json::Value;
use time::macros::{date, datetime};

mod s71_fixture;
use s71_fixture::*;

const IRN: &str = "a5c12dca80e743321740b001fd70953e8738d109865d28ba4013750f2046f229";
const JAN_5: Date = date!(2027 - 01 - 05);

/// A 10,000.00 GTA purchase of 5 Oct 2026 whose recipient's invoice `serial` is dated `on`.
fn issued(api: &mut Api, id: u64, serial: &str, on: Date) -> VoucherId {
    let v = post_purchase(
        api,
        id,
        TRANSPORTER,
        &format!("INV-{id}"),
        VoucherStatus::Regular,
    );
    let _ = ok(api.issue_rcm_self_invoice(v, serial, on, RECEIPT, &setup()));
    v
}

fn record(api: &mut Api, id: VoucherId, irn: &str) {
    ok(api.record_irn_manual(
        id,
        irn,
        112_710_000_002_315,
        datetime!(2027 - 01 - 05 15:18:00 +05:30),
    ));
}

fn january(api: &Api) -> Vec<EInvoiceRow> {
    ok(api.einvoice_report(date!(2027 - 01 - 01), date!(2027 - 01 - 31))).rows
}

#[test]
fn an_issued_invoice_of_january_2027_maps_to_rcmdom() {
    let (_dir, mut api) = books();
    let id = issued(&mut api, 1, "RC/26-27/0001", JAN_5);
    let v: Value = serde_json::from_str(&ok(api.einvoice_json(id))).unwrap();
    assert_eq!(v["Version"], "1.2");
    assert_eq!(v["TranDtls"]["SupTyp"], "RCMDOM");
    assert_eq!(v["TranDtls"]["RegRev"], "Y");
    // The recipient's invoice's own number and date, not the purchase voucher's.
    assert_eq!(v["DocDtls"]["Typ"], "INV");
    assert_eq!(v["DocDtls"]["No"], "RC/26-27/0001");
    assert_eq!(v["DocDtls"]["Dt"], "05/01/2027");
    // The unregistered supplier is the seller, the company the recipient.
    assert_eq!(v["SellerDtls"]["Gstin"], "URP");
    assert_eq!(v["SellerDtls"]["LglNm"], "Road Transporter");
    assert_eq!(v["SellerDtls"]["Stcd"], "29");
    assert_eq!(v["BuyerDtls"]["Gstin"], gstin_of(COMPANY).as_str());
    assert_eq!(v["BuyerDtls"]["Pos"], "29");
    // One service line: no quantity or unit, its price the value.
    let item = &v["ItemList"][0];
    assert_eq!(v["ItemList"].as_array().unwrap().len(), 1);
    assert_eq!(item["HsnCd"], "996791");
    assert_eq!(item["IsServc"], "Y");
    assert!(item.get("Qty").is_none(), "{item}");
    assert_eq!(item["UnitPrice"].as_f64(), Some(10_000.0));
    assert_eq!(item["AssAmt"].as_f64(), Some(10_000.0));
    assert_eq!(item["GstRt"].as_f64(), Some(5.0));
    assert_eq!(item["CgstAmt"].as_f64(), Some(250.0));
    assert_eq!(item["SgstAmt"].as_f64(), Some(250.0));
    assert_eq!(item["IgstAmt"].as_f64(), Some(0.0));
    assert_eq!(v["ValDtls"]["TotInvVal"].as_f64(), Some(10_500.0));
}

#[test]
fn an_invoice_dated_before_1_january_2027_has_none() {
    let (_dir, mut api) = books();
    let id = issued(&mut api, 1, "RC/1", date!(2026 - 12 - 31));
    let why = refusal(api.einvoice_json(id));
    assert!(why.contains("04/2026"), "{why}");
}

#[test]
fn a_purchase_without_its_invoice_and_a_registered_suppliers_are_refused() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let why = refusal(api.einvoice_json(a));
    assert!(why.contains("not issued yet"), "{why}");
    let b = post_purchase(&mut api, 2, REGISTERED, "INV-2", VoucherStatus::Regular);
    let why = refusal(api.einvoice_json(b));
    assert!(why.contains("not an unregistered person"), "{why}");
}

#[test]
fn the_report_lists_it_by_the_invoices_number_and_date() {
    let (_dir, mut api) = books();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    let id = issued(&mut api, 1, "RC/1", JAN_5);
    // Dated in 2026, so outside the notification: not listed in any period.
    let _ = issued(&mut api, 2, "RC/2", date!(2026 - 12 - 31));
    let rows = january(&api);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].voucher, id);
    assert_eq!(rows[0].number, "RC/1");
    assert_eq!(rows[0].date, JAN_5);
    assert_eq!(rows[0].party, "Road Transporter");
    assert_eq!(rows[0].doc_type, "INV RCM");
    assert_eq!(rows[0].section, EInvoiceSection::Pending);
    let december = ok(api.einvoice_report(date!(2026 - 12 - 01), date!(2026 - 12 - 31)));
    assert_eq!(december.rows, Vec::new());
    record(&mut api, id, IRN);
    assert_eq!(january(&api)[0].section, EInvoiceSection::IrnGenerated);
}

#[test]
fn a_purchase_altered_after_its_irn_is_a_mismatch() {
    let (_dir, mut api) = books();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    let id = issued(&mut api, 1, "RC/1", JAN_5);
    record(&mut api, id, IRN);
    let _ = post_purchase_of(
        &mut api,
        1,
        TRANSPORTER,
        "INV-1",
        VoucherStatus::Regular,
        1_200_000,
        true,
    );
    let rows = january(&api);
    assert_eq!(rows[0].section, EInvoiceSection::Mismatch, "{rows:?}");
}

#[test]
fn an_active_irn_holds_the_invoice_and_a_new_invoice_takes_a_new_irn() {
    let (_dir, mut api) = books();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    let id = issued(&mut api, 1, "RC/1", JAN_5);
    record(&mut api, id, IRN);
    // The issued document prints the IRN.
    let page = text(&ok(api.rcm_self_invoice_issued(id, &setup())));
    assert!(page.contains("112710000002315"), "{page}");
    let why = refusal(api.withdraw_rcm_self_invoice(id, "wrong date", JAN_5));
    assert!(why.contains("cancel the IRN"), "{why}");
    ok(api.record_irn_cancelled(id, IrnCancelReason::DataEntryMistake, "wrong date"));
    assert_eq!(january(&api)[0].section, EInvoiceSection::IrnCancelled);
    // The same invoice gets no second IRN.
    let second = "b".repeat(64);
    let why =
        refusal(api.record_irn_manual(id, &second, 1, datetime!(2027 - 01 - 05 16:00:00 +05:30)));
    assert!(why.contains("cancelled IRN"), "{why}");
    // Withdrawn and issued again under a new number, it is a new document.
    let _ = ok(api.withdraw_rcm_self_invoice(id, "wrong date", JAN_5));
    let _ = ok(api.issue_rcm_self_invoice(id, "RC/2", JAN_5, RECEIPT, &setup()));
    let rows = january(&api);
    assert_eq!(rows[0].number, "RC/2");
    assert_eq!(rows[0].section, EInvoiceSection::Pending);
    record(&mut api, id, &second);
    assert_eq!(january(&api)[0].section, EInvoiceSection::IrnGenerated);
}

// The bulk file names the document by type and number only (`s23_irn.rs`): the row is matched to
// the purchase whose recipient's invoice has the number.
#[test]
fn a_bulk_result_row_finds_the_purchase_by_its_invoices_number() {
    let (_dir, mut api) = books();
    let id = issued(&mut api, 1, "RC/1", JAN_5);
    let csv = format!(
        "Document Type,Document No.,Document Date,Ack No.,Ack Date,IRN,Status\n\
         INV,RC/1,05/01/2027,112710000002315,05/01/2027 15:18:00,{IRN},ACT\n"
    );
    let out = ok(api.import_irp_bulk(&csv));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].result, Ok(id));
    assert_eq!(ok(api.edoc_status(id)).irn.unwrap().irn, IRN);
    assert_eq!(ok(api.rcm_purchase_of_invoice("RC/1")), id);
}
