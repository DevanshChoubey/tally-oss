//! Round s26: `Voucher.forex` (amounts in a foreign currency) and the currency masters are new. A
//! company file written before them must still open: its voucher records keep their bytes and
//! record hashes, and decode with no foreign amount.
//!
//! Provenance: `OLD_VOUCHER_CBOR` and `OLD_VOUCHER_HASH` are the canonical CBOR of the event below
//! and its record hash with the fixed meta, observed on branch s25/inventory after commit
//! 945192fa (before `price_level`, `additional_costs` and `forex` existed) and recorded in
//! `s25_voucher_level_compat.rs`. They are not produced by the new code.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CurrencyId, Date, Decimal, EventSeq, LedgerId, Month, OffsetDateTime, Rate, UserId, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    Currency, ForexAmount, ForexTarget, LedgerCurrency, LineForex, MasterSnapshot, RateOfExchange,
    Voucher, VoucherMode, VoucherStatus,
};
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
        additional_costs: Vec::new().into(),
        forex: Vec::new().into(),
    }
}

fn cbor(event: &Event) -> Vec<u8> {
    let mut bytes = Vec::new();
    ciborium::into_writer(event, &mut bytes).unwrap();
    bytes
}

#[test]
fn an_old_voucher_record_keeps_its_bytes_and_hash_with_no_foreign_amount() {
    let event = Event::VoucherPosted(sale());
    let h = record_hash(EventSeq(1), &[0u8; 32], &meta(), &event).unwrap();
    assert_eq!(
        (hex(&cbor(&event)).as_str(), hex(&h).as_str()),
        (OLD_VOUCHER_CBOR, OLD_VOUCHER_HASH)
    );
}

#[test]
fn an_old_voucher_record_decodes_with_no_foreign_amount() {
    let event: Event = ciborium::from_reader(unhex(OLD_VOUCHER_CBOR).as_slice()).unwrap();
    let Event::VoucherPosted(v) = &event else {
        panic!("expected a voucher, got {event:?}");
    };
    assert_eq!(v.forex, Vec::new());
    assert_eq!(cbor(&event), unhex(OLD_VOUCHER_CBOR));
}

fn usd() -> ForexAmount {
    ForexAmount {
        currency: CurrencyId(1),
        amount: Decimal::new(10_000, 2),
        rate: Rate(Decimal::new(90, 0)),
    }
}

#[test]
fn a_voucher_keeps_its_foreign_amounts_through_the_record() {
    let v = Voucher {
        forex: vec![
            LineForex {
                target: ForexTarget::Line(0),
                amount: usd(),
            },
            LineForex {
                target: ForexTarget::Bill(0, 0),
                amount: usd(),
            },
        ]
        .into(),
        ..sale()
    };
    let event = Event::VoucherPosted(v);
    let bytes = cbor(&event);
    assert_ne!(hex(&bytes), OLD_VOUCHER_CBOR);
    let back: Event = ciborium::from_reader(bytes.as_slice()).unwrap();
    assert_eq!(back, event);
}

#[test]
fn a_currency_and_a_ledger_currency_round_trip_through_the_record() {
    let c = Currency {
        id: CurrencyId(1),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: true,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: vec![RateOfExchange {
            date: Date::from_calendar_date(2021, Month::May, 2).unwrap(),
            standard: Some(Rate(Decimal::new(7416, 2))),
            selling: None,
            buying: None,
            tt_buying: None,
        }],
        tally: None,
    };
    for event in [
        Event::MasterCreated(MasterSnapshot::Currency(c)),
        Event::MasterCreated(MasterSnapshot::LedgerCurrency(LedgerCurrency {
            ledger: LedgerId(31),
            currency: CurrencyId(1),
            opening: Some(usd()),
        })),
    ] {
        let back: Event = ciborium::from_reader(cbor(&event).as_slice()).unwrap();
        assert_eq!(back, event);
    }
}

fn opening_bills() -> ledgerly_model::OpeningBills {
    ledgerly_model::OpeningBills {
        ledger: LedgerId(40),
        bills: vec![
            ledgerly_model::OpeningBill {
                name: "EXP/101".to_owned(),
                date: Date::from_calendar_date(2026, Month::February, 10).unwrap(),
                due_date: Some(Date::from_calendar_date(2026, Month::March, 12).unwrap()),
                amount: ledgerly_core::SignedAmount::dr(ledgerly_core::Paise::new(900_000)),
                forex: Some(usd()),
            },
            ledgerly_model::OpeningBill {
                name: "OLD/7".to_owned(),
                date: Date::from_calendar_date(2026, Month::March, 1).unwrap(),
                due_date: None,
                amount: ledgerly_core::SignedAmount::cr(ledgerly_core::Paise::new(50_000)),
                forex: None,
            },
        ],
    }
}

#[test]
fn opening_bills_round_trip_through_the_record() {
    for event in [
        Event::MasterCreated(MasterSnapshot::OpeningBills(opening_bills())),
        Event::MasterDeleted(MasterSnapshot::OpeningBills(opening_bills())),
    ] {
        let back: Event = ciborium::from_reader(cbor(&event).as_slice()).unwrap();
        assert_eq!(back, event);
    }
}

#[test]
fn a_bill_in_rupees_with_no_due_date_writes_no_foreign_amount_or_due_date() {
    let mut rupee = opening_bills();
    rupee.bills.remove(0);
    let bytes = cbor(&Event::MasterCreated(MasterSnapshot::OpeningBills(rupee)));
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains("forex") && !text.contains("due_date"),
        "{text}"
    );
}

#[test]
fn masters_with_no_opening_bills_write_no_opening_bills_and_read_back_without_them() {
    let mut bytes = Vec::new();
    ciborium::into_writer(&ledgerly_model::Masters::default(), &mut bytes).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("opening_bills"));
    let back: ledgerly_model::Masters = ciborium::from_reader(bytes.as_slice()).unwrap();
    assert!(back.opening_bills.is_empty());
}

/// The Journal voucher type's class for forex gain/loss adjustments (round s26), stored beside the
/// voucher type so a voucher type record written before it keeps its bytes.
fn voucher_classes() -> ledgerly_model::VoucherClasses {
    ledgerly_model::VoucherClasses {
        voucher_type: VoucherTypeId(6),
        classes: vec![ledgerly_model::VoucherClass {
            name: "Forex Gain Or Loss".to_owned(),
            forex_gain_loss: Some(LedgerId(41)),
        }],
    }
}

#[test]
fn voucher_classes_round_trip_through_the_record() {
    for event in [
        Event::MasterCreated(MasterSnapshot::VoucherClasses(voucher_classes())),
        Event::MasterDeleted(MasterSnapshot::VoucherClasses(voucher_classes())),
    ] {
        let back: Event = ciborium::from_reader(cbor(&event).as_slice()).unwrap();
        assert_eq!(back, event);
    }
}

/// Seen failing (2026-11-30) against a mutation that dropped `skip_serializing_if` from
/// `Masters.voucher_classes`: the bytes then held `voucher_classes`, so a company's masters
/// snapshot written by this round would differ from one written before it.
#[test]
fn masters_with_no_voucher_classes_write_no_voucher_classes_and_read_back_without_them() {
    let mut bytes = Vec::new();
    ciborium::into_writer(&ledgerly_model::Masters::default(), &mut bytes).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("voucher_classes"));
    let back: ledgerly_model::Masters = ciborium::from_reader(bytes.as_slice()).unwrap();
    assert!(back.voucher_classes.is_empty());
}
