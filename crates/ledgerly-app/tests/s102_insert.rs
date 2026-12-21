//! Round s102: inserting a voucher before another, and duplicating one.
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/use-voucher-numbering-methods/ (Renumber
//! Vouchers "ensures that when you insert or delete a voucher, the existing voucher numbers are
//! adjusted automatically"; Retain Original Voucher No. is for when "you do not want to change
//! the existing voucher numbers on insertion of new vouchers"; the page gives no insertion
//! example) and help.tallysolutions.com/day-book-tally/ (an inserted voucher "takes the position
//! and number you're inserting at", a sales voucher inserted between 2 and 3 becomes 3 and the
//! old 3 becomes 4; a duplicate keeps the voucher type). Where the pages say nothing (the number
//! under Retain), the expected value says so and follows the engine's stated rule: the next free
//! number, no other number changing.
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

/// What a test's voucher type is like: a copy of the sample's journal type.
struct Kind {
    name: &'static str,
    prefix: &'static str,
    suffix: &'static str,
    width: u8,
    restart: RestartPeriod,
    renumber: Renumbering,
    keeps: bool,
}

impl Kind {
    /// `AJ/1`, `AJ/2`, ... with no restart, set to `renumber`.
    fn aj(name: &'static str, renumber: Renumbering) -> Kind {
        Kind {
            name,
            prefix: "AJ/",
            suffix: "",
            width: 0,
            restart: RestartPeriod::Never,
            renumber,
            keeps: false,
        }
    }
}

fn make_type(api: &mut Api, kind: &Kind) -> VoucherTypeId {
    let b = books(api);
    let journal = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: kind.name.to_owned(),
        tally: None,
        renumber: kind.renumber,
        ..journal
    };
    kind.prefix.clone_into(&mut new.numbering.prefix);
    kind.suffix.clone_into(&mut new.numbering.suffix);
    new.numbering.method = NumberingMethod::Automatic;
    new.numbering.width = kind.width;
    new.numbering.prefill_zero = true;
    new.numbering.restart = kind.restart;
    new.numbering.series.clear();
    new.numbering.prevent_renumbering = kind.keeps;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    books(api)
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == kind.name)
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

fn post(api: &mut Api, v: Voucher) -> VoucherId {
    api.execute(Command::PostVoucher(v))
        .unwrap()
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id
}

fn post_on(api: &mut Api, ty: VoucherTypeId, day: Date) -> VoucherId {
    let v = draft(api, ty, day);
    post(api, v)
}

fn number_of(api: &Api, id: VoucherId) -> String {
    books(api)
        .vouchers
        .get(&id)
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned()
}

fn numbers_of(api: &Api, ids: &[VoucherId]) -> Vec<String> {
    ids.iter().map(|id| number_of(api, *id)).collect()
}

fn insert_before(api: &mut Api, ty: VoucherTypeId, before: VoucherId) -> Outcome<CommandResult> {
    let at = books(api).vouchers.get(&before).unwrap().clone();
    let v = draft(api, ty, at.date);
    api.insert_voucher(v, before, None).unwrap()
}

/// The refusal's reason; a value is a failure.
fn refusal(outcome: Outcome<CommandResult>) -> String {
    match outcome {
        Outcome::Unsupported(u) => u.reason,
        other @ Outcome::Value(_) => panic!("the insertion went through: {other:?}"),
    }
}

/// Posts three vouchers on one day and returns their ids, numbered 1, 2, 3 in the type's form.
fn three(api: &mut Api, ty: VoucherTypeId, day: Date) -> Vec<VoucherId> {
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(post_on(api, ty, day));
    }
    ids
}

#[test]
fn renumber_inserts_before_the_second_of_three_and_moves_the_rest_up() {
    // derived (day-book-tally: "inserted between numbers 2 and 3 becomes number 3 and the old
    // number 3 becomes 4"; the same shape for 1, 2, 3 with the insertion before 2): the new
    // voucher takes AJ/2, the old AJ/2 becomes AJ/3 and the old AJ/3 becomes AJ/4; AJ/1 stays.
    let mut api = sample("s102_renumber.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust A", Renumbering::Renumber));
    let ids = three(&mut api, ty, date!(2026 - 12 - 05));
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
    let preview = api
        .insertion_preview(draft(&api, ty, date!(2026 - 12 - 05)), ids[1])
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(preview.number, "AJ/2");
    assert_eq!(preview.moved, 2);
    assert_eq!(preview.first, Some(("AJ/2".to_owned(), "AJ/3".to_owned())));
    assert_eq!(preview.last, Some(("AJ/3".to_owned(), "AJ/4".to_owned())));
    // The preview wrote nothing.
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
    let done = insert_before(&mut api, ty, ids[1]).value().unwrap();
    let fresh = done.posted.unwrap().id;
    assert_eq!(number_of(&api, fresh), "AJ/2");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/3", "AJ/4"]);
    // One commit: two alterations and the posting.
    assert_eq!(done.receipt.unwrap().seqs.len(), 3);
}

#[test]
fn an_insertion_is_still_there_after_the_file_is_closed_and_opened() {
    // derived: the commit holds the events; reading the file again replays them to the same
    // numbers (AJ/1 stays, the old AJ/2 and AJ/3 are AJ/3 and AJ/4, the new voucher is AJ/2).
    let mut api = sample("s102_reopen.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust B", Renumbering::Renumber));
    let ids = three(&mut api, ty, date!(2026 - 12 - 05));
    let fresh = insert_before(&mut api, ty, ids[1])
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    drop(api);
    let again = Api::open(&path_of("s102_reopen.ledgerly")).unwrap();
    assert_eq!(numbers_of(&again, &ids), ["AJ/1", "AJ/3", "AJ/4"]);
    assert_eq!(number_of(&again, fresh), "AJ/2");
}

#[test]
fn retain_gives_the_next_free_number_and_changes_no_other() {
    // derived: the pages give Retain no insertion example; the rule built is the next free
    // number (one more than the highest, AJ/4) and no other number changing.
    let mut api = sample("s102_retain.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust C", Renumbering::Retain));
    let ids = three(&mut api, ty, date!(2026 - 12 - 05));
    let done = insert_before(&mut api, ty, ids[1]).value().unwrap();
    assert_eq!(number_of(&api, done.posted.unwrap().id), "AJ/4");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
    assert_eq!(done.receipt.unwrap().seqs.len(), 1);
}

#[test]
fn an_insertion_moves_only_the_numbering_period_it_is_in() {
    // derived: with a counter that restarts each month, December holds M/1 and M/2 and January
    // holds its own M/1. Inserted before December's M/1, the new voucher takes M/1, December's
    // old ones become M/2 and M/3, and January's M/1 is another period's and stays.
    let mut api = sample("s102_period.ledgerly");
    let kind = Kind {
        prefix: "M/",
        restart: RestartPeriod::Monthly,
        ..Kind::aj("Adjust D", Renumbering::Renumber)
    };
    let ty = make_type(&mut api, &kind);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let second = post_on(&mut api, ty, date!(2026 - 12 - 06));
    let january = post_on(&mut api, ty, date!(2027 - 01 - 05));
    assert_eq!(
        numbers_of(&api, &[first, second, january]),
        ["M/1", "M/2", "M/1"]
    );
    let fresh = insert_before(&mut api, ty, first)
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    assert_eq!(number_of(&api, fresh), "M/1");
    assert_eq!(
        numbers_of(&api, &[first, second, january]),
        ["M/2", "M/3", "M/1"]
    );
}

#[test]
fn a_prefix_suffix_and_padded_type_keeps_its_form() {
    // derived: prefix JV-, counter padded to 3 digits, suffix /26: JV-001/26, JV-002/26. Inserted
    // before the first, the new voucher takes JV-001/26 and the old two become JV-002/26 and
    // JV-003/26, each written as the type writes it.
    let mut api = sample("s102_form.ledgerly");
    let kind = Kind {
        prefix: "JV-",
        suffix: "/26",
        width: 3,
        ..Kind::aj("Adjust E", Renumbering::Renumber)
    };
    let ty = make_type(&mut api, &kind);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let second = post_on(&mut api, ty, date!(2026 - 12 - 05));
    assert_eq!(
        numbers_of(&api, &[first, second]),
        ["JV-001/26", "JV-002/26"]
    );
    let fresh = insert_before(&mut api, ty, first)
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    assert_eq!(number_of(&api, fresh), "JV-001/26");
    assert_eq!(
        numbers_of(&api, &[first, second]),
        ["JV-002/26", "JV-003/26"]
    );
}

#[test]
fn a_voucher_in_the_locked_period_stops_the_insertion_and_is_named() {
    // derived: AJ/1 is dated 20 Nov and AJ/2 5 Nov; the books are then locked to 10 Nov. An
    // insertion before AJ/1 must move AJ/2, which is locked: refused, AJ/2 named, nothing changed.
    let mut api = sample("s102_locked.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust F", Renumbering::Renumber));
    let first = post_on(&mut api, ty, date!(2026 - 11 - 20));
    let second = post_on(&mut api, ty, date!(2026 - 11 - 05));
    let _locked = api
        .execute(Command::LockPeriod(date!(2026 - 11 - 10)))
        .unwrap();
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/2'"), "{why}");
    assert!(why.contains("locked"), "{why}");
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/1", "AJ/2"]);
}

#[test]
fn a_voucher_with_an_e_way_bill_stops_the_insertion_and_is_named() {
    // derived: an e-way bill is recorded for AJ/2, so its number is on the portal's record; an
    // insertion before AJ/1 would move it, so it is refused naming AJ/2. An IRN is recorded in
    // the same place (the audit trail's e-document events), so it stops an insertion the same way.
    let mut api = sample("s102_ewb.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust G", Renumbering::Renumber));
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let second = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let answer = EwbAnswer {
        ewb_no: 123_456_789_012,
        generated_at: datetime!(2026-12-06 10:00 +05:30),
        valid_until: None,
    };
    api.record_ewb(second, &answer).unwrap().value().unwrap();
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/2'"), "{why}");
    assert!(why.contains("e-way bill"), "{why}");
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/1", "AJ/2"]);
}

#[test]
fn a_voucher_in_a_month_marked_filed_stops_the_insertion_and_is_named() {
    // derived: November's return is marked filed, so AJ/1 (20 Nov), the first voucher the
    // insertion would move, is refused by name.
    let mut api = sample("s102_filed.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust H", Renumbering::Renumber));
    let first = post_on(&mut api, ty, date!(2026 - 11 - 20));
    let second = post_on(&mut api, ty, date!(2026 - 11 - 21));
    let gstin = Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap();
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let _filed = api
        .mark_gstr3b_filed(&gstin, november, date!(2026 - 12 - 05))
        .unwrap();
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/1'"), "{why}");
    assert!(why.contains("marked filed"), "{why}");
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/1", "AJ/2"]);
}

#[test]
fn a_number_not_written_as_the_type_writes_it_stops_the_insertion_and_is_named() {
    // derived: the type pads to 3 digits (AJ/001), and AJ/7 was typed on its own, so where it sits
    // is not known: the insertion that would move it is refused naming AJ/7.
    let mut api = sample("s102_form_refused.ledgerly");
    let kind = Kind {
        width: 3,
        ..Kind::aj("Adjust I", Renumbering::Renumber)
    };
    let ty = make_type(&mut api, &kind);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let mut typed = draft(&api, ty, date!(2026 - 12 - 05));
    typed.number = Some("AJ/7".into());
    let second = post(&mut api, typed);
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/7'"), "{why}");
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/001", "AJ/7"]);
}

#[test]
fn a_series_that_keeps_its_numbers_refuses_under_renumber_and_appends_under_retain() {
    // derived: a type that keeps its numbers (as every sales series does) is never renumbered, so
    // under Renumber the insertion is refused naming the voucher it stands before; under Retain
    // the new voucher takes the next free number and nothing moves.
    let mut api = sample("s102_keeps.ledgerly");
    let renumber = Kind {
        keeps: true,
        ..Kind::aj("Adjust J", Renumbering::Renumber)
    };
    let ty = make_type(&mut api, &renumber);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/1'"), "{why}");
    assert!(why.contains("keep their number"), "{why}");
    let retain = Kind {
        keeps: true,
        ..Kind::aj("Adjust K", Renumbering::Retain)
    };
    let other = make_type(&mut api, &retain);
    let one = post_on(&mut api, other, date!(2026 - 12 - 05));
    let fresh = insert_before(&mut api, other, one)
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    assert_eq!(number_of(&api, fresh), "AJ/2");
    assert_eq!(number_of(&api, one), "AJ/1");
}

/// Two vouchers AJ/1 and AJ/2 on 5 Dec, and a third voucher of the same party that names AJ/2 as
/// its reference, as a note names the invoice it corrects. Returns (type, AJ/1, AJ/2, note).
fn with_a_note(api: &mut Api, kind: &Kind) -> (VoucherTypeId, VoucherId, VoucherId, VoucherId) {
    let ty = make_type(api, kind);
    let first = post_on(api, ty, date!(2026 - 12 - 05));
    let second = post_on(api, ty, date!(2026 - 12 - 05));
    let mut cited = books(api).vouchers.get(&second).unwrap().clone();
    let party = cited.ledger_lines.first().unwrap().ledger;
    cited.party = Some(party);
    let _altered = api
        .execute(Command::AlterVoucher(cited))
        .unwrap()
        .value()
        .unwrap();
    let mut note = draft(api, ty, date!(2026 - 12 - 05));
    note.party = Some(party);
    note.reference = Some("AJ/2".into());
    let note = post(api, note);
    (ty, first, second, note)
}

#[test]
fn a_note_that_names_a_voucher_by_number_stops_its_renumbering() {
    // derived: the note (AJ/3) names AJ/2 of the same party in its reference, as a credit note
    // names its invoice. Inserting before AJ/1 would make AJ/2 into AJ/3 and the note would point
    // at the wrong voucher: refused, naming AJ/2.
    let mut api = sample("s102_cited.ledgerly");
    let kind = Kind::aj("Adjust L", Renumbering::Renumber);
    let (ty, first, second, note) = with_a_note(&mut api, &kind);
    let why = refusal(insert_before(&mut api, ty, first));
    assert!(why.contains("'AJ/2'"), "{why}");
    assert!(why.contains("named by its number"), "{why}");
    assert_eq!(
        numbers_of(&api, &[first, second, note]),
        ["AJ/1", "AJ/2", "AJ/3"]
    );
}

#[test]
fn under_retain_the_note_still_names_the_same_voucher_after_an_insertion() {
    // derived: nothing moves under Retain, so the note's reference AJ/2 is held by the one
    // voucher that held it before, and the new voucher is AJ/4.
    let mut api = sample("s102_cited_retain.ledgerly");
    let kind = Kind::aj("Adjust M", Renumbering::Retain);
    let (ty, first, second, note) = with_a_note(&mut api, &kind);
    let fresh = insert_before(&mut api, ty, first)
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    assert_eq!(number_of(&api, fresh), "AJ/4");
    let holders: Vec<VoucherId> = books(&api)
        .vouchers
        .values()
        .filter(|v| v.type_id == ty && v.number.as_deref() == Some("AJ/2"))
        .map(|v| v.id)
        .collect();
    assert_eq!(holders, [second]);
    assert_eq!(number_of(&api, note), "AJ/3");
}

#[test]
fn a_duplicate_keeps_the_lines_and_not_the_number_or_the_portal_records() {
    // derived: a duplicate is a new voucher of the same type with the same lines; it takes the
    // next number on its date (AJ/2 on the same day, AJ/3 for a later one, as any new voucher
    // does), and the e-way bill recorded for AJ/1 belongs to AJ/1's id, so the copy has none.
    let mut api = sample("s102_duplicate.ledgerly");
    let ty = make_type(&mut api, &Kind::aj("Adjust N", Renumbering::Renumber));
    let first = post_on(&mut api, ty, date!(2026 - 12 - 05));
    let answer = EwbAnswer {
        ewb_no: 123_456_789_012,
        generated_at: datetime!(2026-12-06 10:00 +05:30),
        valid_until: None,
    };
    api.record_ewb(first, &answer).unwrap().value().unwrap();
    let original = books(&api).vouchers.get(&first).unwrap().clone();
    let copy = api.duplicate_voucher(first, None).unwrap().value().unwrap();
    assert_eq!(copy.id, VoucherId(0));
    assert_eq!(copy.number, None);
    assert_eq!(copy.date, original.date);
    assert_eq!(copy.ledger_lines, original.ledger_lines);
    let same_day = post(&mut api, copy);
    assert_eq!(number_of(&api, same_day), "AJ/2");
    let later = api
        .duplicate_voucher(first, Some(date!(2026 - 12 - 20)))
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(later.date, date!(2026 - 12 - 20));
    let other_day = post(&mut api, later);
    assert_eq!(number_of(&api, other_day), "AJ/3");
    for id in [same_day, other_day] {
        let status = api.edoc_status(id).unwrap().value().unwrap();
        assert_eq!(status.ewb, None);
        assert_eq!(status.irn, None);
    }
}

#[test]
fn a_duplicate_drops_the_bank_date_and_the_bill_settlements() {
    // derived: the sample's payment to a supplier settles a bill and its bank line was cleared;
    // the copy keeps the ledgers and amounts and the bank line's instrument, and has no bill
    // reference and no bank date, which belong to the first voucher.
    let api = sample("s102_duplicate_bank.ledgerly");
    let b = books(&api);
    let source = b
        .vouchers
        .values()
        .find(|v| {
            v.ledger_lines.iter().any(|l| !l.bills.is_empty())
                && v.ledger_lines
                    .iter()
                    .any(|l| l.rare.bank.as_ref().is_some_and(|k| k.bank_date.is_some()))
        })
        .unwrap();
    let copy = api
        .duplicate_voucher(source.id, None)
        .unwrap()
        .value()
        .unwrap();
    assert_eq!(copy.ledger_lines.len(), source.ledger_lines.len());
    for (new, old) in copy.ledger_lines.iter().zip(source.ledger_lines.iter()) {
        assert_eq!((new.ledger, new.amount), (old.ledger, old.amount));
        assert!(new.bills.is_empty(), "a bill reference was copied");
        assert_eq!(new.rare.bank.as_ref().and_then(|k| k.bank_date), None);
        assert_eq!(
            new.rare.bank.as_ref().map(|k| k.instrument),
            old.rare.bank.as_ref().map(|k| k.instrument)
        );
    }
}
