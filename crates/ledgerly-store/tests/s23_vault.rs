//! S23 tests: encrypted company files (the vault equivalent) with a recovery key.
//!
//! Provenance. `derived`, from what the vault promises (module doc of `ledgerly_store::vault`)
//! and the product's documented vault behaviour (data-security FAQ, read 2026-11-27: company data
//! cannot be read without the vault password): nothing written to the folder may contain the
//! books in plain text; a reopened vault must give back exactly the books and audit records that
//! were written (compared with a plain twin built from the same events, never with output of the
//! code under test); a wrong password, a changed byte and a second writer are refused.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_core::{
    Clock, CompanyId, Date, EventSeq, GroupId, LedgerId, Month, OffsetDateTime, Paise,
    SignedAmount, StateCode, UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, Company, EntityKind, Features, Group, LedgerLine, MasterSnapshot, NegativeStockPolicy,
    Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::backup::{backup_to, restore_from, restore_vault_verified};
use ledgerly_store::verify::{verify_chain, write_checkpoint};
use ledgerly_store::{
    Actor, AuditMeta, Event, SqliteStore, Store, StoreError, VaultSecret, is_vault_file,
};

const SECRET_NAME: &str = "Zephyrine Glassworks Unique";
const GROUP_NAME: &str = "Quillfeather Debtors Unique";
const PASSWORD: &str = "correct horse battery staple";

fn date(y: i32, m: Month, d: u8) -> Date {
    Date::from_calendar_date(y, m, d).unwrap()
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(3),
        name: SECRET_NAME.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date(2026, Month::April, 1),
        books_begin: date(2026, Month::April, 1),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

fn group(id: u64, name: &str) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        parent: None,
        reserved: None,
        nature: None,
        affects_gross_profit: false,
        tally: None,
    }
}

fn line(ledger: u64, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger: LedgerId(ledger),
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn voucher(id: u64, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1),
        number: Some(format!("V{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date(2026, Month::May, 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "Narration Plainly Visible Unique".to_owned().into(),
        ledger_lines: vec![
            line(10, SignedAmount::dr(Paise::new(paise))),
            line(20, SignedAmount::cr(Paise::new(paise))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn first_events() -> Vec<Event> {
    vec![
        Event::MasterCreated(MasterSnapshot::Group(group(1, GROUP_NAME))),
        Event::VoucherPosted(voucher(1, 1_000)),
    ]
}

/// A plain company with the first events, at `dir/name`.
fn plain(dir: &Path, name: &str) -> SqliteStore {
    let path = dir.join(name);
    let mut store =
        SqliteStore::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    store.commit(&first_events(), &meta()).unwrap();
    store
}

fn all_events(store: &SqliteStore) -> Vec<ledgerly_store::AuditRecord> {
    store.events(EventSeq(1), 10_000).unwrap()
}

/// Every file in `dir`, with its bytes.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect()
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn assert_no_plain_text(dir: &Path) {
    for (path, bytes) in files(dir) {
        for needle in [SECRET_NAME, GROUP_NAME, "Narration Plainly Visible Unique"] {
            assert!(
                !contains(&bytes, needle),
                "{} holds '{needle}' in plain text",
                path.display()
            );
        }
    }
}

#[test]
fn a_converted_company_reopens_with_its_password_and_leaves_no_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let twin_dir = tempfile::tempdir().unwrap();
    let twin = plain(twin_dir.path(), "twin.ledgerly");
    let mut vault = plain(dir.path(), "books.ledgerly");
    let path = vault.path().to_path_buf();
    let key = vault.convert_to_vault(PASSWORD).unwrap();
    assert!(vault.is_vault());
    // 64 hexadecimal digits in sixteen groups of four, joined by fifteen dashes.
    assert_eq!(key.expose().len(), 64 + 15);
    drop(vault);

    assert!(is_vault_file(&path).unwrap());
    let names: Vec<String> = files(dir.path())
        .iter()
        .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["books.ledgerly".to_owned()],
        "no -wal, -shm or part file"
    );
    assert_no_plain_text(dir.path());

    let reopened = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    assert_eq!(reopened.company().unwrap(), twin.company().unwrap());
    assert_eq!(
        reopened.load_books(None).unwrap(),
        twin.load_books(None).unwrap()
    );
    let (a, b) = (all_events(&reopened), all_events(&twin));
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.event, y.event);
        assert_eq!(x.hash, y.hash, "same events, same chain");
    }
    assert!(verify_chain(&reopened).unwrap().is_ok());
}

#[test]
fn every_kind_of_write_reaches_the_encrypted_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let path = vault.path().to_path_buf();
    let reopen = || SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();

    vault
        .commit(&[Event::VoucherPosted(voucher(2, 2_500))], &meta())
        .unwrap();
    assert_eq!(all_events(&reopen()).len(), 3, "a commit is saved");

    vault
        .set_credential(UserId(2), "$argon2id$v=19$fake")
        .unwrap();
    assert_eq!(
        reopen().credential(UserId(2)).unwrap().as_deref(),
        Some("$argon2id$v=19$fake"),
        "a credential is saved"
    );

    assert!(vault.enable_projections().unwrap());
    assert!(
        reopen().projections_enabled().unwrap(),
        "projections are saved"
    );

    write_checkpoint(&mut vault, date(2026, Month::May, 10), &meta()).unwrap();
    assert_eq!(
        verify_chain(&reopen()).unwrap().checkpoints.len(),
        1,
        "a checkpoint is saved"
    );
    drop(vault);
    assert_no_plain_text(dir.path());
}

#[test]
fn a_wrong_password_is_refused_and_the_recovery_key_sets_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let key = vault.convert_to_vault(PASSWORD).unwrap();
    let path = vault.path().to_path_buf();
    drop(vault);

    match SqliteStore::open_vault(&path, VaultSecret::Password("not it")) {
        Err(StoreError::VaultRefused(why)) => assert!(!why.contains("not it"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        SqliteStore::open(&path),
        Err(StoreError::Encrypted(_))
    ));

    let recovered = SqliteStore::open_vault(
        &path,
        VaultSecret::RecoveryKey(&key.expose().replace('-', " ")),
    )
    .unwrap();
    recovered
        .change_vault_password("a brand new password")
        .unwrap();
    drop(recovered);
    assert!(matches!(
        SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)),
        Err(StoreError::VaultRefused(_))
    ));
    let by_new =
        SqliteStore::open_vault(&path, VaultSecret::Password("a brand new password")).unwrap();
    // The two events of `first_events`; changing the password adds none.
    assert_eq!(all_events(&by_new).len(), 2);
    drop(by_new);
    assert!(SqliteStore::open_vault(&path, VaultSecret::RecoveryKey(key.expose())).is_ok());
}

#[test]
fn a_changed_byte_is_refused_as_damage() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let path = vault.path().to_path_buf();
    drop(vault);
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)),
        Err(StoreError::VaultRefused(_))
    ));
}

/// `derived`: the header holds, after the 8 magic bytes, the memory in KiB, the passes and the lanes
/// as little-endian u32 (module doc of the vault). This program writes 64 MiB = 65536 KiB, 3 and 4
/// (RFC 9106, second recommended option). A header that asks for more than four times one of them
/// (262144 KiB, 12, 16) is refused for what it asks, with the right password too, and before the
/// password is looked at; the largest value, `u32::MAX` KiB, would be 4 TiB.
#[test]
fn a_header_asking_for_far_more_than_we_write_is_refused_before_the_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let key = vault.convert_to_vault(PASSWORD).unwrap();
    let path = vault.path().to_path_buf();
    drop(vault);
    let written = std::fs::read(&path).unwrap();
    assert_eq!(written[8..12], 65_536_u32.to_le_bytes());
    assert_eq!(written[12..16], 3_u32.to_le_bytes());
    assert_eq!(written[16..20], 4_u32.to_le_bytes());
    for (at, value) in [
        (8, 262_145_u32),
        (8, u32::MAX),
        (12, 13),
        (12, u32::MAX),
        (16, 17),
        (16, u32::MAX),
    ] {
        let mut bytes = written.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        for secret in [
            VaultSecret::Password(PASSWORD),
            VaultSecret::Password("another password"),
            VaultSecret::RecoveryKey(key.expose()),
        ] {
            match SqliteStore::open_vault(&path, secret) {
                Err(StoreError::VaultRefused(why)) => assert!(
                    why.contains("far more memory or time"),
                    "byte {at} = {value}: {why}"
                ),
                other => panic!("byte {at} = {value}: {other:?}"),
            }
        }
    }
    // The file as it was written still opens.
    std::fs::write(&path, &written).unwrap();
    assert!(SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).is_ok());
}

#[test]
fn a_second_writer_is_refused_and_keeps_its_books_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let path = vault.path().to_path_buf();
    drop(vault);
    let mut first = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    let mut second = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    first
        .commit(&[Event::VoucherPosted(voucher(2, 700))], &meta())
        .unwrap();
    assert!(matches!(
        second.commit(&[Event::VoucherPosted(voucher(3, 900))], &meta()),
        Err(StoreError::VaultRefused(_))
    ));
    assert_eq!(
        all_events(&second).len(),
        2,
        "nothing reached the second's books"
    );
    drop((first, second));
    let after = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    assert_eq!(
        all_events(&after).len(),
        3,
        "the first writer's voucher is kept"
    );
}

#[test]
fn a_backup_of_a_vault_is_encrypted_and_opens_with_the_same_password() {
    let dir = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let copy = backup_to(
        &vault,
        backups.path(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    assert!(is_vault_file(&copy).unwrap());
    assert_no_plain_text(backups.path());
    let opened = SqliteStore::open_vault(&copy, VaultSecret::Password(PASSWORD)).unwrap();
    assert_eq!(all_events(&opened).len(), 2);
    assert!(matches!(
        restore_from(&copy, &dir.path().join("restored.ledgerly")),
        Err(StoreError::Encrypted(_))
    ));
}

#[test]
fn an_empty_password_and_a_double_conversion_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    assert!(matches!(
        vault.convert_to_vault(""),
        Err(StoreError::VaultRefused(_))
    ));
    assert!(!vault.is_vault(), "an empty password leaves the file plain");
    vault
        .commit(&[Event::VoucherPosted(voucher(2, 300))], &meta())
        .unwrap();
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    assert!(matches!(
        vault.convert_to_vault(PASSWORD),
        Err(StoreError::VaultRefused(_))
    ));
}

/// Round s32: a backup of an encrypted company is restored with its vault password or recovery
/// key. Provenance (`derived`, from the vault's promises above): the restored file is encrypted
/// with the same password and recovery key, holds exactly the backup's records (the two events of
/// `first_events`), leaves no plain text in its folder, and the backup is not changed.
#[test]
fn an_encrypted_backup_restores_to_an_encrypted_file_with_the_same_password_and_key() {
    let dir = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let key = vault.convert_to_vault(PASSWORD).unwrap();
    let copy = backup_to(
        &vault,
        backups.path(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let before = std::fs::read(&copy).unwrap();
    let restored_dir = tempfile::tempdir().unwrap();
    let target = restored_dir.path().join("restored.ledgerly");
    let (store, report) =
        restore_vault_verified(&copy, &target, VaultSecret::Password(PASSWORD)).unwrap();
    assert!(report.is_ok());
    assert_eq!(report.events_checked, 2);
    assert!(store.is_vault());
    drop(store);
    assert_eq!(
        std::fs::read(&copy).unwrap(),
        before,
        "the backup is unchanged"
    );
    assert!(is_vault_file(&target).unwrap());
    assert_no_plain_text(restored_dir.path());
    let by_password = SqliteStore::open_vault(&target, VaultSecret::Password(PASSWORD)).unwrap();
    assert_eq!(all_events(&by_password).len(), 2);
    drop(by_password);
    assert!(SqliteStore::open_vault(&target, VaultSecret::RecoveryKey(key.expose())).is_ok());
    // The recovery key restores too.
    let second = restored_dir.path().join("by-key.ledgerly");
    let (store, _) =
        restore_vault_verified(&copy, &second, VaultSecret::RecoveryKey(key.expose())).unwrap();
    assert_eq!(all_events(&store).len(), 2);
}

#[test]
fn an_encrypted_backup_with_a_wrong_password_or_an_existing_target_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let copy = backup_to(
        &vault,
        backups.path(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("restored.ledgerly");
    assert!(matches!(
        restore_vault_verified(&copy, &target, VaultSecret::Password("not it")),
        Err(StoreError::VaultRefused(_))
    ));
    assert!(!target.exists(), "nothing is written for a wrong password");
    std::fs::write(&target, b"someone else's file").unwrap();
    match restore_vault_verified(&copy, &target, VaultSecret::Password(PASSWORD)) {
        Err(StoreError::Io { source, .. }) => {
            assert_eq!(source.kind(), std::io::ErrorKind::AlreadyExists);
        }
        other => panic!("{:?}", other.map(|(_, r)| r)),
    }
    assert_eq!(std::fs::read(&target).unwrap(), b"someone else's file");
}

// derived: a company moved away without its `-wal` file leaves changes that belong to it alone. A
// restore to its old name must neither read them into the restored file nor remove them.
#[test]
fn an_encrypted_backup_is_not_restored_beside_another_companys_changes() {
    let dir = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let mut vault = plain(dir.path(), "books.ledgerly");
    let _key = vault.convert_to_vault(PASSWORD).unwrap();
    let copy = backup_to(
        &vault,
        backups.path(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("restored.ledgerly");
    let side = out.path().join("restored.ledgerly-wal");
    std::fs::write(&side, b"another company's changes").unwrap();
    match restore_vault_verified(&copy, &target, VaultSecret::Password(PASSWORD)) {
        Err(StoreError::Io { source, .. }) => {
            assert_eq!(source.kind(), std::io::ErrorKind::AlreadyExists);
        }
        other => panic!("{:?}", other.map(|(_, r)| r)),
    }
    assert!(!target.exists());
    assert_eq!(std::fs::read(&side).unwrap(), b"another company's changes");
}

#[test]
fn a_plain_backup_is_not_restored_as_an_encrypted_one() {
    let dir = tempfile::tempdir().unwrap();
    let backups = tempfile::tempdir().unwrap();
    let store = plain(dir.path(), "books.ledgerly");
    let copy = backup_to(
        &store,
        backups.path(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let target = dir.path().join("restored.ledgerly");
    assert!(matches!(
        restore_vault_verified(&copy, &target, VaultSecret::Password(PASSWORD)),
        Err(StoreError::NotACompanyFile(_))
    ));
    assert!(!target.exists());
}
