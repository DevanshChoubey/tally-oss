//! Round s65: a voucher's rarely used fields (its series, supply and payment dates, price level,
//! additional costs, foreign currency amounts and unknown imported fields) are held together
//! behind one pointer, null while all are empty. That must not change a byte of the stored form:
//! each field is still written under its own name, in its own place, and a record without the
//! fields that may be left out reads back as before. A record hash is SHA-256 over the canonical
//! CBOR of `(seq, prev_hash, meta, event)` (`ledgerly_store::commit` module doc), so an unchanged
//! hash means unchanged bytes.
//!
//! The vouchers are read from JSON, so this file builds against the layouts before and after the
//! change and ran unchanged on both.
//!
//! Provenance: `observed`. `AT_C2323FD4_*` are the record hashes of the three events below, and
//! `DEBUG_C2323FD4_ALL_SET` the debug form of the third, printed by this test when it was first
//! run on the tree of commit c2323fd4 (before round s65 moved the fields), on 2026-12-08. They are
//! not produced by the new code.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{EventSeq, OffsetDateTime, UserId};
use ledgerly_model::Voucher;
use ledgerly_store::commit::record_hash;
use ledgerly_store::{Actor, AuditMeta, Event};

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

/// A two-line payment with every rarely used field empty, and without the three fields a stored
/// voucher may leave out (`price_level`, `additional_costs`, `forex`).
const PLAIN: &str = r#"{"id":1,"type_id":5,"number":"PY/1","series":null,"date":[2026,316],"supply_date":null,"payment_date":null,"status":"Regular","mode":"AsVoucher","party":null,"place_of_supply":null,"reverse_charge":false,"reference":null,"reference_date":null,"narration":"City Power","ledger_lines":[{"ledger":2,"amount":{"amount":1486000,"side":"Dr"},"bills":[],"cost":[],"bank":null},{"ledger":1,"amount":{"amount":1486000,"side":"Cr"},"bills":[],"cost":[],"bank":null}],"inventory_lines":[],"gst":null,"tally":null,"extra":{}}"#;

/// A one-line voucher with only its series set.
const SERIES_ONLY: &str = r#"{"id":2,"type_id":5,"number":"PY/2","series":"Main","date":[2026,317],"supply_date":null,"payment_date":null,"status":"Regular","mode":"AsVoucher","party":null,"place_of_supply":null,"reverse_charge":false,"reference":null,"reference_date":null,"narration":"","ledger_lines":[{"ledger":2,"amount":{"amount":500,"side":"Dr"},"bills":[],"cost":[],"bank":null}],"inventory_lines":[],"gst":null,"tally":null,"extra":{}}"#;

/// A three-line voucher with every rarely used field set.
const ALL_SET: &str = r#"{"id":3,"type_id":7,"number":"SL/3","series":"Export","date":[2026,318],"supply_date":[2026,310],"payment_date":[2026,320],"status":"Regular","mode":"AsVoucher","party":4,"place_of_supply":null,"reverse_charge":false,"reference":"INV-7","reference_date":[2026,300],"narration":"Shipment","ledger_lines":[{"ledger":4,"amount":{"amount":1040625,"side":"Dr"},"bills":[],"cost":[],"bank":null},{"ledger":8,"amount":{"amount":1015625,"side":"Cr"},"bills":[],"cost":[],"bank":null},{"ledger":9,"amount":{"amount":25000,"side":"Cr"},"bills":[],"cost":[],"bank":null}],"inventory_lines":[],"gst":null,"tally":null,"extra":{"PERSISTEDVIEW":"Accounting Voucher View","VCHENTRYMODE":"As Voucher"},"price_level":"Wholesale","additional_costs":[{"ledger":9,"amount":25000}],"forex":[{"target":{"Line":0},"amount":{"currency":2,"amount":"125.00","rate":"83.25"}}]}"#;

fn read(json: &str) -> Voucher {
    serde_json::from_str(json).unwrap()
}

fn hex(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

const AT_C2323FD4_PLAIN: &str = "19c19cdd9150b39d73735a42b929c289627a354ee3793179817f87f7497fb1f9";
const AT_C2323FD4_SERIES_ONLY: &str =
    "c7d629c2470f9c5e973e2cb52a635377bfc3a6446e2859b90ae0709fbd6fdd4b";
const AT_C2323FD4_ALL_SET: &str =
    "e96639e9124f112e0111716bfbd17c415c80fe97f5819f98d56b1875b0b13802";

#[test]
fn a_voucher_keeps_its_record_hash_with_none_one_or_all_of_its_rare_fields() {
    let prev = [0u8; 32];
    let a = record_hash(
        EventSeq(1),
        &prev,
        &meta(),
        &Event::VoucherPosted(read(PLAIN)),
    )
    .unwrap();
    let b = record_hash(
        EventSeq(2),
        &a,
        &meta(),
        &Event::VoucherPosted(read(SERIES_ONLY)),
    )
    .unwrap();
    let c = record_hash(
        EventSeq(3),
        &b,
        &meta(),
        &Event::VoucherPosted(read(ALL_SET)),
    )
    .unwrap();
    assert_eq!(hex(&a), AT_C2323FD4_PLAIN);
    assert_eq!(hex(&b), AT_C2323FD4_SERIES_ONLY);
    assert_eq!(hex(&c), AT_C2323FD4_ALL_SET);
}

#[test]
fn a_voucher_writes_back_the_json_it_was_read_from() {
    for json in [PLAIN, SERIES_ONLY, ALL_SET] {
        let written = serde_json::to_value(read(json)).unwrap();
        let given: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(written, given);
    }
}

#[test]
fn a_stored_voucher_reads_back_unchanged_with_none_one_or_all_of_its_rare_fields() {
    for json in [PLAIN, SERIES_ONLY, ALL_SET] {
        let v = read(json);
        let mut bytes = Vec::new();
        ciborium::into_writer(&v, &mut bytes).unwrap();
        let back: Voucher = ciborium::from_reader(bytes.as_slice()).unwrap();
        let mut again = Vec::new();
        ciborium::into_writer(&back, &mut again).unwrap();
        assert_eq!(back, v);
        assert_eq!(again, bytes);
        assert_eq!(format!("{back:?}"), format!("{v:?}"));
    }
}

/// How a voucher prints for debugging is part of what the bench digests compare, so it is kept
/// too: field by field, in the order the fields had before round s65.
const DEBUG_C2323FD4_ALL_SET: &str = r#"Voucher { id: VoucherId(3), type_id: VoucherTypeId(7), number: Some("SL/3"), series: Some("Export"), date: 2026-11-14, supply_date: Some(2026-11-06), payment_date: Some(2026-11-16), status: Regular, mode: AsVoucher, party: Some(LedgerId(4)), place_of_supply: None, reverse_charge: false, reference: Some("INV-7"), reference_date: Some(2026-10-27), narration: "Shipment", ledger_lines: [LedgerLine { ledger: LedgerId(4), amount: SignedAmount { amount: Paise(1040625), side: Dr }, bills: [], cost: [], bank: None, ineligible_itc: None }, LedgerLine { ledger: LedgerId(8), amount: SignedAmount { amount: Paise(1015625), side: Cr }, bills: [], cost: [], bank: None, ineligible_itc: None }, LedgerLine { ledger: LedgerId(9), amount: SignedAmount { amount: Paise(25000), side: Cr }, bills: [], cost: [], bank: None, ineligible_itc: None }], inventory_lines: [], gst: None, tally: None, extra: {"PERSISTEDVIEW": "Accounting Voucher View", "VCHENTRYMODE": "As Voucher"}, price_level: Some("Wholesale"), additional_costs: [AdditionalCost { ledger: LedgerId(9), amount: Paise(25000) }], forex: [LineForex { target: Line(0), amount: ForexAmount { currency: CurrencyId(2), amount: 125.00, rate: Rate(83.25) } }] }"#;

#[test]
fn a_voucher_prints_its_rare_fields_in_their_old_places() {
    assert_eq!(format!("{:?}", read(ALL_SET)), DEBUG_C2323FD4_ALL_SET);
}

// derived: a voucher with a day of acceptance (round s110) writes it under its own name, as a year
// and a day of the year (2026-11-10 is day 304 + 10 = 314), and reads it back; the vouchers above,
// which have none, write no such name and so keep their hashes.
#[test]
fn a_day_of_acceptance_is_written_only_when_set_and_reads_back() {
    let mut v = read(PLAIN);
    v.rare.acceptance_date = Some(time::macros::date!(2026 - 11 - 10));
    let written = serde_json::to_value(&v).unwrap();
    assert_eq!(
        written.get("acceptance_date"),
        Some(&serde_json::json!([2026, 314]))
    );
    assert_eq!(serde_json::from_value::<Voucher>(written).unwrap(), v);
    let plain = serde_json::to_value(read(PLAIN)).unwrap();
    assert_eq!(plain.get("acceptance_date"), None);
}
