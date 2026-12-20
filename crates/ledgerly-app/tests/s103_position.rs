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
    Api, Cell, Command, CommandResult, DrillKey, ExportFormat, Report, ReportKind, RowKind,
};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Period, VoucherId, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher, VoucherType,
};
use time::OffsetDateTime;
use time::macros::date;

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
fn make_type(api: &mut Api, name: &str, prefix: &str, renumber: Renumbering) -> VoucherTypeId {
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
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber);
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
    let ty_a = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber);
    let ty_b = make_type(&mut api, "Adjust B", "BJ/", Renumbering::Renumber);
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
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber);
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
    let ty = make_type(&mut api, "Adjust A", "AJ/", Renumbering::Renumber);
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
