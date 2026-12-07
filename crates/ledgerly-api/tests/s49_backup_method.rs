//! Round s49: the method of a scheduled backup, Incremental (the default) or Full.
//!
//! Provenance (`derived`): TallyPrime help, "Local Backup"
//! (<https://help.tallysolutions.com/local-backup/>, read 2026-12-07): "Incremental (default,
//! recommended): Takes a full backup once, and only backs up changes made since the last
//! backup." and "Full: Takes a complete backup every time." So a company with no stored method is
//! Incremental; the first scheduled backup is full and the next holds the changes; with Full each
//! is full. "Restore Backup Data" (<https://help.tallysolutions.com/restore-backup-data/>, read
//! 2026-12-07): "In case of scheduled backups, you have the flexibility to restore the specific
//! version", so a version of changes restores to the same books as the company had then.
//! Ledgerly's own rule (DELIBERATE): an encrypted company is always backed up in full, so its
//! changes never reach a plain file.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{
    Api, BackupDays, BackupFrequency, BackupKind, BackupMethod, BackupSettings, DEFAULT_KEEP,
    backup_method_from_word, backup_method_word, restore_backup,
};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn at(when: OffsetDateTime) -> Clock {
    Clock::Fixed(when)
}

fn new_company(dir: &Path) -> Api {
    match Api::create_company(
        &dir.join("traders.ledgerly"),
        &company(),
        at(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap()
    {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn daily(api: &mut Api) {
    api.set_backup_settings(&BackupSettings {
        folder: None,
        frequency: BackupFrequency::Daily,
        keep: DEFAULT_KEEP,
    })
    .unwrap();
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

/// An audited change between two backups, so the second has something to hold.
fn change_something(api: &mut Api, dates: Vec<u8>) {
    api.set_backup_days(&BackupDays {
        weekdays: Vec::new(),
        dates,
    })
    .unwrap();
}

#[test]
fn a_company_with_no_stored_method_backs_up_incrementally_and_full_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    assert_eq!(api.backup_method().unwrap(), BackupMethod::Incremental);
    api.set_backup_method(BackupMethod::Full).unwrap();
    let file = api.company_file().to_owned();
    drop(api);
    let api = Api::open(&file).unwrap();
    assert_eq!(api.backup_method().unwrap(), BackupMethod::Full);
}

#[test]
fn incremental_takes_a_full_backup_once_and_then_the_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    daily(&mut api);
    api.set_clock(at(datetime!(2026-11-21 11:00 UTC)));
    let first = api.run_scheduled_backup().unwrap().unwrap();
    assert_eq!(
        name(&first.path),
        "traders-scheduled-20261121T110000Z.ledgerly"
    );
    change_something(&mut api, vec![1]);
    api.set_clock(at(datetime!(2026-11-22 11:00 UTC)));
    let second = api.run_scheduled_backup().unwrap().unwrap();
    assert_eq!(
        name(&second.path),
        "traders-changes-20261122T110000Z.ledgerly"
    );
    let kinds: Vec<BackupKind> = api.backups().unwrap().iter().map(|b| b.kind).collect();
    assert_eq!(kinds, vec![BackupKind::Changes, BackupKind::Scheduled]);
    // A backup of changes counts as the last scheduled one: nothing more is due today.
    api.set_clock(at(datetime!(2026-11-22 18:00 UTC)));
    assert!(!api.scheduled_backup_due().unwrap());
    // Restoring the version of changes gives the books as they were when it was taken.
    let target = dir.path().join("restored.ledgerly");
    let restored = restore_backup(&second.path, &target).unwrap();
    assert!(restored.verify.is_ok());
    let reopened = Api::open(&target).unwrap();
    assert_eq!(reopened.books().unwrap(), api.books().unwrap());
    assert_eq!(reopened.backup_days().unwrap().dates, vec![1]);
}

#[test]
fn full_takes_a_complete_backup_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    daily(&mut api);
    api.set_backup_method(BackupMethod::Full).unwrap();
    api.set_clock(at(datetime!(2026-11-21 11:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    change_something(&mut api, vec![2]);
    api.set_clock(at(datetime!(2026-11-22 11:00 UTC)));
    let second = api.run_scheduled_backup().unwrap().unwrap();
    assert_eq!(
        name(&second.path),
        "traders-scheduled-20261122T110000Z.ledgerly"
    );
}

#[test]
fn an_encrypted_company_is_always_backed_up_in_full() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    daily(&mut api);
    let _key = api.encrypt_company("vault-pass").unwrap();
    api.set_clock(at(datetime!(2026-11-21 11:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    change_something(&mut api, vec![3]);
    api.set_clock(at(datetime!(2026-11-22 11:00 UTC)));
    let second = api.run_scheduled_backup().unwrap().unwrap();
    assert_eq!(
        name(&second.path),
        "traders-scheduled-20261122T110000Z.ledgerly"
    );
    assert!(ledgerly_api::is_encrypted_backup(&second.path).unwrap());
}

#[test]
fn a_company_encrypted_after_a_plain_backup_never_writes_its_changes_in_plain() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    daily(&mut api);
    api.set_clock(at(datetime!(2026-11-21 11:00 UTC)));
    let plain = api.run_scheduled_backup().unwrap().unwrap();
    assert!(!ledgerly_api::is_encrypted_backup(&plain.path).unwrap());
    let _key = api.encrypt_company("vault-pass").unwrap();
    change_something(&mut api, vec![4]);
    api.set_clock(at(datetime!(2026-11-22 11:00 UTC)));
    let second = api.run_scheduled_backup().unwrap().unwrap();
    assert_eq!(
        name(&second.path),
        "traders-scheduled-20261122T110000Z.ledgerly"
    );
    assert!(ledgerly_api::is_encrypted_backup(&second.path).unwrap());
}

#[test]
fn the_stored_words_are_incremental_and_full_and_no_other_is_read() {
    assert_eq!(backup_method_word(BackupMethod::Incremental), "incremental");
    assert_eq!(backup_method_word(BackupMethod::Full), "full");
    assert_eq!(
        backup_method_from_word("incremental"),
        Some(BackupMethod::Incremental)
    );
    assert_eq!(backup_method_from_word("full"), Some(BackupMethod::Full));
    assert_eq!(backup_method_from_word("differential"), None);
}
