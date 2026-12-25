//! Round s30: one company file worked on from several computers, at the level of the file. The
//! rules are the module's own (`ledgerly_store::shared`): one writer of the chain, a change saved
//! only to the books it was worked out on, and a copy that holds no password hash.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_core::{
    Clock, CompanyId, Date, EventSeq, Gstin, Month, OffsetDateTime, Pan, StateCode, UserId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Company, EntityKind, Features, GstRegistration, MasterSnapshot, NegativeStockPolicy,
};
use ledgerly_store::backup::rebuild_projections_and_compare;
use ledgerly_store::verify::verify_chain;
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store, StoreError};

fn date(y: i32, m: Month, d: u8) -> Date {
    Date::from_calendar_date(y, m, d).unwrap()
}

fn company() -> Company {
    // Fictional data; GSTIN check character derived by hand in ledgerly-core's gstin tests.
    Company {
        ineligible_itc_default: None,
        id: CompanyId(7),
        name: "Example Traders Pvt Ltd".to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec!["12 Sample Road".to_owned()],
            pincode: Some("560001".to_owned()),
            state: Some(StateCode::new(29).unwrap()),
            country: String::new(),
        },
        state: StateCode::new(29).unwrap(),
        pan: Some(Pan::parse("ABCDE1234F").unwrap()),
        registrations: vec![GstRegistration {
            gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
            state: StateCode::new(29).unwrap(),
            effective_from: date(2017, Month::July, 1),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date(2026, Month::April, 1),
        books_begin: date(2026, Month::April, 1),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn new_store(dir: &Path) -> (std::path::PathBuf, SqliteStore) {
    let path = dir.join("books.ledgerly");
    let store =
        SqliteStore::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (path, store)
}

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: Some("test".to_owned()),
        app_version: "0.0.0-test".to_owned(),
    }
}

fn setting(n: u32) -> Event {
    Event::SettingChanged {
        key: format!("key{n}"),
        before: String::new(),
        after: format!("new{n}"),
    }
}

/// A file with the reserved groups and a password.
fn kept(dir: &Path) -> SqliteStore {
    let (_, mut store) = new_store(dir);
    store.enable_projections().unwrap();
    let groups: Vec<Event> = reserved_groups()
        .into_iter()
        .map(|g| Event::MasterCreated(MasterSnapshot::Group(g)))
        .collect();
    store.commit(&groups, &meta()).unwrap();
    store
        .set_credential(UserId(1), "$argon2id$secret-hash")
        .unwrap();
    store
}

#[test]
fn a_change_worked_out_on_older_books_is_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = kept(dir.path());
    let seen = store.head().unwrap();
    store.commit(&[setting(1)], &meta()).unwrap();
    let now = store.head().unwrap();
    assert!(matches!(
        store.commit_at(seen, &[setting(2)], &meta()),
        Err(StoreError::Moved)
    ));
    assert_eq!(store.head().unwrap(), now, "nothing was written");
    let receipt = store.commit_at(now, &[setting(2)], &meta()).unwrap();
    assert_eq!(receipt.seqs, vec![EventSeq(now.seq.0 + 1)]);
}

#[test]
fn a_copy_follows_the_file_record_by_record() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = kept(dir.path());
    let mut copy = SqliteStore::from_snapshot("shared", &file.snapshot().unwrap()).unwrap();
    assert_eq!(copy.head().unwrap(), file.head().unwrap());

    let at = copy.head().unwrap();
    let renamed = Company {
        name: "Example Traders".to_owned(),
        ..company()
    };
    let alter = Event::SettingChanged {
        key: ledgerly_store::commit::COMPANY_RECORD_KEY.to_owned(),
        before: serde_json::to_string(&company()).unwrap(),
        after: serde_json::to_string(&renamed).unwrap(),
    };
    let receipt = file.commit_at(at, &[setting(1), alter], &meta()).unwrap();
    let records = file.events(*receipt.seqs.first().unwrap(), 10).unwrap();
    copy.append_records(&records).unwrap();

    assert_eq!(copy.head().unwrap(), file.head().unwrap());
    assert_eq!(
        copy.load_books(None).unwrap(),
        file.load_books(None).unwrap()
    );
    assert_eq!(copy.company().unwrap(), renamed);
    assert!(verify_chain(&copy).unwrap().is_ok());
    assert!(rebuild_projections_and_compare(&copy).unwrap().is_match());
}

#[test]
fn a_copy_refuses_a_record_that_does_not_follow() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = kept(dir.path());
    let mut copy = SqliteStore::from_snapshot("shared", &file.snapshot().unwrap()).unwrap();
    let before = copy.head().unwrap();
    let first = file
        .commit(&[setting(1), setting(2)], &meta())
        .unwrap()
        .seqs[0];
    let records = file.events(first, 10).unwrap();

    let mut altered = records.clone();
    altered[1].event = setting(9);
    for wrong in [&records[1..], &altered[..]] {
        assert!(matches!(
            copy.append_records(wrong),
            Err(StoreError::ChainBroken(_))
        ));
        assert_eq!(copy.head().unwrap(), before, "nothing was written");
    }
    copy.append_records(&records).unwrap();
    assert!(copy.append_records(&records).is_err(), "never twice");
}

#[test]
fn a_copy_holds_no_password_hash() {
    let dir = tempfile::tempdir().unwrap();
    let file = kept(dir.path());
    let image = file.snapshot().unwrap();
    let copy = SqliteStore::from_snapshot("shared", &image).unwrap();
    assert_eq!(copy.credential(UserId(1)).unwrap(), None);
    let hash = b"secret-hash";
    assert!(
        !image.windows(hash.len()).any(|w| w == hash),
        "not in a free page either"
    );
    assert!(
        file.credential(UserId(1)).unwrap().is_some(),
        "the file keeps it"
    );
}
