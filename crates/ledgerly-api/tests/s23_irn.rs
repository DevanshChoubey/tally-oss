//! S23: recording what the IRP answered for an e-invoice (IRN, acknowledgement, signed QR code),
//! cancelling it within 24 hours, and the mismatch flag after a later change.
//!
//! Sources (read 2026-11-27):
//! - NIC Generate IRN response fields `AckNo`, `AckDt` ("yyyy-MM-dd HH:mm:ss"), `Irn`,
//!   `SignedQRCode` (a JWT whose payload `data` holds `SellerGstin`, `BuyerGstin`, `DocNo`,
//!   `DocTyp`, `DocDt`, `TotInvVal`, `ItemCnt`, `MainHsnCode`, `Irn`), `Status` ACT/CNL, `EwbNo`,
//!   `EwbDt`, `EwbValidTill`: <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>.
//! - Cancel IRN: `Irn`, `CnlRsn` 1 Duplicate, 2 Data entry mistake, 3 Order Cancelled, 4 Others,
//!   `CnlRem` up to 100 characters; only within 24 hours of generation; not while an active e-way
//!   bill exists: <https://einv-apisandbox.nic.in/version1.03/cancel-irn.html>.
//! - Bulk result columns "Document Type", "Document No.", "Document Date", "Ack No.", "Ack Date",
//!   "IRN", "Status", "Signed QR Code":
//!   <https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>.
//! - A change after the IRN is not blocked; the voucher shows under "Voucher Information Mismatch
//!   with QR Code": <https://help.tallysolutions.com/e-invoice-faq/>.
//!
//! The invoice is SI/0001 of 5 Oct 2026, 10 Widgets for Rs 10,000.00 at 18 per cent
//! intra-state: CGST 900.00 + SGST 900.00, value 11,800.00 (derived in `s23_einvoice_notes.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, IrpAnswer, parse_irp_response};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::{IrnCancelReason, IrnSource};
use s23_fixture::{COMPANY, IRN, KA_BUYER, company_file, gstin_of, note_of, ok, qr, save_note};
use time::macros::datetime;

use s23_fixture::KA_BUYER_GSTIN;

fn response(signed_qr: &str, ewb: bool) -> String {
    let ewb_fields = if ewb {
        r#","EwbNo":191008688443,"EwbDt":"2026-10-05 15:18:00","EwbValidTill":"2026-10-06 23:59:00""#
    } else {
        r#","EwbNo":null,"EwbDt":null,"EwbValidTill":null"#
    };
    format!(
        r#"{{"AckNo":112610000002315,"AckDt":"2026-10-05 15:18:00","Irn":"{IRN}","SignedInvoice":"x.y.z","SignedQRCode":"{signed_qr}","Status":"ACT"{ewb_fields},"Remarks":null}}"#
    )
}

fn sold(api: &mut Api) -> VoucherId {
    save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    )
}

fn answer(text: &str) -> IrpAnswer {
    parse_irp_response(text).unwrap()
}

fn unsupported<T: std::fmt::Debug>(out: Result<Outcome<T>, ledgerly_api::ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

// provenance: derived: the response fields as the NIC page names them (module docs); AckDt
// 15:18 IST is 09:48 UTC.
#[test]
fn an_irp_response_is_parsed_with_its_times_in_ist() {
    let a = answer(&response(&qr("SI/0001", "11800"), true));
    assert_eq!(a.irn, IRN);
    assert_eq!(a.ack_no, 112_610_000_002_315);
    assert_eq!(a.ack_at, datetime!(2026-10-05 15:18:00 +05:30));
    assert_eq!(a.ack_at, datetime!(2026-10-05 09:48:00 UTC));
    let ewb = a.ewb.unwrap();
    assert_eq!(ewb.ewb_no, 191_008_688_443);
    assert_eq!(ewb.valid_until, Some(datetime!(2026-10-06 23:59:00 +05:30)));
}

// provenance: derived: Status CNL means the IRN is cancelled (NIC Get IRN details page).
#[test]
fn a_response_for_a_cancelled_irn_is_refused() {
    let text = response(&qr("SI/0001", "11800"), false).replace("\"ACT\"", "\"CNL\"");
    let err = parse_irp_response(&text).unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
}

// provenance: derived: recording the IRP's answer keeps the IRN, Ack No., Ack Date and the
// signed QR code for the voucher, and writes an audit record.
#[test]
fn an_irp_response_records_the_irn_ack_and_signed_qr() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let signed = qr("SI/0001", "11800");
    ok(api.record_irn(
        id,
        &answer(&response(&signed, false)),
        IrnSource::ApiResponse,
    ));
    let status = ok(api.edoc_status(id));
    let irn = status.irn.unwrap();
    assert_eq!(irn.irn, IRN);
    assert_eq!(irn.ack_no, 112_610_000_002_315);
    assert_eq!(irn.signed_qr.as_deref(), Some(signed.as_str()));
    assert_eq!(irn.document.doc_no, "SI/0001");
    assert_eq!(irn.document.total.get(), 1_180_000);
    assert!(status.irn_cancelled_at.is_none());
    assert_eq!(status.qr_mismatch, Vec::<String>::new());
}

// provenance: derived: the QR code's DocNo names another document, so it is not this invoice's.
#[test]
fn a_signed_qr_for_another_document_is_refused() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let why = unsupported(api.record_irn(
        id,
        &answer(&response(&qr("SI/0002", "11800"), false)),
        IrnSource::ApiResponse,
    ));
    assert!(why.contains("DocNo"), "{why}");
    assert!(ok(api.edoc_status(id)).irn.is_none());
}

// provenance: derived: TotInvVal 11,900 is not the invoice value 11,800.00.
#[test]
fn a_signed_qr_with_another_total_is_refused() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let why = unsupported(api.record_irn(
        id,
        &answer(&response(&qr("SI/0001", "11900"), false)),
        IrnSource::ApiResponse,
    ));
    assert!(why.contains("TotInvVal"), "{why}");
}

// provenance: derived: an invoice has one active IRN; a second one is refused.
#[test]
fn a_second_irn_for_the_same_invoice_is_refused() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let a = answer(&response(&qr("SI/0001", "11800"), false));
    ok(api.record_irn(id, &a, IrnSource::ApiResponse));
    let why = unsupported(api.record_irn(id, &a, IrnSource::ApiResponse));
    assert!(why.contains("already"), "{why}");
}

// provenance: derived: Tally's "Manually Update IRN Info" takes IRN, Ack No. and Ack Date
// (help.tallysolutions.com, read 2026-11-27); no QR code comes with it.
#[test]
fn a_manual_irn_is_recorded_without_a_qr_code() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn_manual(
        id,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    ));
    let irn = ok(api.edoc_status(id)).irn.unwrap();
    assert_eq!(irn.source, IrnSource::Manual);
    assert!(irn.signed_qr.is_none());
}

// provenance: derived: the IRN is a 64-character hash (NIC schema page).
#[test]
fn a_manual_irn_that_is_not_64_characters_is_refused() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let why =
        unsupported(api.record_irn_manual(id, "abc", 1, datetime!(2026-10-05 15:18:00 +05:30)));
    assert!(why.contains("64"), "{why}");
}

// provenance: derived: the bulk result names the document by type and number; SI/0001 is the
// only sales invoice of that number.
#[test]
fn a_bulk_result_row_is_matched_to_its_invoice_by_document_number() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let csv = format!(
        "Seller GSTIN,Buyer GSTIN,Document Type,Document No.,Document Date,Ack No.,Ack Date,IRN,Status,Signed QR Code\n\
         {},{},INV,SI/0001,05/10/2026,112610000002315,2026-10-05 15:18:00,{IRN},ACT,{}\n\
         {},{},INV,SI/0099,05/10/2026,112610000002316,2026-10-05 15:19:00,{IRN},ACT,x.y.z\n",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
        qr("SI/0001", "11800"),
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let rows = ok(api.import_irp_bulk(&csv));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].doc_no, "SI/0001");
    assert_eq!(rows[0].result, Ok(id));
    assert!(
        rows[1]
            .result
            .as_ref()
            .unwrap_err()
            .contains("no sales invoice")
    );
    let irn = ok(api.edoc_status(id)).irn.unwrap();
    assert_eq!(irn.source, IrnSource::BulkResult);
}

// provenance: derived: AckDt 5 Oct 15:18 IST; 23 h 59 min later is within 24 hours.
#[test]
fn an_irn_is_cancelled_within_24_hours() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn(
        id,
        &answer(&response(&qr("SI/0001", "11800"), false)),
        IrnSource::ApiResponse,
    ));
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-10-06 15:17:00 +05:30),
    ));
    let json = ok(api.irn_cancel_json(id, IrnCancelReason::DataEntryMistake, "Wrong rate"));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["Irn"], IRN);
    assert_eq!(v["CnlRsn"], "2");
    assert_eq!(v["CnlRem"], "Wrong rate");
    ok(api.record_irn_cancelled(id, IrnCancelReason::DataEntryMistake, "Wrong rate"));
    let status = ok(api.edoc_status(id));
    assert_eq!(
        status.irn_cancelled_at,
        Some(datetime!(2026-10-06 15:17:00 +05:30))
    );
}

// provenance: derived: 24 h 1 min after AckDt is past the IRP's 24-hour limit.
#[test]
fn an_irn_older_than_24_hours_is_not_cancelled() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn(
        id,
        &answer(&response(&qr("SI/0001", "11800"), false)),
        IrnSource::ApiResponse,
    ));
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-10-06 15:19:00 +05:30),
    ));
    let why = unsupported(api.record_irn_cancelled(id, IrnCancelReason::Others, "Late"));
    assert!(why.contains("24 hours"), "{why}");
    let why = unsupported(api.irn_cancel_json(id, IrnCancelReason::Others, "Late"));
    assert!(why.contains("credit note"), "{why}");
}

// provenance: derived: the IRP refuses to cancel an IRN while its e-way bill is active.
#[test]
fn an_irn_with_an_active_eway_bill_is_not_cancelled() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn(
        id,
        &answer(&response(&qr("SI/0001", "11800"), true)),
        IrnSource::ApiResponse,
    ));
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-10-05 16:00:00 +05:30),
    ));
    let why = unsupported(api.record_irn_cancelled(id, IrnCancelReason::Duplicate, ""));
    assert!(why.contains("e-way bill 191008688443"), "{why}");
}

// provenance: derived: altering the invoice so its value is 23,600.00 (20 Widgets) after the
// IRN was registered for 11,800.00 is a mismatch with the QR code, not a refusal.
#[test]
fn altering_the_invoice_after_the_irn_flags_a_mismatch_with_the_qr_code() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_irn(
        id,
        &answer(&response(&qr("SI/0001", "11800"), false)),
        IrnSource::ApiResponse,
    ));
    let draft = ledgerly_model::Voucher {
        id,
        ..note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 20, 2_000_000)
    };
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some("SI/0001".to_owned().into());
    ok(api.execute(Command::AlterVoucher(v)));
    let status = ok(api.edoc_status(id));
    assert!(status.irn.is_some());
    assert_eq!(status.qr_mismatch.len(), 1, "{:?}", status.qr_mismatch);
    assert!(status.qr_mismatch[0].contains("TotInvVal"));
}

// provenance: derived: an IRN record is GST return work (`Facility::GstReturns`: "2B imports,
// IMS actions, filing records"), so a level that disallows it is refused with the facility's
// words, and the Owner level, which allows everything, records it.
#[test]
fn a_user_whose_level_disallows_gst_return_work_cannot_record_an_irn() {
    use ledgerly_api::security::{Access, Facility, Rule, SecurityLevel};
    use ledgerly_api::{ApiError, Password};
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.save_security_level(&SecurityLevel {
        name: "No GST desk".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![Rule {
            access: Access::FullAccess,
            facility: Facility::GstReturns,
        }],
        allow: Vec::new(),
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Sunil", "No GST desk", &Password::new("s"))
        .unwrap();
    api.create_user("Ravi", "Owner", &Password::new("r"))
        .unwrap();
    api.sign_out();
    api.sign_in("Sunil", &Password::new("s")).unwrap();
    let refused = api.record_irn_manual(
        id,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    );
    match refused {
        Err(ApiError::AccessDenied(why)) => {
            assert!(why.contains("GST return records"), "{why}");
        }
        other => panic!("expected AccessDenied, got {other:?}"),
    }
    api.sign_out();
    api.sign_in("Ravi", &Password::new("r")).unwrap();
    assert!(ok(api.edoc_status(id)).irn.is_none());
    ok(api.record_irn_manual(
        id,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    ));
    assert!(ok(api.edoc_status(id)).irn.is_some());
}

// provenance: derived: GSTN's advisory of 4 November 2026
// (<https://docs.ewaybillgst.gov.in/Documents/ewb_no_14digits_advisory.pdf>, read 2026-12-08):
// e-way bill numbers go from 12 to 14 digits "with effect from 1 January 2027". The e-way bill in
// the IRP's answer is checked as a typed one: a 14-digit number generated before that day is
// refused with the IRN and nothing is stored; one generated from it is recorded; 13 digits is
// neither; 12 digits records (test above).
#[test]
fn the_irp_answers_e_way_bill_number_follows_the_1_january_2027_change() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let signed = qr("SI/0001", "11800");
    let with = |no: &str, dt: &str| {
        response(&signed, true).replace("191008688443", no).replace(
            r#""EwbDt":"2026-10-05 15:18:00""#,
            &format!(r#""EwbDt":"{dt}""#),
        )
    };
    for (no, dt, needle) in [
        ("19100868844321", "2026-12-31 23:59:00", "1 January 2027"),
        ("1910086884432", "2027-01-01 10:00:00", "14-digit"),
    ] {
        let why = unsupported(api.record_irn(id, &answer(&with(no, dt)), IrnSource::ApiResponse));
        assert!(why.contains(needle), "{no}: {why}");
        let status = ok(api.edoc_status(id));
        assert!(status.irn.is_none() && status.ewb.is_none(), "{no}");
    }
    ok(api.record_irn(
        id,
        &answer(&with("19100868844321", "2027-01-01 10:00:00")),
        IrnSource::ApiResponse,
    ));
    assert_eq!(
        ok(api.edoc_status(id)).ewb.unwrap().ewb_no,
        19_100_868_844_321
    );
}
