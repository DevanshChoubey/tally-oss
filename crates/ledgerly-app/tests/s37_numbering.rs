//! Round s37: Starting Number and Prefill with zero on automatic numbering.
//!
//! Source: help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06: "Enter the
//! Starting Number as 1, if you want a fresh batch of voucher numbers"; "if you want the voucher
//! number to appear as 0001, enter 4 in this field. Since the three zeros are not part of the
//! starting number 1, set the next option Prefill with zero to Yes". A type stored before the
//! options existed starts at 1 and pads, as it always did.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::masters::{
    MasterDraft, MasterKind, MasterRef, MasterRequest, MastersScreen,
};
use ledgerly_core::{Clock, VoucherId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, MasterSnapshot, RestartPeriod, VoucherType};
use time::OffsetDateTime;

fn sample(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

fn journal(b: &Books) -> VoucherType {
    b.masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone()
}

/// A new journal type "Adjustment Journal" numbered AJ/ with `width`, `start` and `prefill`, and
/// the number its first voucher gets.
fn first_number(name: &str, width: u8, start: u64, prefill: bool) -> String {
    let mut api = sample(name);
    let b = books(&api);
    let parent = journal(&b);
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: "Adjustment Journal".to_owned(),
        tally: None,
        ..parent.clone()
    };
    "AJ/".clone_into(&mut new.numbering.prefix);
    new.numbering.suffix.clear();
    new.numbering.width = width;
    new.numbering.restart = RestartPeriod::Never;
    new.numbering.start = start;
    new.numbering.prefill_zero = prefill;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    let b = books(&api);
    let id = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjustment Journal")
        .unwrap()
        .id;
    let mut v = b
        .vouchers
        .values()
        .filter(|v| v.type_id == parent.id)
        .max_by_key(|v| v.date)
        .unwrap()
        .clone();
    v.id = VoucherId(0);
    v.type_id = id;
    v.number = None;
    v.rare.series = None;
    let _posted = api
        .execute(Command::PostVoucher(v))
        .unwrap()
        .value()
        .unwrap();
    books(&api)
        .vouchers
        .values()
        .find(|v| v.type_id == id)
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned()
}

#[test]
fn the_first_voucher_takes_the_starting_number() {
    // derived (use-voucher-numbering-methods): a Starting Number of 101 starts the batch at 101.
    assert_eq!(
        first_number("s37_num_start.ledgerly", 0, 101, true),
        "AJ/101"
    );
}

#[test]
fn prefill_with_zero_pads_to_the_width_and_without_it_the_counter_stands_alone() {
    // derived (use-voucher-numbering-methods): width 4 with Prefill with zero Yes gives 0001; the
    // zeros "are not part of the starting number 1", so with Prefill No the number is 1.
    assert_eq!(first_number("s37_num_pad.ledgerly", 4, 1, true), "AJ/0001");
    assert_eq!(first_number("s37_num_nopad.ledgerly", 4, 1, false), "AJ/1");
}

#[test]
fn a_stored_type_without_the_options_starts_at_one_and_pads() {
    // derived: a type written before round s37 has neither field and numbers as it always did.
    let api = sample("s37_num_stored.ledgerly");
    let mut json = serde_json::to_value(journal(&books(&api))).unwrap();
    let numbering = json
        .as_object_mut()
        .unwrap()
        .get_mut("numbering")
        .unwrap()
        .as_object_mut()
        .unwrap();
    let _start = numbering.remove("start");
    let _prefill = numbering.remove("prefill_zero");
    let read: VoucherType = serde_json::from_value(json).unwrap();
    assert_eq!(read.numbering.start, 1);
    assert!(read.numbering.prefill_zero);
}

#[test]
fn masters_edits_the_starting_number_and_prefill() {
    // derived (use-voucher-numbering-methods): both are numbering details of the Automatic method.
    let api = sample("s37_num_masters.ledgerly");
    let b = books(&api);
    let stored = journal(&b);
    let mut s = MastersScreen::with_kind(MasterKind::VoucherType);
    s.select(MasterRef {
        kind: MasterKind::VoucherType,
        id: stored.id.0,
    });
    s.begin_alter(&b).unwrap();
    match s.draft_mut() {
        Some(MasterDraft::VoucherType(d)) => {
            assert_eq!(d.start, "1");
            assert!(d.prefill_zero);
            "50".clone_into(&mut d.start);
            d.prefill_zero = false;
        }
        other => panic!("the voucher type form did not open: {other:?}"),
    }
    s.save(&b).unwrap();
    let mut want = stored;
    want.numbering.start = 50;
    want.numbering.prefill_zero = false;
    assert_eq!(
        s.take_requests(),
        vec![MasterRequest::Alter(MasterSnapshot::VoucherType(want))]
    );
}
