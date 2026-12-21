//! S23: what the e-Invoice card's forms read from their text (typed-in IRN, IRN cancellation,
//! Part B, e-way bill cancellation and extension).
//!
//! provenance: derived. The formats are the mock's hints (design/mock-v2/index.html, `edocForm`:
//! "IST, as dd-mm-yyyy hh:mm", "0 lets the portal work it out", transport doc. date
//! "dd-mm-yyyy"). IST is UTC+05:30, so 14-11-2026 16:42 IST is 11:12 UTC. The vehicle number's
//! form (upper case, no spaces or hyphens: `KA01AB1234`) is the e-way bill JSON schema's
//! (<https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>, read
//! 2026-11-27). The reason codes are the IRP's `CnlRsn` (1 Duplicate, 2 Data entry mistake,
//! 3 Order cancelled, 4 Others) and the e-way bill system's `cancelRsnCode` (1 Duplicate, 2 Order
//! cancelled, 3 Data entry mistake, 4 Others) and `extnRsnCode` (1, 2, 4, 5, 99), as the API cites
//! them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{TransMode, VehicleType};
use ledgerly_app::screens::report_view::edoc_form::{
    CancelIrnForm, EWB_CANCEL_REASONS, EWB_EXTEND_REASONS, ExtendEwbForm, Field, FormError,
    IRN_REASONS, PartBForm, TypedIrnForm, ist_input,
};
use ledgerly_model::edoc::{EwbCancelReason, EwbExtendReason, IrnCancelReason};
use time::macros::{date, datetime};

#[test]
fn an_ist_time_reads_as_dd_mm_yyyy_hh_mm() {
    assert_eq!(
        ist_input(Field::AckDate, " 14-11-2026 16:42 ").unwrap(),
        datetime!(2026-11-14 11:12 UTC)
    );
}

#[test]
fn an_iso_time_or_a_missing_time_is_refused_not_guessed() {
    for text in [
        "2026-11-14 16:42",
        "14-11-2026",
        "14-11-26 16:42",
        "31-11-2026 10:00",
    ] {
        assert_eq!(
            ist_input(Field::AckDate, text),
            Err(FormError::NotTime(Field::AckDate)),
            "{text}"
        );
    }
    assert_eq!(
        ist_input(Field::AckDate, "  "),
        Err(FormError::Blank(Field::AckDate))
    );
    assert_eq!(
        FormError::NotTime(Field::AckDate).to_string(),
        "Ack Date is not a time as dd-mm-yyyy hh:mm"
    );
}

#[test]
fn a_typed_irn_needs_a_whole_ack_number() {
    let mut form = TypedIrnForm {
        irn: " abc ".to_owned(),
        ack_no: "11261000000231X".to_owned(),
        ack_date: "14-11-2026 16:42".to_owned(),
    };
    assert_eq!(form.read(), Err(FormError::NotNumber(Field::AckNo)));
    form.ack_no = "112610000002315".to_owned();
    let read = form.read().unwrap();
    assert_eq!(read.irn, "abc");
    assert_eq!(read.ack_no, 112_610_000_002_315);
    assert_eq!(read.ack_at, datetime!(2026-11-14 16:42 +05:30));
    form.irn = String::new();
    assert_eq!(form.read(), Err(FormError::Blank(Field::Irn)));
}

#[test]
fn part_b_writes_the_vehicle_as_the_schema_asks_and_an_empty_distance_as_zero() {
    let form = PartBForm {
        vehicle_no: "ka 01-ab 1234".to_owned(),
        transporter_id: " 29aabcs1234q1zp ".to_owned(),
        doc_date: "15-11-2026".to_owned(),
        ..PartBForm::default()
    };
    let t = form.transport().unwrap();
    assert_eq!(t.vehicle_no.as_deref(), Some("KA01AB1234"));
    assert_eq!(t.vehicle_type, Some(VehicleType::Regular));
    assert_eq!(t.mode, Some(TransMode::Road));
    assert_eq!(t.distance_km, 0);
    assert_eq!(t.transporter_id.as_deref(), Some("29AABCS1234Q1ZP"));
    assert_eq!(t.transporter_name, None);
    assert_eq!(t.doc_date, Some(date!(2026 - 11 - 15)));
}

#[test]
fn part_b_without_a_vehicle_has_no_vehicle_type_and_a_bad_distance_is_refused() {
    let form = PartBForm {
        mode: TransMode::Rail,
        distance: "142".to_owned(),
        doc_no: "RR-4471".to_owned(),
        ..PartBForm::default()
    };
    let t = form.transport().unwrap();
    assert_eq!(t.vehicle_no, None);
    assert_eq!(t.vehicle_type, None);
    assert_eq!(t.distance_km, 142);
    let bad = PartBForm {
        distance: "about 140".to_owned(),
        ..PartBForm::default()
    };
    assert_eq!(bad.transport(), Err(FormError::NotNumber(Field::Distance)));
}

#[test]
fn the_reason_lists_give_the_codes_the_portals_take() {
    let irn: Vec<&str> = IRN_REASONS.iter().map(|r| r.code()).collect();
    assert_eq!(irn, ["1", "2", "3", "4"]);
    assert_eq!(IRN_REASONS[1], IrnCancelReason::DataEntryMistake);
    let ewb: Vec<u8> = EWB_CANCEL_REASONS.iter().map(|r| r.code()).collect();
    assert_eq!(ewb, [1, 2, 3, 4]);
    assert_eq!(EWB_CANCEL_REASONS[2], EwbCancelReason::DataEntryMistake);
    let ext: Vec<u8> = EWB_EXTEND_REASONS.iter().map(|r| r.code()).collect();
    assert_eq!(ext, [1, 2, 4, 5, 99]);
    assert_eq!(EWB_EXTEND_REASONS[1].label(), "Law and order situation");
}

#[test]
fn a_cancellation_needs_a_reason() {
    let form = CancelIrnForm {
        reason: None,
        remark: "Wrong rate".to_owned(),
    };
    assert_eq!(form.read(), Err(FormError::NoReason));
}

#[test]
fn an_extension_reads_its_place_distance_and_new_validity() {
    let mut form = ExtendEwbForm {
        reason: Some(EwbExtendReason::Transshipment),
        remark: " Truck changed at Hubballi ".to_owned(),
        from_place: "Hubballi".to_owned(),
        remaining_km: "120".to_owned(),
        original_km: String::new(),
        valid_until: "16-11-2026 23:59".to_owned(),
    };
    let e = form.read().unwrap();
    assert_eq!(e.reason, EwbExtendReason::Transshipment);
    assert_eq!(e.remark, "Truck changed at Hubballi");
    assert_eq!(e.remaining_km, 120);
    assert_eq!(e.valid_until, datetime!(2026-11-16 23:59 +05:30));
    form.remaining_km = String::new();
    assert_eq!(form.read(), Err(FormError::Blank(Field::RemainingKm)));
    form.from_place = " ".to_owned();
    assert_eq!(form.read(), Err(FormError::Blank(Field::FromPlace)));
}
