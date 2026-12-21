//! Round s32: restoring a backup of an encrypted company.
//!
//! Provenance (`derived`): a backup of an encrypted company is itself encrypted (round s23,
//! `ledgerly_store` module `vault`), so restoring it needs the vault password the company had when
//! the backup was taken, or the recovery key, which never changes (`Api::change_vault_password`:
//! "the recovery key keeps working"). The restored file stays encrypted; the plain restore refuses
//! an encrypted backup and says it is encrypted.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{
    Api, ApiError, StoreError, VaultSecret, is_encrypted_backup, open_vault, restore_backup,
    restore_encrypted_backup,
};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::macros::{date, datetime};

const PASSWORD: &str = "monsoon ledger seventeen";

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

fn new_company(dir: &Path) -> Api {
    match Api::create_company(
        &dir.join("traders.ledgerly"),
        &company(),
        Clock::Fixed(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap()
    {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_backup_taken_before_a_password_change_restores_with_the_old_password_or_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    let key = api.encrypt_company(PASSWORD).unwrap();
    let backup = api.back_up_now().unwrap();
    api.change_vault_password("a new password").unwrap();
    assert!(is_encrypted_backup(&backup).unwrap());

    let target = dir.path().join("restored.ledgerly");
    let err = restore_encrypted_backup(&backup, &target, VaultSecret::Password("a new password"))
        .unwrap_err();
    assert!(
        matches!(err, ApiError::Store(StoreError::VaultRefused(_))),
        "{err:?}"
    );
    assert!(!target.exists());

    let restored =
        restore_encrypted_backup(&backup, &target, VaultSecret::Password(PASSWORD)).unwrap();
    assert_eq!(restored.path, target);
    assert!(restored.verify.is_ok());
    let reopened = open_vault(&target, VaultSecret::Password(PASSWORD)).unwrap();
    assert!(reopened.is_encrypted());
    match reopened.books().unwrap() {
        Outcome::Value(books) => assert_eq!(books.company.name, "Test Traders"),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    drop(reopened);

    let by_key = dir.path().join("by-key.ledgerly");
    restore_encrypted_backup(&backup, &by_key, VaultSecret::RecoveryKey(key.expose())).unwrap();
    assert!(open_vault(&by_key, VaultSecret::Password(PASSWORD)).is_ok());
}

// Round s110, derived: a `-wal` or `-journal` file beside the target holds the last changes of a
// company file that was moved away without it. With the right password nothing is restored there;
// with a wrong one the failed restore does not remove that file either. Once it is gone the same
// restore goes through.
#[test]
fn an_encrypted_restore_beside_another_companys_unmerged_changes_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    let _key = api.encrypt_company(PASSWORD).unwrap();
    let backup = api.back_up_now().unwrap();
    let target = dir.path().join("restored.ledgerly");
    for side in ["restored.ledgerly-wal", "restored.ledgerly-journal"] {
        let left = dir.path().join(side);
        std::fs::write(&left, "changes").unwrap();
        for password in [PASSWORD, "a wrong password"] {
            match restore_encrypted_backup(&backup, &target, VaultSecret::Password(password)) {
                Err(ApiError::Store(StoreError::Io { path, source })) => {
                    assert_eq!(path, left.display().to_string());
                    assert_eq!(source.kind(), std::io::ErrorKind::AlreadyExists);
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
            assert!(!target.exists());
            assert_eq!(std::fs::read_to_string(&left).unwrap(), "changes");
        }
        std::fs::remove_file(&left).unwrap();
    }
    let restored =
        restore_encrypted_backup(&backup, &target, VaultSecret::Password(PASSWORD)).unwrap();
    assert!(restored.verify.is_ok());
}

#[test]
fn the_plain_restore_says_an_encrypted_backup_is_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    let _key = api.encrypt_company(PASSWORD).unwrap();
    let backup = api.back_up_now().unwrap();
    let err = restore_backup(&backup, &dir.path().join("plain.ledgerly")).unwrap_err();
    assert!(
        matches!(err, ApiError::Store(StoreError::Encrypted(_))),
        "{err:?}"
    );
}

#[test]
fn a_plain_backup_is_not_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let api = new_company(dir.path());
    let backup = api.back_up_now().unwrap();
    assert!(!is_encrypted_backup(&backup).unwrap());
}
