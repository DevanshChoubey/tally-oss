//! Round s65: a ledger line's bank details and its invoice-level input-credit choice are held
//! together behind one pointer, null while both are empty. That must not change a byte of the
//! stored form: both are still written under their own names, in their own places, the choice left
//! out while unset, and a record without it reads back as before. A record hash is SHA-256 over the
//! canonical CBOR of `(seq, prev_hash, meta, event)` (`ledgerly_store::commit` module doc), so an
//! unchanged hash means unchanged bytes.
//!
//! The voucher is read from JSON, so this file builds against the layouts before and after the
//! change and ran unchanged on both.
//!
//! Provenance: `observed`. `AT_A1B46ED8` is the record hash of the event below and
//! `DEBUG_A1B46ED8` the voucher's debug form, printed by this test when it was first run on the
//! tree of commit a1b46ed8 (before round s65 moved the fields), on 2026-12-09. They are not
//! produced by the new code.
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

/// A purchase paid by cheque, with five lines: a bank line with its instrument, a line marked
/// ineligible for input credit, one marked eligible, one with a bill and a cost centre, and a
/// plain one.
const LINES: &str = r#"{"id":4,"type_id":6,"number":"PU/4","series":null,"date":[2026,318],"supply_date":null,"payment_date":null,"status":"Regular","mode":"AsVoucher","party":7,"place_of_supply":null,"reverse_charge":false,"reference":null,"reference_date":null,"narration":"Office chairs","ledger_lines":[{"ledger":3,"amount":{"amount":1180000,"side":"Cr"},"bills":[],"cost":[],"bank":{"instrument":"Cheque","instrument_number":"000123","instrument_date":[2026,318],"bank_date":null,"favouring":"Chair House"}},{"ledger":8,"amount":{"amount":600000,"side":"Dr"},"bills":[],"cost":[],"bank":null,"ineligible_itc":true},{"ledger":9,"amount":{"amount":400000,"side":"Dr"},"bills":[],"cost":[],"bank":null,"ineligible_itc":false},{"ledger":7,"amount":{"amount":100000,"side":"Dr"},"bills":[{"kind":"New","name":"CH-9","due_date":null,"credit_days":30,"amount":{"amount":100000,"side":"Dr"}}],"cost":[{"category":1,"centre":2,"amount":100000}],"bank":null},{"ledger":10,"amount":{"amount":80000,"side":"Dr"},"bills":[],"cost":[],"bank":null}],"inventory_lines":[],"gst":null,"tally":null,"extra":{}}"#;

fn read() -> Voucher {
    serde_json::from_str(LINES).unwrap()
}

fn hex(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

const AT_A1B46ED8: &str = "938402c0acce1b1b58939d92ee63299a3db54a4bcd923cd2ae32e9865c514c8b";

const DEBUG_A1B46ED8: &str = r#"Voucher { id: VoucherId(4), type_id: VoucherTypeId(6), number: Some("PU/4"), series: None, date: 2026-11-14, supply_date: None, payment_date: None, status: Regular, mode: AsVoucher, party: Some(LedgerId(7)), place_of_supply: None, reverse_charge: false, reference: None, reference_date: None, narration: "Office chairs", ledger_lines: [LedgerLine { ledger: LedgerId(3), amount: SignedAmount { amount: Paise(1180000), side: Cr }, bills: [], cost: [], bank: Some(BankAllocation { instrument: Cheque, instrument_number: Some("000123"), instrument_date: Some(2026-11-14), bank_date: None, favouring: Some("Chair House") }), ineligible_itc: None }, LedgerLine { ledger: LedgerId(8), amount: SignedAmount { amount: Paise(600000), side: Dr }, bills: [], cost: [], bank: None, ineligible_itc: Some(true) }, LedgerLine { ledger: LedgerId(9), amount: SignedAmount { amount: Paise(400000), side: Dr }, bills: [], cost: [], bank: None, ineligible_itc: Some(false) }, LedgerLine { ledger: LedgerId(7), amount: SignedAmount { amount: Paise(100000), side: Dr }, bills: [BillAllocation { kind: New, name: "CH-9", due_date: None, credit_days: Some(30), amount: SignedAmount { amount: Paise(100000), side: Dr } }], cost: [CostAllocation { category: CostCategoryId(1), centre: CostCentreId(2), amount: Paise(100000) }], bank: None, ineligible_itc: None }, LedgerLine { ledger: LedgerId(10), amount: SignedAmount { amount: Paise(80000), side: Dr }, bills: [], cost: [], bank: None, ineligible_itc: None }], inventory_lines: [], gst: None, tally: None, extra: {}, price_level: None, additional_costs: [], forex: [] }"#;

#[test]
fn a_voucher_keeps_its_record_hash_with_bank_details_and_input_credit_choices_on_its_lines() {
    let h = record_hash(
        EventSeq(1),
        &[0u8; 32],
        &meta(),
        &Event::VoucherPosted(read()),
    )
    .unwrap();
    assert_eq!(hex(&h), AT_A1B46ED8);
}

#[test]
fn a_voucher_writes_back_the_lines_it_was_read_with() {
    let written = serde_json::to_value(read()).unwrap();
    let given: serde_json::Value = serde_json::from_str(LINES).unwrap();
    assert_eq!(written, given);
}

#[test]
fn a_stored_voucher_reads_back_its_lines_unchanged() {
    let v = read();
    let mut bytes = Vec::new();
    ciborium::into_writer(&v, &mut bytes).unwrap();
    let back: Voucher = ciborium::from_reader(bytes.as_slice()).unwrap();
    let mut again = Vec::new();
    ciborium::into_writer(&back, &mut again).unwrap();
    assert_eq!(back, v);
    assert_eq!(again, bytes);
}

#[test]
fn a_line_prints_its_bank_details_and_input_credit_choice_in_their_old_places() {
    assert_eq!(format!("{:?}", read()), DEBUG_A1B46ED8);
}
