//! Two processes on one encrypted company file (the fault: a change reported as saved was lost).
//!
//! The second process is this test program again, started with one test named and [`FILE`] set.
//! Nothing here waits for a lucky moment: the second process runs, start to finish, at the one
//! point where the fault was, between the check that the file is unchanged and its replacement.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ledgerly_core::{Clock, CompanyId, Date, EventSeq, StateCode, UserId};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::{Month, OffsetDateTime};

use crate::{Actor, AuditMeta, Event, SqliteStore, Store as _, StoreError, VaultSecret};

thread_local! {
    static BETWEEN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// Runs what the test on this thread left to be run between the check and the replacement.
pub(super) fn between_check_and_replacement() {
    if let Some(run) = BETWEEN.with(|slot| slot.borrow_mut().take()) {
        run();
    }
}

/// Names the file to the second process.
const FILE: &str = "LEDGERLY_TEST_VAULT_FILE";
const PASSWORD: &str = "vault-pass";

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

fn setting(who: &str) -> Event {
    Event::SettingChanged {
        key: "test".to_owned(),
        before: String::new(),
        after: who.to_owned(),
    }
}

fn vault(dir: &Path) -> (PathBuf, SqliteStore) {
    let company = Company {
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
    };
    let path = dir.join("books.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut store = SqliteStore::create(&path, &company, clock).unwrap();
    store.convert_to_vault(PASSWORD).unwrap();
    store.commit(&[setting("start")], &meta()).unwrap();
    (path, store)
}

/// What the settings in the file say, oldest first.
fn saved(path: &Path) -> Vec<String> {
    let store = SqliteStore::open_vault(path, VaultSecret::Password(PASSWORD)).unwrap();
    let records = store.events(EventSeq(1), 100).unwrap();
    records
        .into_iter()
        .map(|r| {
            let Event::SettingChanged { after, .. } = r.event else {
                panic!("not a setting: another event");
            };
            after
        })
        .collect()
}

fn second_process(test: &str, path: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &format!("vault::race::{test}"), "--nocapture"])
        .env(FILE, path);
    command
}

/// The other files beside `path`.
fn beside(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n != "books.ledgerly")
        .collect();
    names.sort();
    names
}

/// The second process of the test below; without [`FILE`] it has nothing to do.
#[test]
fn child_saves_one_entry() {
    let Some(path) = std::env::var_os(FILE).map(PathBuf::from) else {
        return;
    };
    let mut store = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    match store.commit(&[setting("second")], &meta()) {
        Ok(_) => println!("\nCHILD saved"),
        Err(StoreError::FileBusy(_)) => println!("\nCHILD busy"),
        Err(e) => println!("\nCHILD other {e}"),
    }
}

/// derived: the first process has checked the file and not replaced it yet. A second one that saves
/// now would be told "saved" and then written over by the first: that is what happened before the
/// lock, and the assertion on what the second one was told then fails every time. With the lock
/// the second one is told the file is busy, and the file holds exactly what was reported saved.
#[test]
fn a_change_reported_as_saved_is_never_replaced_by_another_process() {
    let dir = tempfile::tempdir().unwrap();
    let (path, mut store) = vault(dir.path());
    let (tell, told) = std::sync::mpsc::channel();
    let child_path = path.clone();
    BETWEEN.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            let out = second_process("child_saves_one_entry", &child_path)
                .output()
                .unwrap();
            tell.send(String::from_utf8_lossy(&out.stdout).into_owned())
                .unwrap();
        }));
    });
    store.commit(&[setting("first")], &meta()).unwrap();

    let said = told.try_recv().unwrap();
    assert!(said.contains("CHILD busy"), "{said}");
    assert_eq!(saved(&path), ["start", "first"]);
    assert_eq!(beside(&path), ["books.ledgerly.vault-lock"]);
}

/// Holds the lock with a half-written new file beside the company, until it is killed.
#[test]
fn child_dies_while_it_writes() {
    let Some(path) = std::env::var_os(FILE).map(PathBuf::from) else {
        return;
    };
    let store = SqliteStore::open_vault(&path, VaultSecret::Password(PASSWORD)).unwrap();
    let _turn = store.begin_write().unwrap();
    std::fs::write(super::sibling(&path, ".vault-part-0000000000000001"), b"x").unwrap();
    println!("\nCHILD holds");
    std::io::stdout().flush().unwrap();
    // Until the parent kills it; the parent closes this pipe if it fails first.
    let _end = std::io::stdin().read_line(&mut String::new());
}

#[test]
fn a_process_that_dies_while_it_writes_leaves_the_file_whole_and_the_lock_free() {
    let dir = tempfile::tempdir().unwrap();
    let (path, mut store) = vault(dir.path());
    let mut child = second_process("child_dies_while_it_writes", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap() == "CHILD holds"));
    // It holds the lock: a save is refused, and nothing of it is kept.
    let refused = store.commit(&[setting("refused")], &meta()).unwrap_err();
    assert!(matches!(refused, StoreError::FileBusy(_)), "{refused:?}");
    assert!(refused.is_in_use());

    child.kill().unwrap();
    child.wait().unwrap();
    // The same store saves again, without the refused change, and clears the orphan away.
    store.commit(&[setting("after")], &meta()).unwrap();
    assert_eq!(saved(&path), ["start", "after"]);
    assert_eq!(beside(&path), ["books.ledgerly.vault-lock"]);
}

/// A lock that cannot be taken at all: here its name is taken by a folder.
#[test]
fn without_a_usable_lock_nothing_is_saved_and_the_error_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (path, mut store) = vault(dir.path());
    let lock = super::sibling(&path, ".vault-lock");
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    let before = std::fs::read(&path).unwrap();
    let refused = store.commit(&[setting("refused")], &meta()).unwrap_err();
    assert!(matches!(refused, StoreError::NoLock { .. }), "{refused:?}");
    assert!(refused.to_string().starts_with("nothing was saved"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir(&lock).unwrap();
    store.commit(&[setting("after")], &meta()).unwrap();
    assert_eq!(saved(&path), ["start", "after"]);
}

/// What the other connection saves while the plain file is replaced would be lost, so a file that
/// is open elsewhere is not encrypted.
#[test]
fn a_file_open_elsewhere_is_not_encrypted_and_stays_usable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.ledgerly");
    let (_, model) = vault(dir.path());
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut store = SqliteStore::create(&path, &model.company().unwrap(), clock).unwrap();
    let mut other = SqliteStore::open(&path).unwrap();
    // The other connection is in use, not only open.
    other.commit(&[setting("other")], &meta()).unwrap();

    let refused = store.convert_to_vault(PASSWORD).unwrap_err();
    assert!(matches!(refused, StoreError::FileBusy(_)), "{refused:?}");
    assert!(!store.is_vault());
    other.commit(&[setting("still")], &meta()).unwrap();
    store.commit(&[setting("both")], &meta()).unwrap();
    drop(other);

    store.convert_to_vault(PASSWORD).unwrap();
    assert_eq!(saved(&path), ["other", "still", "both"]);
}
