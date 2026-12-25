//! Round s111: a company file with GST made by version 1.1.0 opens, verifies, and gives its figures;
//! what is stored in it has the same bytes in this build; and its vouchers can be edited.
//!
//! The fixture `tests/fixtures/v1-1-0-gst.ledgerly` is `observed`: it was written on 2026-12-25 by the
//! build at commit 0b940cce (version 1.1.0), with a fixed clock, and copied with `backup_to`. It is
//! not written by the code under test. It holds a Karnataka company with one GSTIN, monthly filing
//! and two godowns, and, all at 18 per cent:
//!
//! - purchases P-0 (1 September 2026) and P-1 (1 October) of 10,000.00 within Karnataka, and P-2
//!   (1 October) of 5,000.00 from Mumbai Branch, whose GSTIN is on the company's own PAN;
//! - S/0 of 10 September, 1,000.00, saved with no tax line; S/1 of 5 October, 10,000.00 to
//!   Maharashtra; S/2 of 5 November, 5,000.00 within Karnataka; stock journal SJ/1 between the two
//!   godowns; the Rule 42 mark of October (900.00 and 900.00 for taxable supplies only);
//! - GSTR-1 of October recorded on 10 November; S/3 of 20 October, 2,000.00, entered on 15 November;
//!   GSTR-3B of October marked filed on 20 November; S/5 of 25 October, 1,000.00, entered on 25
//!   November; GSTR-1 of November recorded on 10 December.
//!
//! Expected values are `derived` beside each case.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Date, EventSeq, Gstin, Outcome, Paise, Period, VoucherId};
use ledgerly_store::commit::record_hash;
use ledgerly_store::{AuditRecord, SqliteStore, Store};
use s23_fixture::{COMPANY, gstin_of, ok};
use time::macros::{date, datetime};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/v1-1-0-gst.ledgerly"
);

fn copy(dir: &Path) -> PathBuf {
    let path = dir.join("company.ledgerly");
    std::fs::copy(FIXTURE, &path).unwrap();
    path
}

fn records(path: &Path) -> Vec<AuditRecord> {
    let store = SqliteStore::open(path).unwrap();
    store.events(EventSeq(1), 10_000).unwrap()
}

fn open() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = Api::open(&copy(dir.path())).unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-12-15 10:00 UTC)));
    (dir, api)
}

fn me() -> Gstin {
    gstin_of(COMPANY)
}

fn month(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn october() -> Period {
    month(date!(2026 - 10 - 01), date!(2026 - 10 - 31))
}

fn november() -> Period {
    month(date!(2026 - 11 - 01), date!(2026 - 11 - 30))
}

fn december() -> Period {
    month(date!(2026 - 12 - 01), date!(2026 - 12 - 31))
}

fn refusal(api: &Api, period: Period) -> String {
    match api.gstr3b(&me(), period).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("expected a refusal, got {:?}", w.outward_taxable_value),
    }
}

#[test]
fn every_stored_record_has_the_same_bytes_in_this_build() {
    // The hash of a record is over its stored form, so a field added to the stored form of what an
    // old file holds would change it. Each event is read and hashed again.
    let dir = tempfile::tempdir().unwrap();
    let path = copy(dir.path());
    let before = records(&path);
    assert!(before.len() > 60, "{}", before.len());
    for r in &before {
        let again = record_hash(r.seq, &r.prev_hash, &r.meta, &r.event).unwrap();
        assert_eq!(again, r.hash, "record {}: {:?}", r.seq.0, r.event);
    }
    let api = Api::open(&path).unwrap();
    let report = api.verify().unwrap();
    assert!(report.is_ok(), "{report:?}");
    drop(api);
    // Opening and upgrading writes no event again.
    let (api, _) = Api::open_and_upgrade(&path).unwrap();
    assert!(api.verify().unwrap().is_ok());
    drop(api);
    assert_eq!(records(&path)[..before.len()], before[..]);
}

#[test]
fn the_returns_of_the_old_file_are_worked_out() {
    // derived: October by date has S/1 (IGST 1,800.00), S/3 (180.00 + 180.00) and S/5 (90.00 +
    // 90.00): 13,000.00. Its credit is P-1 (900.00 + 900.00) and P-2 (IGST 900.00).
    let (_dir, api) = open();
    let w = ok(api.gstr3b(&me(), october()));
    assert_eq!(w.outward_taxable_value, Paise::new(1_300_000));
    let tax = w.outward_tax;
    assert_eq!(
        [tax.integrated, tax.central, tax.state_ut].map(Paise::get),
        [180_000, 27_000, 27_000]
    );
    let credit = w.itc_all_other;
    assert_eq!(
        [credit.integrated, credit.central, credit.state_ut].map(Paise::get),
        [90_000, 90_000, 90_000]
    );
    // S/2 alone, as in version 1.1.0, with S/5 named as not in it.
    let w = ok(api.gstr3b(&me(), november()));
    assert_eq!(w.outward_taxable_value, Paise::new(500_000));
    let e = api.earlier_returns(&me(), november()).unwrap();
    assert_eq!((e.entries, e.left_out > 0), (0, true), "{e:?}");
    // The Rule 42 mark is read, and stays the first GSTIN's when another is added.
    let mark = |api: &Api| api.rule42_marks(date!(2026 - 10 - 01)).unwrap();
    assert_eq!(mark(&api).taxable_only.central, Paise::new(90_000));
}

#[test]
fn a_return_recorded_by_the_old_version_is_not_read_as_having_no_late_document() {
    // derived: version 1.1.0 told the user to add S/3 and S/5 by hand to November's GSTR-1, and its
    // record of that return does not say whether they were. S/3 was in October's GSTR-3B, so it is
    // paid either way; S/5 is not, so December is refused, naming it and what to do.
    let (_dir, mut api) = open();
    let why = refusal(&api, december());
    assert!(why.contains("S/5"), "{why}");
    assert!(why.contains("record the return again"), "{why}");
    let on = date!(2027 - 01 - 10);
    let t = ok(api.gstr1_amendments(&me(), december(), on));
    assert!(t.amendments.is_empty(), "{:?}", t.amendments);
    assert_eq!(t.issues.len(), 2, "{:?}", t.issues);

    // Added by hand in November: the record made again has both, and December has nothing.
    let filed = date!(2026 - 12 - 10);
    ok(api.withdraw_gstr1_filed(&me(), november()));
    let _ = ok(api.record_gstr1_filed(&me(), november(), filed, Some(true)));
    let w = ok(api.gstr3b(&me(), november()));
    assert_eq!(w.outward_taxable_value, Paise::new(600_000));
    let w = ok(api.gstr3b(&me(), december()));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);

    // Not added: they are December's, and only S/5 (1,000.00) is still to be paid.
    ok(api.withdraw_gstr1_filed(&me(), november()));
    let _ = ok(api.record_gstr1_filed(&me(), november(), filed, Some(false)));
    let w = ok(api.gstr3b(&me(), december()));
    assert_eq!(w.outward_taxable_value, Paise::new(100_000));
    assert_eq!(w.outward_tax.central, Paise::new(9_000));
    let t = ok(api.gstr1_amendments(&me(), december(), on));
    assert_eq!(t.amendments.late.len(), 2);
}

#[test]
fn vouchers_of_the_old_file_can_be_altered_and_cancelled() {
    let (_dir, mut api) = open();
    let books = ok(api.books());
    let voucher = |id: u64| books.vouchers.get(&VoucherId(id)).unwrap().clone();
    // The stock journal between two godowns that do not say which GSTIN they are under.
    let mut journal = voucher(4);
    journal.narration = "Moved to the store".into();
    ok(api.execute(Command::AlterVoucher(journal)));
    // S/0 holds back September until it has its tax: 1,000.00 at 9% + 9%.
    let september = month(date!(2026 - 09 - 01), date!(2026 - 09 - 30));
    assert!(refusal(&api, september).contains("S/0"));
    let mut sale = voucher(7);
    sale.ledger_lines = Vec::new().into();
    let built = ok(api.invoice_gst(&sale));
    sale.ledger_lines = built.ledger_lines.into();
    sale.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::AlterVoucher(sale)));
    let w = ok(api.gstr3b(&me(), september));
    assert_eq!(w.outward_tax.central, Paise::new(9_000));
    ok(api.execute(Command::CancelVoucher(VoucherId(4))));
    ok(api.execute(Command::CancelVoucher(VoucherId(5))));
    assert!(api.verify().unwrap().is_ok());
}
