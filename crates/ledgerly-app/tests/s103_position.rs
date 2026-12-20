//! Round s103: where a voucher stands among those of its date, and Add and Duplicate that
//! renumber.
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/day-book-tally/ (an inserted voucher goes
//! "in the exact chronological order of the voucher type"; an added one "gets added to the last
//! position of that voucher type for the selected date" and the remaining vouchers of the type are
//! renumbered; a duplicate with another date "will take the last voucher number of that
//! particular voucher type of the new date") and help.tallysolutions.com/use-voucher-numbering-methods/
//! (Renumber Vouchers and Retain Original Voucher No.). The pages say nothing about the order of
//! different types on one date: the rule built is `ledgerly_engine::day_order`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{
    Api, Cell, Command, CommandResult, DrillKey, EwbAnswer, ExportFormat, Report, ReportKind,
    RowKind,
};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Period, VoucherId, VoucherTypeId};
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

/// A journal-based voucher type numbered `prefix` + counter, with no restart.
/// `keeps` is the flag a sales series carries: its numbers never move.
fn make_type(
    api: &mut Api,
    name: &str,
    prefix: &str,
    renumber: Renumbering,
    keeps: bool,
) -> VoucherTypeId {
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
        name: name.to_owned(),
        tally: None,
        renumber,
        ..journal
    };
    prefix.clone_into(&mut new.numbering.prefix);
    new.numbering.suffix.clear();
    new.numbering.method = NumberingMethod::Automatic;
    new.numbering.width = 0;
    new.numbering.prefill_zero = true;
    new.numbering.restart = RestartPeriod::Never;
    new.numbering.series.clear();
    new.numbering.prevent_renumbering = keeps;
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

fn report_of(api: &Api, kind: ReportKind, from: Date, to: Date) -> Report {
    let b = books(api);
    let mut params = ledgerly_api::default_report_params(kind, &b).unwrap();
    params.period = Period::new(from, to).unwrap();
    params.as_of = to;
    api.report(&params).unwrap().value().unwrap()
}

/// The vouchers of `mine` in the order the report lists them.
fn listed(report: &Report, mine: &[VoucherId]) -> Vec<VoucherId> {
    report
        .rows
        .iter()
        .filter_map(|row| {
            if let Some(DrillKey::Voucher(id)) = &row.key {
                Some(*id)
            } else {
                None
            }
        })
        .filter(|id| mine.contains(id))
        .collect()
}

fn three(api: &mut Api, ty: VoucherTypeId, day: Date) -> Vec<VoucherId> {
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(post_on(api, ty, day));
    }
    ids
}

#[test]
fn an_inserted_voucher_is_listed_in_its_place_in_the_day_book() {
    // derived: 1, 2, 3 are saved in that order; inserted before 2 the new voucher takes AJ/2 and
    // the old 2 and 3 become AJ/3 and AJ/4. By counter the day reads old 1, new, old 2, old 3.
    // Sorted by id alone the new voucher, saved last, would be listed last.
    let day = date!(2026 - 12 - 05);
    let mut api = sample("s103_day_book.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = three(&mut api, ty, day);
    let fresh = insert_before(&mut api, ty, ids[1])
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    let mut mine = ids.clone();
    mine.push(fresh);
    let report = report_of(&api, ReportKind::DayBook, day, day);
    assert_eq!(
        listed(&report, &mine),
        [ids[0], fresh, ids[1], ids[2]],
        "the day book lists by counter inside the type"
    );
    assert_eq!(
        numbers_of(&api, &[ids[0], fresh, ids[1], ids[2]]),
        ["AJ/1", "AJ/2", "AJ/3", "AJ/4"]
    );
}

#[test]
fn vouchers_of_another_type_keep_their_place_when_one_type_is_reordered() {
    // derived: saved in the order a1 (AJ/1), b1 (BJ/1), a2 (AJ/2); inserted before a1 the new
    // voucher n takes AJ/1 and a1, a2 become AJ/2, AJ/3. The places of the day, by id, are
    // a1, b1, a2, n. The AJ vouchers by counter are n, a1, a2 and take the AJ places in that
    // order: n takes a1's place, a1 takes a2's, a2 takes n's. The BJ voucher keeps its own.
    // The day reads n, b1, a1, a2.
    let day = date!(2026 - 12 - 06);
    let mut api = sample("s103_two_types.ledgerly");
    let ty_a = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ty_b = make_type(&mut api, "Adjust B", "BJ/", Renumbering::Renumber, false);
    let a1 = post_on(&mut api, ty_a, day);
    let b1 = post_on(&mut api, ty_b, day);
    let a2 = post_on(&mut api, ty_a, day);
    let n = insert_before(&mut api, ty_a, a1)
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    assert_eq!(
        numbers_of(&api, &[n, a1, a2, b1]),
        ["AJ/1", "AJ/2", "AJ/3", "BJ/1"]
    );
    let report = report_of(&api, ReportKind::DayBook, day, day);
    assert_eq!(listed(&report, &[a1, b1, a2, n]), [n, b1, a1, a2]);
}

#[test]
fn the_export_lists_the_vouchers_in_the_order_the_screen_does() {
    // derived: the export is the same report as the screen's, so the numbers AJ/1 to AJ/4 appear
    // in that order in the file.
    let day = date!(2026 - 12 - 07);
    let mut api = sample("s103_export.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = three(&mut api, ty, day);
    let _fresh = insert_before(&mut api, ty, ids[1]);
    let b = books(&api);
    let mut params = ledgerly_api::default_report_params(ReportKind::DayBook, &b).unwrap();
    params.period = Period::new(day, day).unwrap();
    params.as_of = day;
    let file = path_of("s103_export.csv");
    let wrote = api
        .export_report(&params, ExportFormat::Csv, &file)
        .unwrap();
    assert_eq!(wrote.value(), Some(()));
    let text = std::fs::read_to_string(&file).unwrap();
    let places: Vec<usize> = ["AJ/1", "AJ/2", "AJ/3", "AJ/4"]
        .iter()
        .map(|n| text.find(n).unwrap())
        .collect();
    let mut sorted = places.clone();
    sorted.sort_unstable();
    assert_eq!(places, sorted);
}

/// The ledger the first line of `id` posts to.
fn ledger_of(api: &Api, id: VoucherId) -> LedgerId {
    books(api).vouchers.get(&id).unwrap().ledger_lines[0].ledger
}

#[test]
fn a_ledger_lists_the_new_row_in_its_place_and_closes_on_the_same_balance() {
    // derived: every voucher here is a copy of one journal, so each posts the same amount to the
    // ledger; the closing balance is the opening balance plus four postings whichever order they
    // are listed in, and the last running balance is the closing balance.
    let day = date!(2026 - 12 - 08);
    let mut api = sample("s103_ledger.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = three(&mut api, ty, day);
    let ledger = ledger_of(&api, ids[0]);
    let fresh = insert_before(&mut api, ty, ids[1])
        .value()
        .unwrap()
        .posted
        .unwrap()
        .id;
    let mut mine = ids.clone();
    mine.push(fresh);
    let report = report_of(&api, ReportKind::LedgerVouchers(ledger), day, day);
    assert_eq!(listed(&report, &mine), [ids[0], fresh, ids[1], ids[2]]);
    let last = report
        .rows
        .iter()
        .rev()
        .find(|row| row.kind == RowKind::Voucher)
        .unwrap();
    let closing = report
        .rows
        .iter()
        .find(|row| row.label == "Closing Balance")
        .unwrap();
    let running: &Cell = &last.cells[6];
    assert_eq!(running, &closing.cells[6]);
    assert_eq!(running, &report.totals[6]);
}

/// Three vouchers of one type dated 10, 12 and 14 December, numbered 1, 2 and 3 in that order.
fn dated_three(api: &mut Api, ty: VoucherTypeId) -> Vec<VoucherId> {
    [
        date!(2026 - 12 - 10),
        date!(2026 - 12 - 12),
        date!(2026 - 12 - 14),
    ]
    .into_iter()
    .map(|day| post_on(api, ty, day))
    .collect()
}

fn added(outcome: Outcome<CommandResult>) -> VoucherId {
    outcome.value().unwrap().posted.unwrap().id
}

#[test]
fn an_added_voucher_takes_the_number_after_the_last_one_dated_on_or_before_it() {
    // derived (day-book-tally, Add: "the last position of that voucher type for the selected
    // date ... the remaining vouchers ... are renumbered"): the vouchers are AJ/1 (10 Dec), AJ/2
    // (12 Dec) and AJ/3 (14 Dec). Added on 11 Dec, the last voucher on or before it is AJ/1, so
    // it takes AJ/2; the old AJ/2 and AJ/3 become AJ/3 and AJ/4. The Day Book of 10 to 14 Dec
    // reads old 1, new, old 2, old 3.
    let mut api = sample("s103_add_between.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = dated_three(&mut api, ty);
    let new = draft(&api, ty, date!(2026 - 12 - 11));
    let preview = api.add_preview(new.clone()).unwrap().value().unwrap();
    assert_eq!(preview.number, "AJ/2");
    assert_eq!(preview.moved, 2);
    assert_eq!(preview.first, Some(("AJ/2".to_owned(), "AJ/3".to_owned())));
    assert_eq!(preview.last, Some(("AJ/3".to_owned(), "AJ/4".to_owned())));
    assert_eq!(preview.held, None);
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
    let fresh = added(api.add_voucher(new, Some(&preview)).unwrap());
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/3", "AJ/4"]);
    assert_eq!(number_of(&api, fresh), "AJ/2");
    let mut mine = ids.clone();
    mine.push(fresh);
    let report = report_of(
        &api,
        ReportKind::DayBook,
        date!(2026 - 12 - 10),
        date!(2026 - 12 - 14),
    );
    assert_eq!(listed(&report, &mine), [ids[0], fresh, ids[1], ids[2]]);
}

#[test]
fn an_added_voucher_on_the_date_of_one_goes_after_it_and_before_the_later_days() {
    // derived: added on 12 Dec, the last voucher on or before it is AJ/2 (12 Dec), so it takes
    // AJ/3 and only the old AJ/3 (14 Dec) moves, to AJ/4. Added on 14 Dec or later, no voucher
    // is dated after it: it takes AJ/4, nothing moves and the preview says so.
    let mut api = sample("s103_add_same_day.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = dated_three(&mut api, ty);
    let last = draft(&api, ty, date!(2026 - 12 - 14));
    let preview = api.add_preview(last).unwrap().value().unwrap();
    assert_eq!((preview.number.as_str(), preview.moved), ("AJ/4", 0));
    let same = draft(&api, ty, date!(2026 - 12 - 12));
    let fresh = added(api.add_voucher(same, None).unwrap());
    assert_eq!(number_of(&api, fresh), "AJ/3");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/4"]);
}

#[test]
fn a_duplicate_on_another_date_takes_the_last_number_of_that_date() {
    // derived (day-book-tally, Duplicate: with a changed date it "will take the last voucher
    // number of that particular voucher type of the new date"): duplicating AJ/1 to 13 Dec, the
    // last voucher on or before 13 Dec is AJ/2 (12 Dec), so the copy takes AJ/3 and the old
    // AJ/3 (14 Dec) becomes AJ/4. The copy keeps the original's lines.
    let mut api = sample("s103_duplicate.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let ids = dated_three(&mut api, ty);
    let copy = api
        .duplicate_voucher(ids[0], Some(date!(2026 - 12 - 13)))
        .unwrap()
        .value()
        .unwrap();
    let lines = copy.ledger_lines.len();
    let fresh = added(api.add_voucher(copy, None).unwrap());
    assert_eq!(number_of(&api, fresh), "AJ/3");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/4"]);
    assert_eq!(
        books(&api).vouchers.get(&fresh).unwrap().ledger_lines.len(),
        lines
    );
}

#[test]
fn a_held_number_gives_a_choice_and_each_choice_is_kept() {
    // derived: an e-way bill is recorded for AJ/2 (14 Dec). Added on 12 Dec the voucher would
    // go before AJ/2 and move it, which the portal's record forbids. The preview does not refuse:
    // it names AJ/2 in `held` and gives the next free number AJ/3 with nothing moving. Going back
    // writes nothing. Saving with the next free number writes AJ/3 and leaves AJ/2 alone.
    let mut api = sample("s103_held.ledgerly");
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber, false);
    let first = post_on(&mut api, ty, date!(2026 - 12 - 10));
    let second = post_on(&mut api, ty, date!(2026 - 12 - 14));
    let answer = EwbAnswer {
        ewb_no: 123_456_789_012,
        generated_at: datetime!(2026-12-15 10:00 +05:30),
        valid_until: None,
    };
    api.record_ewb(second, &answer).unwrap().value().unwrap();
    let new = draft(&api, ty, date!(2026 - 12 - 12));
    let preview = api.add_preview(new.clone()).unwrap().value().unwrap();
    assert_eq!((preview.number.as_str(), preview.moved), ("AJ/3", 0));
    let why = preview.held.clone().unwrap();
    assert!(why.contains("'AJ/2'"), "{why}");
    assert!(why.contains("e-way bill"), "{why}");
    // Going back: the preview wrote nothing.
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/1", "AJ/2"]);
    let fresh = added(api.add_voucher(new, Some(&preview)).unwrap());
    assert_eq!(number_of(&api, fresh), "AJ/3");
    assert_eq!(numbers_of(&api, &[first, second]), ["AJ/1", "AJ/2"]);
}

#[test]
fn a_type_that_retains_its_numbers_adds_without_a_question() {
    // derived: under Retain Original Voucher No. an add on an earlier date is not refused and
    // nothing moves: it takes the next free number, AJ/4, and the three old numbers stay.
    let mut api = sample("s103_keeps.ledgerly");
    let retain = make_type(&mut api, "Adjust R", "AJ/", Renumbering::Retain, false);
    let ids = dated_three(&mut api, retain);
    let new = draft(&api, retain, date!(2026 - 12 - 11));
    let preview = api.add_preview(new.clone()).unwrap().value().unwrap();
    assert_eq!((preview.number.as_str(), preview.moved), ("AJ/4", 0));
    assert_eq!(preview.held, None);
    let fresh = added(api.add_voucher(new, Some(&preview)).unwrap());
    assert_eq!(number_of(&api, fresh), "AJ/4");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
}

#[test]
fn a_type_whose_numbers_never_move_is_added_to_on_an_earlier_date() {
    // derived: the type keeps its numbers (the flag every sales series carries) and is set to
    // Renumber. Alt+I before a voucher is refused for it (round s102), but an add on an earlier
    // date must not be: it takes the next free number AJ/4 and AJ/1 to AJ/3 stay.
    let mut api = sample("s103_never_moves.ledgerly");
    let ty = make_type(&mut api, "Adjust K", "AJ/", Renumbering::Renumber, true);
    let ids = dated_three(&mut api, ty);
    let new = draft(&api, ty, date!(2026 - 12 - 11));
    let preview = api.add_preview(new.clone()).unwrap().value().unwrap();
    assert_eq!((preview.number.as_str(), preview.moved), ("AJ/4", 0));
    assert_eq!(preview.held, None);
    let fresh = added(api.add_voucher(new, Some(&preview)).unwrap());
    assert_eq!(number_of(&api, fresh), "AJ/4");
    assert_eq!(numbers_of(&api, &ids), ["AJ/1", "AJ/2", "AJ/3"]);
}
