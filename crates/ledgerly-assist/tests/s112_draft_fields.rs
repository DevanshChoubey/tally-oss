//! Round s112: the draft fields a bill's item rows need. A proposal stored by an earlier build
//! still reads, and the new fields round-trip.
//!
//! provenance: observed. `draft-before-s112.json` is what `serde_json::to_string` wrote for a
//! `Proposal` on the tree before this change (commit 5274bb4c), captured 2026-12-26. Its
//! company is invented.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests may unwrap and panic"
)]

use ledgerly_assist::review::{DraftField, confirm, needs_review};
use ledgerly_assist::{DraftDiscount, Proposal, SourceRef, Transcribed, VoucherDraft};
use ledgerly_core::{Decimal, Paise, Rate, StockItemId};

const BEFORE: &str = include_str!("fixtures/draft-before-s112.json");

fn draft() -> VoucherDraft {
    let Proposal::VoucherDraft(d) = serde_json::from_str(BEFORE).unwrap() else {
        panic!("not a voucher draft");
    };
    *d
}

fn read<T>(value: T) -> Transcribed<T> {
    Transcribed {
        value,
        source: SourceRef::Document {
            doc_hash: "cd".repeat(32),
            page: 2,
            bbox: [1, 2, 3, 4],
        },
        confidence_permille: 0,
    }
}

#[test]
fn a_draft_stored_before_the_new_fields_still_reads_and_keeps_its_bytes() {
    let d = draft();
    assert_eq!(
        d.document_total.as_ref().unwrap().value,
        Paise::new(8_024_000)
    );
    assert_eq!(d.place_of_supply, None);
    assert_eq!(d.round_off, None);
    assert_eq!(d.item_rows_seen, None);
    let item = d.items.first().unwrap();
    assert_eq!(item.name.value, "HDPE granules");
    assert_eq!(item.hsn, None);
    assert_eq!(item.unit, None);
    assert_eq!(item.gst_rate, None);
    assert_eq!(item.discount, None);
    assert_eq!(item.stock_item, None);
    // Absent fields are not written, so an old draft is written back byte for byte.
    let again = serde_json::to_string(&Proposal::VoucherDraft(Box::new(d))).unwrap();
    assert_eq!(again, BEFORE.trim_end());
}

#[test]
fn the_new_fields_round_trip_and_wait_for_the_person() {
    let mut d = draft();
    d.place_of_supply = Some(read("Karnataka (29)".to_owned()));
    d.round_off = Some(read(Paise::new(-40)));
    d.item_rows_seen = Some(2);
    let item = d.items.first_mut().unwrap();
    item.hsn = Some(read("3901".to_owned()));
    item.unit = Some(read("kg".to_owned()));
    item.gst_rate = Some(read(Rate(Decimal::from(18))));
    item.discount = Some(read(DraftDiscount::Percent(Rate(Decimal::from(5)))));
    item.stock_item = Some(StockItemId(7));
    let json = serde_json::to_string(&Proposal::VoucherDraft(Box::new(d.clone()))).unwrap();
    let Proposal::VoucherDraft(back) = serde_json::from_str(&json).unwrap() else {
        panic!("not a voucher draft");
    };
    assert_eq!(*back, d);

    let waiting = needs_review(&d);
    for field in [
        DraftField::PlaceOfSupply,
        DraftField::RoundOff,
        DraftField::Item(0),
    ] {
        assert!(waiting.contains(&field), "{field:?} in {waiting:?}");
        assert!(confirm(&mut d, field));
        assert!(!needs_review(&d).contains(&field), "{field:?}");
    }
    assert!(
        !confirm(&mut d, DraftField::Item(1)),
        "there is no such row"
    );
}
