//! Round s25: a sales voucher keeps the Price Level chosen on it (the sales with price list page,
//! <https://help.tallysolutions.com/sales-with-price-list/>, read 2026-11-29: the invoice's price
//! level is selected on the voucher, defaulting from the party). `Voucher.price_level` is new. A
//! company file written before it must still open: its voucher records keep their bytes and
//! record hashes, and decode with no level.
//!
//! Provenance: `OLD_VOUCHER_CBOR` and `OLD_VOUCHER_HASH` are the canonical CBOR of the event below
//! and its record hash with the fixed meta, taken from the tree before the change (observed: this
//! test was first run there, on branch s25/inventory after commit 945192fa, with the constants
//! empty, and printed them). They are not produced by the new code.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, EventSeq, LedgerId, Month, OffsetDateTime, UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{Voucher, VoucherMode, VoucherStatus};
use ledgerly_store::commit::record_hash;
use ledgerly_store::{Actor, AuditMeta, Event};

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: Some("test".to_owned()),
        app_version: "0.0.0-test".to_owned(),
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

const OLD_VOUCHER_CBOR: &str = "a16d566f7563686572506f73746564b46269640767747970655f696403666e756d626572613166736572696573f66464617465821907ea18796b737570706c795f64617465f66c7061796d656e745f64617465f66673746174757367526567756c6172646d6f64656b4974656d496e766f69636565706172747918286f706c6163655f6f665f737570706c79f66e726576657273655f636861726765f4697265666572656e6365f66e7265666572656e63655f64617465f6696e6172726174696f6e606c6c65646765725f6c696e6573806f696e76656e746f72795f6c696e65738063677374f66574616c6c79f6656578747261a0";
const OLD_VOUCHER_HASH: &str = "eb24b2bd05c99f154370e8e4ffca79da5e17e55fb07e4805de85982b58e92320";

fn sale() -> Voucher {
    Voucher {
        id: VoucherId(7),
        type_id: VoucherTypeId(3),
        number: Some("1".to_owned().into()),
        series: None,
        date: Date::from_calendar_date(2026, Month::May, 1).unwrap(),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(LedgerId(40)),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

#[test]
fn an_old_voucher_record_keeps_its_bytes_and_record_hash() {
    let event = Event::VoucherPosted(sale());
    let mut bytes = Vec::new();
    ciborium::into_writer(&event, &mut bytes).unwrap();
    let h = record_hash(EventSeq(1), &[0u8; 32], &meta(), &event).unwrap();
    assert_eq!(
        (hex(&bytes).as_str(), hex(&h).as_str()),
        (OLD_VOUCHER_CBOR, OLD_VOUCHER_HASH)
    );
}

#[test]
fn an_old_voucher_record_decodes_with_no_price_level() {
    let event: Event = ciborium::from_reader(unhex(OLD_VOUCHER_CBOR).as_slice()).unwrap();
    assert_eq!(event, Event::VoucherPosted(sale()));
}

#[test]
fn a_voucher_keeps_its_price_level_through_the_record() {
    let v = Voucher {
        price_level: Some("Wholesale".into()),
        ..sale()
    };
    let event = Event::VoucherPosted(v);
    let mut bytes = Vec::new();
    ciborium::into_writer(&event, &mut bytes).unwrap();
    assert_ne!(hex(&bytes), OLD_VOUCHER_CBOR);
    let back: Event = ciborium::from_reader(bytes.as_slice()).unwrap();
    assert_eq!(back, event);
}

/// `Voucher.additional_costs` (round s25, the manufacturing journal's additional cost) is newer
/// still: the old record above was written before it too, so the two tests above also show that
/// an empty list leaves the bytes alone. A list round-trips.
#[test]
fn a_voucher_keeps_its_additional_costs_through_the_record() {
    let v = Voucher {
        additional_costs: vec![ledgerly_model::AdditionalCost {
            ledger: LedgerId(41),
            amount: ledgerly_core::Paise::new(10_000),
        }]
        .into(),
        ..sale()
    };
    let event = Event::VoucherPosted(v);
    let mut bytes = Vec::new();
    ciborium::into_writer(&event, &mut bytes).unwrap();
    assert_ne!(hex(&bytes), OLD_VOUCHER_CBOR);
    let back: Event = ciborium::from_reader(bytes.as_slice()).unwrap();
    assert_eq!(back, event);
}
