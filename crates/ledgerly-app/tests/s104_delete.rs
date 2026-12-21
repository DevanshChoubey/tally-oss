//! Round s104: deleting a voucher of a type that renumbers, when a later voucher's number is held.
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/use-voucher-numbering-methods/ (Renumber
//! Vouchers closes the gap: deleting 2 from 1, 2, 3 leaves 1, 2; Retain Original Voucher No.
//! keeps the numbers: deleting 2 from 1, 2, 3 leaves 1, 3, and a deleted number stays unused).
//! The page says nothing about e-invoices, e-way bills or filed returns; the holds are the ones
//! round s102 already applies to an insertion, and the choice offered is the Retain behaviour
//! the page describes, for this one deletion.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, Command, CommandResult, EwbAnswer};
use ledgerly_core::{Clock, Date, Gstin, Outcome, Period, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher, VoucherType,
};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn path_of(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn sample(name: &str) -> Api {
    let path = path_of(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

/// A voucher type `AJ/1`, `AJ/2`, ... that renumbers on deletion, a copy of the sample's journal.
fn make_type(api: &mut Api, name: &str, renumber: Renumbering) -> VoucherTypeId {
    let journal = books(api)
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: name.to_owned(),
        tally: None,
        renumber,
        ..journal
    };
    "AJ/".clone_into(&mut new.numbering.prefix);
    new.numbering.suffix.clear();
    new.numbering.method = NumberingMethod::Automatic;
    new.numbering.width = 0;
    new.numbering.restart = RestartPeriod::Never;
    new.numbering.series.clear();
    new.numbering.prevent_renumbering = false;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    books(api)
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == name)
        .unwrap()
        .id
}

/// A new voucher of type `ty` dated `day`: a copy of the newest journal, with no number.
fn draft(api: &Api, ty: VoucherTypeId, day: Date) -> Voucher {
    let b = books(api);
    let mut v = b
        .vouchers
        .values()
        .filter(|v| {
            b.masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Journal)
        })
        .max_by_key(|v| v.date)
        .unwrap()
        .clone();
    v.id = VoucherId(0);
    v.type_id = ty;
    v.number = None;
    v.rare.series = None;
    v.date = day;
    v
}

fn post_on(api: &mut Api, ty: VoucherTypeId, day: Date) -> VoucherId {
    let v = draft(api, ty, day);
    api.execute(Command::PostVoucher(v))
        .unwrap()
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id
}

/// The numbers the vouchers `ids` hold now; `None` for one that is gone.
fn numbers_of(api: &Api, ids: &[VoucherId]) -> Vec<Option<String>> {
    let b = books(api);
    ids.iter()
        .map(|id| {
            b.vouchers
                .get(id)
                .and_then(|v| v.number.as_deref().map(str::to_owned))
        })
        .collect()
}

fn texts(items: &[&str]) -> Vec<Option<String>> {
    items.iter().map(|t| Some((*t).to_owned())).collect()
}

/// Four vouchers dated 5 Dec, numbered AJ/1 to AJ/4 in a type that renumbers.
fn four(api: &mut Api, name: &str) -> Vec<VoucherId> {
    let ty = make_type(api, name, Renumbering::Renumber);
    (0..4)
        .map(|_| post_on(api, ty, date!(2026 - 12 - 05)))
        .collect()
}

fn refusal(outcome: Outcome<CommandResult>) -> String {
    match outcome {
        Outcome::Unsupported(u) => u.reason,
        other @ Outcome::Value(_) => panic!("the deletion went through: {other:?}"),
    }
}

fn record_ewb_for(api: &mut Api, id: VoucherId) {
    let answer = EwbAnswer {
        ewb_no: 123_456_789_012,
        generated_at: datetime!(2026-12-06 10:00 +05:30),
        valid_until: None,
    };
    api.record_ewb(id, &answer).unwrap().value().unwrap();
}

#[test]
fn nothing_held_deleting_the_second_of_four_closes_the_gap() {
    // derived (use-voucher-numbering-methods: 1, 2, 3 with 2 deleted becomes 1, 2): with four
    // vouchers and AJ/2 deleted, the old AJ/3 becomes AJ/2 and the old AJ/4 becomes AJ/3; AJ/1
    // stays. Two vouchers change number: the first change is AJ/3 to AJ/2, the last AJ/4 to AJ/3.
    let mut api = sample("s104_close.ledgerly");
    let ids = four(&mut api, "Adjust A");
    let shown = api.deletion_preview(ids[1]).unwrap().value().unwrap();
    assert_eq!(shown.moved, 2);
    assert_eq!(shown.first, Some(("AJ/3".to_owned(), "AJ/2".to_owned())));
    assert_eq!(shown.last, Some(("AJ/4".to_owned(), "AJ/3".to_owned())));
    assert_eq!(shown.held, None);
    // The preview wrote nothing.
    assert_eq!(
        numbers_of(&api, &ids),
        texts(&["AJ/1", "AJ/2", "AJ/3", "AJ/4"])
    );
    let done = api.delete_voucher(ids[1], false, Some(&shown)).unwrap();
    assert!(done.value().is_some(), "the deletion was refused");
    assert_eq!(
        numbers_of(&api, &ids),
        vec![
            Some("AJ/1".to_owned()),
            None,
            Some("AJ/2".to_owned()),
            Some("AJ/3".to_owned())
        ]
    );
}

#[test]
fn a_held_fourth_voucher_gives_the_choice_and_the_close_is_refused() {
    // derived: an e-way bill is recorded for AJ/4, so its number is on the portal's record.
    // Deleting AJ/2 would make it AJ/3: the preview moves nothing and says AJ/4 is held, and the
    // closing deletion is refused naming AJ/4 and changes nothing.
    let mut api = sample("s104_held.ledgerly");
    let ids = four(&mut api, "Adjust B");
    record_ewb_for(&mut api, ids[3]);
    let shown = api.deletion_preview(ids[1]).unwrap().value().unwrap();
    assert_eq!(shown.moved, 0);
    assert_eq!(shown.first, None);
    let held = shown.held.clone().unwrap();
    assert!(held.contains("'AJ/4'"), "{held}");
    assert!(held.contains("e-way bill"), "{held}");
    let why = refusal(api.delete_voucher(ids[1], false, None).unwrap());
    assert!(why.contains("'AJ/4'"), "{why}");
    assert!(why.contains("cancel it instead"), "{why}");
    assert_eq!(
        numbers_of(&api, &ids),
        texts(&["AJ/1", "AJ/2", "AJ/3", "AJ/4"])
    );
}

#[test]
fn keeping_the_numbers_deletes_one_voucher_and_leaves_the_gap() {
    // derived (use-voucher-numbering-methods, Retain: 1, 2, 3 with 2 deleted leaves 1, 3): the
    // user chooses to keep the later numbers, so AJ/2 is gone, AJ/3 and AJ/4 are as they were,
    // and one event is written. The number AJ/2 stays unused: the next new voucher is AJ/5.
    let mut api = sample("s104_keep.ledgerly");
    let ids = four(&mut api, "Adjust C");
    record_ewb_for(&mut api, ids[3]);
    let shown = api.deletion_preview(ids[1]).unwrap().value().unwrap();
    let done = api
        .delete_voucher(ids[1], true, Some(&shown))
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(done.receipt.unwrap().seqs.len(), 1);
    assert_eq!(
        numbers_of(&api, &ids),
        vec![
            Some("AJ/1".to_owned()),
            None,
            Some("AJ/3".to_owned()),
            Some("AJ/4".to_owned())
        ]
    );
    let ty = books(&api).vouchers.get(&ids[0]).unwrap().type_id;
    let next = post_on(&mut api, ty, date!(2026 - 12 - 06));
    assert_eq!(numbers_of(&api, &[next]), texts(&["AJ/5"]));
}

#[test]
fn going_back_writes_nothing() {
    // derived: the question is answered by not calling the deletion; the preview and the refusal
    // write nothing, so the books are as they were, and a reopened file reads the same.
    let mut api = sample("s104_back.ledgerly");
    let ids = four(&mut api, "Adjust D");
    record_ewb_for(&mut api, ids[3]);
    let _shown = api.deletion_preview(ids[1]).unwrap().value().unwrap();
    let _refused = refusal(api.delete_voucher(ids[1], false, None).unwrap());
    drop(api);
    let again = Api::open(&path_of("s104_back.ledgerly")).unwrap();
    assert_eq!(
        numbers_of(&again, &ids),
        texts(&["AJ/1", "AJ/2", "AJ/3", "AJ/4"])
    );
}

#[test]
fn a_voucher_in_a_month_marked_filed_holds_the_numbers_and_the_voucher_deleted_may_be_in_one() {
    // derived: AJ/1 and AJ/2 are dated in December, AJ/3 on 20 Nov, and November's return is
    // marked filed. Deleting AJ/2 would make AJ/3 into AJ/2: held, so the close is refused
    // naming AJ/3 and the choice is given. Deleting AJ/3 itself, which is dated in the filed
    // month, moves no number and is taken: nothing on the page stops it (reported, not changed).
    let mut api = sample("s104_filed.ledgerly");
    let ty = make_type(&mut api, "Adjust E", Renumbering::Renumber);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let second = post_on(&mut api, ty, date!(2026 - 12 - 06));
    let third = post_on(&mut api, ty, date!(2026 - 11 - 20));
    let gstin = Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap();
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let _filed = api
        .mark_gstr3b_filed(&gstin, november, date!(2026 - 12 - 05))
        .unwrap();
    let shown = api.deletion_preview(second).unwrap().value().unwrap();
    let held = shown.held.unwrap();
    assert!(held.contains("'AJ/3'"), "{held}");
    assert!(held.contains("marked filed"), "{held}");
    let why = refusal(api.delete_voucher(second, false, None).unwrap());
    assert!(why.contains("'AJ/3'"), "{why}");
    let last = api.deletion_preview(third).unwrap().value().unwrap();
    assert_eq!((last.moved, last.held.as_ref()), (0, None));
    assert!(
        api.delete_voucher(third, false, Some(&last))
            .unwrap()
            .value()
            .is_some()
    );
    assert_eq!(
        numbers_of(&api, &[first, second, third]),
        vec![Some("AJ/1".to_owned()), Some("AJ/2".to_owned()), None]
    );
}

#[test]
fn a_deletion_saved_before_the_number_was_held_still_replays() {
    // derived: AJ/2 is deleted and AJ/3, AJ/4 close up to AJ/2, AJ/3 (nothing held then). An
    // e-way bill is then recorded for the voucher that is now AJ/3, so that number is held. The
    // saved events are read again when the file is opened: they are never planned again, so the
    // file reads as it was saved and the open does not refuse.
    let mut api = sample("s104_replay.ledgerly");
    let ids = four(&mut api, "Adjust F");
    assert!(
        api.delete_voucher(ids[1], false, None)
            .unwrap()
            .value()
            .is_some()
    );
    record_ewb_for(&mut api, ids[3]);
    drop(api);
    let again = Api::open(&path_of("s104_replay.ledgerly")).unwrap();
    assert_eq!(
        numbers_of(&again, &ids),
        vec![
            Some("AJ/1".to_owned()),
            None,
            Some("AJ/2".to_owned()),
            Some("AJ/3".to_owned())
        ]
    );
}

#[test]
fn a_locked_later_voucher_gives_the_same_choice() {
    // derived: AJ/2 (5 Nov) is locked by a lock to 10 Nov, AJ/1 is dated 20 Nov before it was
    // posted second. Deleting AJ/1 would make the locked AJ/2 into AJ/1: held ("locked"), and
    // keeping the numbers deletes AJ/1 alone and leaves AJ/2 as it is.
    let mut api = sample("s104_locked.ledgerly");
    let ty = make_type(&mut api, "Adjust G", Renumbering::Renumber);
    let first = post_on(&mut api, ty, date!(2026 - 11 - 20));
    let second = post_on(&mut api, ty, date!(2026 - 11 - 05));
    let _locked = api
        .execute(Command::LockPeriod(date!(2026 - 11 - 10)))
        .unwrap();
    let shown = api.deletion_preview(first).unwrap().value().unwrap();
    let held = shown.held.clone().unwrap();
    assert!(held.contains("locked period"), "{held}");
    assert!(
        api.delete_voucher(first, true, Some(&shown))
            .unwrap()
            .value()
            .is_some()
    );
    assert_eq!(
        numbers_of(&api, &[first, second]),
        vec![None, Some("AJ/2".to_owned())]
    );
}
