//! Round s110: the distance an e-way bill was generated with is kept, and an extension is checked
//! against it.
//!
//! Source: "This error occurs when the Remaining Distance entered while extending the e-Way Bill
//! exceeds the Actual Distance specified during the original e-Way Bill generation"
//! (<https://help.tallysolutions.com/ewb-extension-distance-error/>, "Remaining Distance Can not be
//! greater than Actual Distance", read 2026-12-21).
//!
//! provenance: derived. The bill is valid until 6 Oct 2026 23:59 IST; the clock stands at 16:00
//! that day, inside the 8 hours before the validity ends (7 hours 59 minutes are left).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, EwbExtension, parse_ewb_response};
use ledgerly_core::{Clock, Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::{EwbExtendReason, EwbRecord};
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};
use time::OffsetDateTime;
use time::macros::datetime;

const RESPONSE: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#;
const NEAR_EXPIRY: OffsetDateTime = datetime!(2026-10-06 16:00:00 +05:30);
const FIRST_END: OffsetDateTime = datetime!(2026-10-07 23:59:00 +05:30);

fn refused(out: Result<Outcome<()>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

fn billed(api: &mut Api, distance_km: Option<u32>) -> VoucherId {
    let id = save_note(
        api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let answer = parse_ewb_response(RESPONSE).unwrap();
    ok(api.record_ewb_with_distance(id, &answer, distance_km));
    api.set_clock(Clock::Fixed(NEAR_EXPIRY));
    id
}

fn extension(remaining_km: u32, original_km: Option<u32>, until: OffsetDateTime) -> EwbExtension {
    EwbExtension {
        reason: EwbExtendReason::Accident,
        remark: "Truck broke down".to_owned(),
        from_place: "Hassan".to_owned(),
        remaining_km,
        original_km,
        valid_until: until,
    }
}

#[test]
fn a_remaining_distance_above_the_kept_one_is_refused_and_an_equal_one_is_not() {
    let (_dir, mut api) = company_file();
    let id = billed(&mut api, Some(120));
    assert_eq!(ok(api.edoc_status(id)).ewb_distance_km, Some(120));
    let why = refused(api.record_ewb_extension(id, &extension(121, None, FIRST_END)));
    assert!(why.contains("121 km") && why.contains("120 km"), "{why}");
    assert_eq!(ok(api.edoc_status(id)).ewb.unwrap().extensions, 0);
    ok(api.record_ewb_extension(id, &extension(120, None, FIRST_END)));
    let status = ok(api.edoc_status(id));
    assert_eq!(status.ewb.unwrap().extensions, 1);
    assert_eq!(status.ewb_distance_km, Some(120));
}

#[test]
fn a_distance_given_with_an_extension_is_kept_for_the_next_one() {
    let (_dir, mut api) = company_file();
    let id = billed(&mut api, None);
    let why = refused(api.record_ewb_extension(id, &extension(101, Some(100), FIRST_END)));
    assert!(why.contains("100 km"), "{why}");
    ok(api.record_ewb_extension(id, &extension(80, Some(100), FIRST_END)));
    // A day later, near the new end; no distance is given this time.
    api.set_clock(Clock::Fixed(datetime!(2026-10-07 16:00:00 +05:30)));
    let next = datetime!(2026-10-08 23:59:00 +05:30);
    let why = refused(api.record_ewb_extension(id, &extension(101, None, next)));
    assert!(why.contains("100 km"), "{why}");
    ok(api.record_ewb_extension(id, &extension(40, None, next)));
}

#[test]
fn an_unknown_distance_checks_nothing_and_zero_is_not_a_distance() {
    let (_dir, mut api) = company_file();
    let id = billed(&mut api, None);
    let why = refused(api.record_ewb_extension(id, &extension(80, Some(0), FIRST_END)));
    assert!(why.contains("0 km"), "{why}");
    ok(api.record_ewb_extension(id, &extension(3000, None, FIRST_END)));
    assert_eq!(ok(api.edoc_status(id)).ewb_distance_km, None);
}

// A record written before the distance was kept reads back, and writes the same text again, so the
// hash chain of an older company file stands.
#[test]
fn an_older_record_reads_and_writes_unchanged() {
    let at = datetime!(2026-10-05 15:18:00 +05:30);
    let old = serde_json::json!({
        "ewb_no": 191_008_688_443_u64,
        "generated_at": at,
        "valid_until": null,
    });
    let record: EwbRecord = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(record.distance_km, None);
    assert_eq!(serde_json::to_value(&record).unwrap(), old);
}
