//! Round s94: what the goods of a delivery note move for is stored with the voucher, left out of
//! the stored form while unset, and a voucher stored before this round reads back with none.
//!
//! provenance: derived. The four purposes are the four rows of GSTR-1 Table 13 for delivery
//! challans (9 job work, 10 supply on approval, 11 liquid gas, 12 other cases; the form GSTR-1,
//! CGST Rules Part B, read 2026-12-20); a purpose is its row, so the rows are 9, 10, 11 and 12.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{VoucherId, VoucherTypeId};
use ledgerly_model::{DeliveryPurpose, Voucher, VoucherMode, VoucherRare, VoucherStatus};
use time::macros::date;

fn note() -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: Some("DN/0001".to_owned().into()),
        rare: VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

#[test]
fn the_purposes_are_the_rows_of_the_table() {
    let rows: Vec<u8> = DeliveryPurpose::ALL.iter().map(|p| p.row()).collect();
    assert_eq!(rows, [9, 10, 11, 12]);
}

#[test]
fn a_command_line_word_names_each_purpose() {
    let words: Vec<&str> = DeliveryPurpose::ALL.iter().map(|p| p.word()).collect();
    assert_eq!(words, ["job-work", "on-approval", "liquid-gas", "other"]);
    for purpose in DeliveryPurpose::ALL {
        assert_eq!(DeliveryPurpose::from_word(purpose.word()), Some(purpose));
    }
    assert_eq!(DeliveryPurpose::from_word("sale"), None);
}

#[test]
fn a_note_without_a_purpose_stores_no_purpose_field() {
    let json = serde_json::to_value(note()).unwrap();
    assert_eq!(json.get("delivery_purpose"), None);
}

#[test]
fn a_purpose_is_stored_and_read_back() {
    for purpose in DeliveryPurpose::ALL {
        let mut v = note();
        v.rare.delivery_purpose = Some(purpose);
        let text = serde_json::to_string(&v).unwrap();
        let back: Voucher = serde_json::from_str(&text).unwrap();
        assert_eq!(back.rare.delivery_purpose, Some(purpose));
        assert_eq!(back, v);
    }
}

// An old file has no such field: the voucher reads with none, and is the same voucher.
#[test]
fn a_voucher_stored_before_the_field_existed_reads_with_none() {
    let mut v = note();
    v.rare.delivery_purpose = Some(DeliveryPurpose::JobWork);
    let mut json = serde_json::to_value(&v).unwrap();
    json.as_object_mut().unwrap().remove("delivery_purpose");
    let old: Voucher = serde_json::from_value(json).unwrap();
    assert_eq!(old.rare.delivery_purpose, None);
    assert_eq!(old, note());
}
