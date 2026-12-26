//! Round s111 review: what is left in the folder when an e-invoice export cannot be recorded.
//!
//! provenance: derived from the export's own rule (`ledgerly_api`, `einvoice_exported`): the files go only
//! when their record was certainly not saved. A record that was saved, or may have been, with its
//! file gone would list an invoice as exported that nobody can upload. The failures are made with a
//! trigger in the company file: one refuses the new record, the other spoils it once it is saved,
//! so that reading it back fails. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::path::{Path, PathBuf};

use ledgerly_api::ApiError;
use ledgerly_core::Clock;
use ledgerly_model::BaseVoucherKind;
use s23_fixture::{KA_BUYER, company_file, note_of, ok, save_note};
use time::macros::{date, datetime};

const FILE: &str = "e-invoices-20261007-101500-1.json";

/// Exports SI/0001 with `trigger` in the company file; the error and the files left.
fn export_with(trigger: &str) -> (ApiError, Vec<PathBuf>) {
    let (dir, mut api) = company_file();
    api.set_clock(Clock::Fixed(datetime!(2026-10-07 10:15:00 +05:30)));
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let company = files_in(dir.path())
        .into_iter()
        .find(|p| p.extension().is_some_and(|e| e == "ledgerly"))
        .unwrap();
    rusqlite::Connection::open(company)
        .unwrap()
        .execute_batch(trigger)
        .unwrap();
    let out = api.export_einvoices(date!(2026 - 10 - 01), date!(2026 - 10 - 31), &[id], &folder);
    (out.unwrap_err(), files_in(&folder))
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).unwrap();
    entries.map(|e| e.unwrap().path()).collect()
}

#[test]
fn files_stay_and_are_named_when_the_record_was_saved_and_cannot_be_read() {
    let (error, left) = export_with(
        "CREATE TRIGGER spoil AFTER INSERT ON events
         BEGIN UPDATE events SET event = X'00' WHERE seq = NEW.seq; END;",
    );
    assert_eq!(left.len(), 1, "{error}");
    let path = left.first().unwrap();
    assert!(path.ends_with(FILE));
    let said = error.to_string();
    assert!(said.contains(&path.display().to_string()), "{said}");
}

#[test]
fn files_go_when_the_record_was_not_saved() {
    let (error, left) = export_with(
        "CREATE TRIGGER refuse BEFORE INSERT ON events
         BEGIN SELECT RAISE(ABORT, 'no room'); END;",
    );
    assert!(left.is_empty(), "{error}: {left:?}");
}
