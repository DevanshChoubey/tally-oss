//! S23: e-way bills of sales invoices (JSON, or Part B inside the e-invoice) and the records of
//! their numbers, extensions and cancellations.
//!
//! Sources (read 2026-11-27, <https://docs.ewaybillgst.gov.in/apidocs/version1.03/>): the
//! Generate E-way Bill request fields (`docType`, `docNo`, `fromGstin`, `toGstin`,
//! `totalValue`, `cgstValue`, `transMode`, `transDistance`, `vehicleNo`, `itemList[].hsnCode`,
//! `cgstRate`) and response (`ewayBillNo`, `ewayBillDate`, `validUpto` as "dd/mm/yyyy hh:mm:ss
//! AM"); the rule that an e-invoice's e-way bill is generated with the IRN; Cancel (within 24
//! hours); Extend Validity (from 8 hours before to 8 hours after expiry).
//!
//! The invoice is SI/0001 of 5 Oct 2026: 10 Widgets (HSN 8501) for Rs 10,000.00 at 18 per cent
//! intra-state, CGST 9% 900.00, SGST 9% 900.00, value 11,800.00 (derived in
//! `s23_einvoice_notes.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, ApiError, EwbTransport, TransMode, VehicleType, parse_ewb_response, portal_time,
};
use ledgerly_core::{Clock, Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::{EwbCancelReason, EwbExtendReason};
use s23_fixture::{COMPANY, KA_BUYER, company_file, gstin_of, note_of, ok, save_note};
use serde_json::Value;
use time::macros::{date, datetime};

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

fn sold(api: &mut Api) -> VoucherId {
    save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    )
}

fn unsupported<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

const RESPONSE: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#;

// provenance: derived: the request fields as the generate page names them; amounts from the
// module docs.
#[test]
fn a_sales_invoice_writes_part_a_and_part_b() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let json = ok(api.eway_bill_json(id, &road()));
    let v: Value = serde_json::from_str(&json).unwrap();
    let bill = &v["billLists"][0];
    assert_eq!(bill["docType"], "INV");
    assert_eq!(bill["docNo"], "SI/0001");
    assert_eq!(bill["docDate"], "05/10/2026");
    assert_eq!(bill["fromGstin"], gstin_of(COMPANY).as_str());
    assert_eq!(bill["toGstin"], gstin_of("29FGHIJ5678K1Z").as_str());
    assert!(json.contains("\"totalValue\":10000.00"), "{json}");
    assert!(json.contains("\"cgstValue\":900.00"), "{json}");
    assert!(json.contains("\"sgstValue\":900.00"), "{json}");
    assert!(json.contains("\"totInvValue\":11800.00"), "{json}");
    assert_eq!(bill["transMode"].to_string(), "1");
    assert_eq!(bill["transDistance"], "120");
    assert_eq!(bill["vehicleNo"], "KA01AB1234");
    let item = &bill["itemList"][0];
    assert_eq!(item["hsnCode"].to_string(), "8501");
    assert_eq!(item["cgstRate"].to_string(), "9");
    assert_eq!(item["sgstRate"].to_string(), "9");
    assert_eq!(item["igstRate"].to_string(), "0");
}

// provenance: derived: a supplier issuing e-invoices generates the e-way bill with the IRN, so
// the standalone JSON is refused and the e-invoice carries EwbDtls (Distance 120, VehNo).
#[test]
fn an_e_invoice_carries_its_e_way_bill_in_ewb_details() {
    let (_dir, mut api) = company_file();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    let id = sold(&mut api);
    let why = unsupported(api.eway_bill_json(id, &road()));
    assert!(why.contains("EwbDtls"), "{why}");
    let json = ok(api.einvoice_json_with_ewb(id, &road()));
    let v: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["EwbDtls"]["Distance"], 120);
    assert_eq!(v["EwbDtls"]["VehNo"], "KA01AB1234");
    assert_eq!(v["EwbDtls"]["TransMode"], "1");
}

// provenance: derived: 03:18:00 PM IST is 15:18 +05:30.
#[test]
fn the_generate_response_is_read_in_ist() {
    let a = parse_ewb_response(RESPONSE).unwrap();
    assert_eq!(a.ewb_no, 191_008_688_443);
    assert_eq!(a.generated_at, datetime!(2026-10-05 15:18:00 +05:30));
    assert_eq!(a.valid_until, Some(datetime!(2026-10-06 23:59:00 +05:30)));
    assert_eq!(
        portal_time("05/10/2026 12:05:00 AM"),
        Some(datetime!(2026-10-05 00:05:00 +05:30))
    );
}

#[test]
fn an_e_way_bill_number_is_recorded_and_cancelled_within_24_hours() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_ewb(id, &parse_ewb_response(RESPONSE).unwrap()));
    let ewb = ok(api.edoc_status(id)).ewb.unwrap();
    assert_eq!(ewb.ewb_no, 191_008_688_443);
    api.set_clock(Clock::Fixed(datetime!(2026-10-06 15:19:00 +05:30)));
    let why = unsupported(api.record_ewb_cancelled(id, EwbCancelReason::Duplicate, ""));
    assert!(why.contains("24 hours"), "{why}");
    api.set_clock(Clock::Fixed(datetime!(2026-10-06 15:17:00 +05:30)));
    ok(api.record_ewb_cancelled(id, EwbCancelReason::OrderCancelled, "Order cancelled"));
    let ewb = ok(api.edoc_status(id)).ewb.unwrap();
    assert_eq!(
        ewb.cancelled_at,
        Some(datetime!(2026-10-06 15:17:00 +05:30))
    );
}

// provenance: derived: validity ends 6 Oct 23:59 IST; 15:58 is more than 8 hours before, 16:00
// is within the window.
#[test]
fn an_e_way_bill_is_extended_only_near_its_expiry() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    ok(api.record_ewb(id, &parse_ewb_response(RESPONSE).unwrap()));
    let new_end = datetime!(2026-10-07 23:59:00 +05:30);
    api.set_clock(Clock::Fixed(datetime!(2026-10-06 15:58:00 +05:30)));
    let why = unsupported(api.record_ewb_extended(
        id,
        EwbExtendReason::Accident,
        "Truck broke down",
        "Hassan",
        80,
        new_end,
    ));
    assert!(why.contains("8 hours"), "{why}");
    api.set_clock(Clock::Fixed(datetime!(2026-10-06 16:00:00 +05:30)));
    ok(api.record_ewb_extended(
        id,
        EwbExtendReason::Accident,
        "Truck broke down",
        "Hassan",
        80,
        new_end,
    ));
    let ewb = ok(api.edoc_status(id)).ewb.unwrap();
    assert_eq!(ewb.valid_until, Some(new_end));
    assert_eq!(ewb.extensions, 1);
}

// provenance: derived: an e-way bill number is 12 digits.
#[test]
fn an_e_way_bill_number_that_is_not_12_digits_is_refused() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let mut a = parse_ewb_response(RESPONSE).unwrap();
    a.ewb_no = 12345;
    let why = unsupported(api.record_ewb(id, &a));
    assert!(why.contains("12-digit"), "{why}");
}

// provenance: derived: Part B goes where the e-way bill is generated: with the IRN (EwbDtls of
// the e-invoice) when the company issues e-invoices for the invoice, else the e-way bill JSON
// (the two tests above).
#[test]
fn part_b_goes_into_the_e_invoice_or_the_e_way_bill_json() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    match ok(api.part_b_json(id, &road())) {
        ledgerly_api::PartBJson::EwayBill(json) => assert!(json.contains("billLists"), "{json}"),
        other @ ledgerly_api::PartBJson::EInvoice(_) => {
            panic!("expected the e-way bill, got {other:?}")
        }
    }
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    match ok(api.part_b_json(id, &road())) {
        ledgerly_api::PartBJson::EInvoice(json) => assert!(json.contains("EwbDtls"), "{json}"),
        other @ ledgerly_api::PartBJson::EwayBill(_) => {
            panic!("expected the e-invoice, got {other:?}")
        }
    }
}

// provenance: derived: GSTN's advisory "Revision in E-Way Bill and Consolidated E-Way Bill
// Numbering Formats w.e.f. 1 January 2027" of 4 November 2026
// (<https://docs.ewaybillgst.gov.in/Documents/ewb_no_14digits_advisory.pdf>, read 2026-12-08): the
// e-way bill number goes from 12 digits to 14 "with effect from 1 January 2027". A 14-digit
// number generated before that day (IST) is refused naming the date; one generated from it is
// recorded; 12-digit numbers keep recording, before and after; 13 digits is neither.
#[test]
fn a_14_digit_e_way_bill_number_records_from_1_january_2027() {
    let (_dir, mut api) = company_file();
    let id = sold(&mut api);
    let mut a = parse_ewb_response(RESPONSE).unwrap();
    a.ewb_no = 19_100_868_844_321;
    a.generated_at = datetime!(2026-12-31 23:59:00 +05:30);
    a.valid_until = None;
    let why = unsupported(api.record_ewb(id, &a));
    assert!(why.contains("1 January 2027"), "{why}");
    assert!(ok(api.edoc_status(id)).ewb.is_none());
    a.ewb_no = 1_910_086_884_432;
    a.generated_at = datetime!(2027-01-01 00:00:00 +05:30);
    let why = unsupported(api.record_ewb(id, &a));
    assert!(why.contains("14-digit"), "{why}");
    a.ewb_no = 19_100_868_844_321;
    ok(api.record_ewb(id, &a));
    assert_eq!(
        ok(api.edoc_status(id)).ewb.unwrap().ewb_no,
        19_100_868_844_321
    );
    let (_dir2, mut api2) = company_file();
    let other = sold(&mut api2);
    a.ewb_no = 191_008_688_443;
    a.generated_at = datetime!(2027-01-02 10:00:00 +05:30);
    ok(api2.record_ewb(other, &a));
    assert_eq!(
        ok(api2.edoc_status(other)).ewb.unwrap().ewb_no,
        191_008_688_443
    );
}
