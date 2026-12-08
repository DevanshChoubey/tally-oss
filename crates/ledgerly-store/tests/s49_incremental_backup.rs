//! Round s49 tests: incremental scheduled backups, their restore, and their rotation.
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Local Backup" (<https://help.tallysolutions.com/local-backup/>, read
//!   2026-12-07): the method of a scheduled backup is "Incremental (default, recommended): Takes a
//!   full backup once, and only backs up changes made since the last backup." or "Full: Takes a
//!   complete backup every time."; "No. of Restorable Versions" (default 7, 1 to 366) "defines
//!   how many past backups TallyPrime will keep for restoration".
//! - TallyPrime help, "Restore Backup Data" (<https://help.tallysolutions.com/restore-backup-data/>,
//!   read 2026-12-07): "In case of scheduled backups, you have the flexibility to restore the
//!   specific version."
//! - Neither page says how the changes are stored, chained or rotated. Ledgerly's own rules (kept
//!   in `design/PARITY-GAPS.md` as DELIBERATE), which these tests pin:
//!   - a changes file is named `<stem>-changes-<stamp>.ledgerly`, and it is not a company file;
//!   - restoring any version gives exactly the company file a full backup taken at the same
//!     moment gives: every table, row for row, and an audit chain that verifies;
//!   - a full is taken instead of changes when there is no scheduled backup to build on, when the
//!     company's log does not continue the last one, or when the chain already has `keep` files;
//!   - rotation removes a full only together with its changes, once none of the newest `keep`
//!     versions needs it;
//!   - a link that is missing or damaged refuses the restore and leaves nothing at the target.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Month, OffsetDateTime, SignedAmount, StateCode,
    UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, Company, EntityKind, Features, Group, LedgerLine, MasterSnapshot, NegativeStockPolicy,
    Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::backup::{
    BackupKind, BackupMethod, list_backups, prune_scheduled, restore_from, restore_verified,
    write_backup, write_scheduled_backup,
};
use ledgerly_store::commit::COMPANY_RECORD_KEY;
use ledgerly_store::verify::write_checkpoint;
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store, StoreError};
use rusqlite::Connection;
use rusqlite::types::Value;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(7),
        name: "Example Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
        books_begin: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn day(n: i64) -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH + time::Duration::days(n))
}

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

fn line(ledger: u64, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger: LedgerId(ledger),
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn voucher(id: u64, date_day: u8) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1),
        number: Some(format!("V{id}").into()),
        series: None,
        date: Date::from_calendar_date(2026, Month::May, date_day).unwrap(),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(10, SignedAmount::dr(ledgerly_core::Paise::new(1_000))),
            line(20, SignedAmount::cr(ledgerly_core::Paise::new(1_000))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn group(id: u64, name: &str) -> Event {
    Event::MasterCreated(MasterSnapshot::Group(Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        parent: None,
        reserved: None,
        nature: None,
        affects_gross_profit: false,
        tally: None,
    }))
}

/// A company file with projections maintained, a group and a voucher.
fn populated(dir: &Path) -> SqliteStore {
    let mut store = SqliteStore::create(&dir.join("books.ledgerly"), &company(), day(0)).unwrap();
    store.enable_projections().unwrap();
    store
        .commit(
            &[
                group(1, "Sundry Debtors"),
                Event::VoucherPosted(voucher(1, 10)),
            ],
            &meta(),
        )
        .unwrap();
    store
}

fn post(store: &mut SqliteStore, id: u64, date_day: u8) {
    store
        .commit(&[Event::VoucherPosted(voucher(id, date_day))], &meta())
        .unwrap();
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

/// Every table of the file at `path`, row for row, by table name.
fn tables(path: &Path) -> BTreeMap<String, Vec<Vec<Value>>> {
    let conn = Connection::open(path).unwrap();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut out = BTreeMap::new();
    for table in names {
        let mut stmt = conn
            .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY 1, 2"))
            .unwrap();
        let width = stmt.column_count();
        let rows: Vec<Vec<Value>> = stmt
            .query_map([], |r| (0..width).map(|i| r.get::<_, Value>(i)).collect())
            .unwrap()
            .map(Result::unwrap)
            .collect();
        out.insert(table, rows);
    }
    out
}

fn restored_tables(backup: &Path, target: &Path) -> BTreeMap<String, Vec<Vec<Value>>> {
    let (store, report) = restore_verified(backup, target).unwrap();
    assert!(report.is_ok(), "the restored chain verifies");
    drop(store);
    tables(target)
}

#[test]
fn the_first_scheduled_backup_is_full_and_the_next_holds_only_the_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    let full = write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    assert_eq!(name(&full), "books-scheduled-19700102T000000Z.ledgerly");
    post(&mut store, 2, 11);
    let changes =
        write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    assert_eq!(name(&changes), "books-changes-19700103T000000Z.ledgerly");
    let list = list_backups(&to, store.path()).unwrap();
    let kinds: Vec<BackupKind> = list.iter().map(|b| b.kind).collect();
    assert_eq!(kinds, vec![BackupKind::Changes, BackupKind::Scheduled]);
    // The changes file holds the one new record only, not the whole log.
    let conn = Connection::open(&changes).unwrap();
    let seqs: Vec<i64> = conn
        .prepare("SELECT seq FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(seqs, vec![3]);
}

#[test]
fn a_changes_file_alone_is_not_a_company_file_and_restore_from_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    post(&mut store, 2, 11);
    let changes =
        write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    assert!(matches!(
        SqliteStore::open(&changes),
        Err(StoreError::NotACompanyFile(_))
    ));
    let target = dir.path().join("restored.ledgerly");
    assert!(matches!(
        restore_from(&changes, &target),
        Err(StoreError::NotACompanyFile(_))
    ));
    assert!(!target.exists());
}

#[test]
fn restoring_any_version_gives_exactly_what_a_full_backup_at_that_moment_gives() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    let manual = dir.path().join("manual");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();

    // Between backups: records, a password hash (kept outside the log), a change of the company
    // record (kept in `meta`), and a checkpoint (upserted per day).
    post(&mut store, 2, 11);
    store
        .set_credential(UserId(2), "$argon2id$v=19$first")
        .unwrap();
    let mut renamed = company();
    renamed.name = "Example Traders Pvt Ltd".to_owned();
    store
        .commit(
            &[Event::SettingChanged {
                key: COMPANY_RECORD_KEY.to_owned(),
                before: serde_json::to_string(&company()).unwrap(),
                after: serde_json::to_string(&renamed).unwrap(),
            }],
            &meta(),
        )
        .unwrap();
    write_checkpoint(
        &mut store,
        Date::from_calendar_date(1970, Month::January, 1).unwrap(),
        &meta(),
    )
    .unwrap();
    let first_changes =
        write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    let full_then = write_backup(&store, &manual, day(2), BackupKind::Manual).unwrap();

    // Then more records and a changed password; the checkpoint of the same day moves forward.
    post(&mut store, 3, 12);
    post(&mut store, 4, 12);
    store
        .set_credential(UserId(2), "$argon2id$v=19$second")
        .unwrap();
    write_checkpoint(
        &mut store,
        Date::from_calendar_date(1970, Month::January, 1).unwrap(),
        &meta(),
    )
    .unwrap();
    let second_changes =
        write_scheduled_backup(&store, &to, day(3), BackupMethod::Incremental, 7).unwrap();
    let full_now = write_backup(&store, &manual, day(3), BackupKind::Manual).unwrap();
    assert!(name(&second_changes).contains("-changes-"));

    let expected_then = restored_tables(&full_then, &dir.path().join("a.ledgerly"));
    let got_then = restored_tables(&first_changes, &dir.path().join("b.ledgerly"));
    assert_eq!(got_then, expected_then);
    let expected_now = restored_tables(&full_now, &dir.path().join("c.ledgerly"));
    let got_now = restored_tables(&second_changes, &dir.path().join("d.ledgerly"));
    assert_eq!(got_now, expected_now);
    // The tables kept beside the log were rebuilt and agree with a replay of it.
    let reopened = SqliteStore::open(&dir.path().join("d.ledgerly")).unwrap();
    let report = ledgerly_store::backup::rebuild_projections_and_compare(&reopened).unwrap();
    assert!(report.is_match(), "{report:?}");
    assert_eq!(report.stored.vouchers, 4);
}

#[test]
fn a_backup_with_no_new_records_still_keeps_a_changed_password() {
    let dir = tempfile::tempdir().unwrap();
    let store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    store
        .set_credential(UserId(3), "$argon2id$v=19$only")
        .unwrap();
    let changes =
        write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    assert!(name(&changes).contains("-changes-"));
    let full = write_backup(&store, &dir.path().join("m"), day(2), BackupKind::Manual).unwrap();
    assert_eq!(
        restored_tables(&changes, &dir.path().join("x.ledgerly")),
        restored_tables(&full, &dir.path().join("y.ledgerly"))
    );
}

#[test]
fn the_full_method_takes_a_full_backup_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Full, 7).unwrap();
    post(&mut store, 2, 11);
    let second = write_scheduled_backup(&store, &to, day(2), BackupMethod::Full, 7).unwrap();
    assert_eq!(name(&second), "books-scheduled-19700103T000000Z.ledgerly");
}

#[test]
fn a_chain_of_keep_files_starts_a_new_full_and_keep_one_is_always_full() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    let mut kinds = Vec::new();
    for n in 1_i64..=4 {
        post(&mut store, 10 + n.unsigned_abs(), 11);
        let path =
            write_scheduled_backup(&store, &to, day(n), BackupMethod::Incremental, 3).unwrap();
        kinds.push(name(&path).contains("-changes-"));
    }
    // Keep 3: a full, two changes, then a new full.
    assert_eq!(kinds, vec![false, true, true, false]);
    let other = dir.path().join("other");
    for n in 1_i64..=2 {
        post(&mut store, 20 + n.unsigned_abs(), 11);
        let path =
            write_scheduled_backup(&store, &other, day(n), BackupMethod::Incremental, 1).unwrap();
        assert!(name(&path).contains("-scheduled-"), "keep 1 is always full");
    }
}

#[test]
fn rotation_removes_a_full_only_with_its_changes_once_no_kept_version_needs_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    let manual = write_backup(&store, &to, day(0), BackupKind::Manual).unwrap();
    let f1 = write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 2).unwrap();
    post(&mut store, 2, 11);
    let c1 = write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 2).unwrap();
    assert_eq!(
        prune_scheduled(&to, store.path(), 2).unwrap(),
        Vec::<PathBuf>::new()
    );
    post(&mut store, 3, 11);
    let f2 = write_scheduled_backup(&store, &to, day(3), BackupMethod::Incremental, 2).unwrap();
    assert!(name(&f2).contains("-scheduled-"));
    // The newest two are f2 and c1; c1 needs f1, so nothing goes.
    assert_eq!(
        prune_scheduled(&to, store.path(), 2).unwrap(),
        Vec::<PathBuf>::new()
    );
    post(&mut store, 4, 11);
    let c2 = write_scheduled_backup(&store, &to, day(4), BackupMethod::Incremental, 2).unwrap();
    // The newest two are c2 and f2: f1 and c1 go together, oldest first.
    assert_eq!(
        prune_scheduled(&to, store.path(), 2).unwrap(),
        vec![f1.clone(), c1.clone()]
    );
    assert!(manual.exists() && f2.exists() && c2.exists());
    // What is left still restores.
    restore_verified(&c2, &dir.path().join("r.ledgerly")).unwrap();
}

#[test]
fn a_missing_full_refuses_the_restore_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    let full = write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    post(&mut store, 2, 11);
    let changes =
        write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    std::fs::remove_file(&full).unwrap();
    let target = dir.path().join("restored.ledgerly");
    let err = restore_verified(&changes, &target).unwrap_err();
    assert!(
        matches!(&err, StoreError::BackupChain(m) if m.contains("books-changes-19700103T000000Z.ledgerly")),
        "{err:?}"
    );
    assert!(!target.exists());
    // And the next scheduled backup is a full one, since the changes no longer restore.
    post(&mut store, 3, 11);
    let next = write_scheduled_backup(&store, &to, day(3), BackupMethod::Incremental, 7).unwrap();
    assert!(name(&next).contains("-scheduled-"));
}

#[test]
fn a_damaged_changes_file_refuses_the_restore_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    post(&mut store, 2, 11);
    let first = write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    post(&mut store, 3, 12);
    let second = write_scheduled_backup(&store, &to, day(3), BackupMethod::Incremental, 7).unwrap();
    // One byte of a stored record of the first changes file flipped; its hash column left alone.
    let conn = Connection::open(&first).unwrap();
    let mut event: Vec<u8> = conn
        .query_row("SELECT event FROM events LIMIT 1", [], |r| r.get(0))
        .unwrap();
    let last = event.len() - 1;
    event[last] ^= 0x01;
    conn.execute("UPDATE events SET event = ?1", [event])
        .unwrap();
    drop(conn);
    let target = dir.path().join("restored.ledgerly");
    assert!(restore_verified(&second, &target).is_err());
    assert!(!target.exists());
}

#[test]
fn a_full_is_taken_when_the_company_log_does_not_continue_the_last_backup() {
    let dir = tempfile::tempdir().unwrap();
    let store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    drop(store);
    // Another company file of the same name, whose log went another way, backs up to the same
    // folder (for example a copy restored from an older backup).
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let mut other =
        SqliteStore::create(&elsewhere.join("books.ledgerly"), &company(), day(0)).unwrap();
    other.enable_projections().unwrap();
    // As long as the backed-up log and longer, so only the records' hashes tell them apart.
    other
        .commit(
            &[group(5, "Other"), group(6, "Another"), group(7, "A third")],
            &meta(),
        )
        .unwrap();
    let path = write_scheduled_backup(&other, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    assert!(name(&path).contains("-scheduled-"));
}

#[test]
fn a_full_is_taken_when_the_tables_beside_the_log_were_switched_on_since() {
    let dir = tempfile::tempdir().unwrap();
    let mut store =
        SqliteStore::create(&dir.path().join("books.ledgerly"), &company(), day(0)).unwrap();
    store
        .commit(&[group(1, "Sundry Debtors")], &meta())
        .unwrap();
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(1), BackupMethod::Incremental, 7).unwrap();
    store.enable_projections().unwrap();
    let path = write_scheduled_backup(&store, &to, day(2), BackupMethod::Incremental, 7).unwrap();
    assert!(name(&path).contains("-scheduled-"));
}

#[test]
fn a_full_is_taken_when_the_clock_is_behind_the_last_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = populated(dir.path());
    let to = dir.path().join("backups");
    write_scheduled_backup(&store, &to, day(5), BackupMethod::Incremental, 7).unwrap();
    post(&mut store, 2, 11);
    // Changes stamped before the backup they build on could not be found again.
    let path = write_scheduled_backup(&store, &to, day(4), BackupMethod::Incremental, 7).unwrap();
    assert!(name(&path).contains("-scheduled-"));
}
