//! Round s110: what the check of a company file sees, on files the program itself wrote, and what
//! a backup and a restore do with them.
//!
//! derived: each test makes one change to a sound file from outside, as a fault or another tool
//! would, so the check must fail and name that change. The numbers of events are counted from what
//! the test itself commits (one ledger or voucher is one event). None is copied from the engine.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, ApiError, ChainProblem, Command, CommandResult, Voucher, verify_file};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, VoucherMode, VoucherStatus,
};
use ledgerly_store::backup::restore_verified;
use ledgerly_store::{SqliteStore, StoreError};
use rusqlite::Connection;
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(2);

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

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn payment_type() -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: GroupId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// A payment of `rupees`: Dr Rent, Cr Cash.
fn payment(id: u64, on: Date, rupees: i64) -> Voucher {
    let paise = Paise::new(rupees * 100);
    Voucher {
        id: VoucherId(id),
        type_id: payment_type(),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(RENT, SignedAmount::dr(paise)),
            line(CASH, SignedAmount::cr(paise)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn value(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => panic!("expected a committed value, got {other:?}"),
    }
}

/// A company file with the Cash and Rent ledgers, and no vouchers.
fn setup(dir: &Path) -> (PathBuf, Api) {
    let path = dir.join("company.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    value(api.execute(Command::CreateLedger(ledger(
        CASH,
        "Cash",
        reserved(ReservedGroup::CashInHand),
    ))));
    value(api.execute(Command::CreateLedger(ledger(
        RENT,
        "Rent",
        reserved(ReservedGroup::IndirectExpenses),
    ))));
    (path, api)
}

/// Another tool's connection to the closed file. Bundled SQLite turns foreign keys on; other
/// tools do not.
fn outside(path: &Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn
}

fn pay(api: &mut Api, id: u64) {
    value(api.execute(Command::PostVoucher(payment(
        id,
        date!(2026 - 05 - 01),
        100,
    ))));
}

/// Two vouchers posted, the file closed; its path and the number of its newest event.
fn two_payments(dir: &Path) -> (PathBuf, i64) {
    let (path, mut api) = setup(dir);
    pay(&mut api, 1);
    pay(&mut api, 2);
    drop(api);
    let head = outside(&path)
        .query_row("SELECT max(seq) FROM events", [], |r| r.get(0))
        .unwrap();
    assert!(verify_file(&path).unwrap().is_ok());
    (path, head)
}

fn problems(path: &Path) -> Vec<ChainProblem> {
    verify_file(path).unwrap().problems
}

/// Backs the file up as the program does and gives the refusal.
fn refused_backup(path: &Path) -> StoreError {
    let folder = path.with_file_name("Backups");
    let error = Api::open(path).unwrap().backup_to(&folder).unwrap_err();
    assert_eq!(
        std::fs::read_dir(&folder).unwrap().count(),
        0,
        "nothing is left of a refused backup"
    );
    let ApiError::Store(error) = error else {
        panic!("{error:?}");
    };
    error
}

#[test]
fn removing_the_last_event_fails_the_check_and_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (path, head) = two_payments(dir.path());
    // The newest checkpoint names the newest event, so nothing is uncovered.
    assert_eq!(verify_file(&path).unwrap().events_after_checkpoint(), 0);
    outside(&path)
        .execute("DELETE FROM events WHERE seq = ?1", [head])
        .unwrap();

    let found = problems(&path);
    assert!(
        matches!(
            found.as_slice(),
            [ChainProblem::CheckpointEventMissing { seq, .. }] if i64::try_from(seq.0) == Ok(head)
        ),
        "{found:?}"
    );
    let refusal = refused_backup(&path);
    assert!(
        matches!(refusal, StoreError::ChainBroken(seq) if i64::try_from(seq.0) == Ok(head)),
        "{refusal:?}"
    );
}

/// A person who cuts the log and then goes on working must not wipe the trace of it.
#[test]
fn new_entries_do_not_write_over_the_checkpoint_that_shows_a_cut() {
    let dir = tempfile::tempdir().unwrap();
    let (path, head) = two_payments(dir.path());
    let conn = outside(&path);
    conn.execute("DELETE FROM events WHERE seq = ?1", [head])
        .unwrap();
    // The tables are cut to match, so only the checkpoint can tell.
    conn.execute("DELETE FROM postings WHERE voucher_id = 2", [])
        .unwrap();
    conn.execute("DELETE FROM vouchers WHERE id = 2", [])
        .unwrap();
    drop(conn);

    let mut api = Api::open(&path).unwrap();
    pay(&mut api, 3);
    pay(&mut api, 4);
    let found = api.verify().unwrap().problems;
    assert!(
        matches!(
            found.as_slice(),
            [ChainProblem::CheckpointMismatch { seq, .. }] if i64::try_from(seq.0) == Ok(head)
        ),
        "{found:?}"
    );
}

/// The company record is outside the hashed log. Both a company never altered (told by its seal)
/// and the refusal of its backup are asked here.
#[test]
fn an_altered_company_name_fails_the_check_and_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let conn = outside(&path);
    let blob: Vec<u8> = conn
        .query_row("SELECT value FROM meta WHERE key = 'company'", [], |r| {
            r.get(0)
        })
        .unwrap();
    // The same length, so the stored bytes stay a valid record.
    let mut altered = blob.clone();
    let at = blob.windows(4).position(|w| w == b"Test").unwrap();
    altered[at..at + 4].copy_from_slice(b"Best");
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'company'",
        [altered],
    )
    .unwrap();
    drop(conn);

    let found = problems(&path);
    assert!(
        matches!(
            found.as_slice(),
            [ChainProblem::CompanyRecordAltered { .. }]
        ),
        "{found:?}"
    );
    let refusal = refused_backup(&path);
    assert!(matches!(refusal, StoreError::Damaged(_)), "{refusal:?}");
    assert!(refusal.to_string().contains("company record"), "{refusal}");
}

/// The tables kept beside the log have no hash, and SQLite does not know what an amount should
/// be: only the comparison with the log sees this.
#[test]
fn an_altered_amount_in_a_table_beside_the_log_fails_the_check_and_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    // Voucher 1 is Rs 100 = 100 x 100 = 10,000 paise.
    let changed = outside(&path)
        .execute(
            "UPDATE postings SET paise = 90000 WHERE voucher_id = 1 AND line_no = 1 AND paise = 10000",
            [],
        )
        .unwrap();
    assert_eq!(changed, 1);
    let found = problems(&path);
    let [ChainProblem::TablesDiffer { detail }] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(detail, "the postings of voucher 1 differ");
    let refusal = refused_backup(&path);
    assert!(matches!(refusal, StoreError::Damaged(_)), "{refusal:?}");
}

/// An index that lost an entry: every row can be read, and only SQLite's own check sees it.
#[test]
fn a_page_that_does_not_fit_the_others_fails_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let conn = outside(&path);
    let (page, size): (u32, u32) = conn
        .query_row(
            "SELECT (SELECT rootpage FROM sqlite_master WHERE name = 'vouchers_by_date'), \
             (SELECT page_size FROM pragma_page_size)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    // Everything goes into the main file, which is then changed by hand.
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    drop(conn);
    let mut bytes = std::fs::read(&path).unwrap();
    // Bytes 3 and 4 of a b-tree page are its number of cells
    // (<https://sqlite.org/fileformat2.html>, "B-tree Pages"): the index has no entries now.
    let at = usize::try_from((page - 1) * size).unwrap();
    bytes[at + 3..at + 5].copy_from_slice(&[0, 0]);
    std::fs::write(&path, bytes).unwrap();

    let found = problems(&path);
    assert!(
        matches!(found.as_slice(), [ChainProblem::FileDamaged { .. }]),
        "{found:?}"
    );
}

/// A file made before checkpoints and the seal existed: neither is there. It opens, passes, says
/// that nothing covers its end, and gets both with its next entry.
#[test]
fn a_file_from_before_checkpoints_passes_and_gets_one_with_its_next_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (path, head) = two_payments(dir.path());
    let conn = outside(&path);
    conn.execute("DELETE FROM checkpoints", []).unwrap();
    conn.execute("DELETE FROM meta WHERE key = 'company.seal'", [])
        .unwrap();
    drop(conn);

    let report = verify_file(&path).unwrap();
    assert!(report.is_ok(), "{:?}", report.problems);
    assert_eq!(i64::try_from(report.events_after_checkpoint()), Ok(head));

    let mut api = Api::open(&path).unwrap();
    pay(&mut api, 3);
    let report = api.verify().unwrap();
    assert!(report.is_ok(), "{:?}", report.problems);
    assert_eq!(report.events_after_checkpoint(), 0);
    let seals: i64 = outside(&path)
        .query_row(
            "SELECT count(*) FROM meta WHERE key = 'company.seal'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(seals, 1);
}

#[test]
fn a_restored_read_only_backup_can_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let backup = Api::open(&path)
        .unwrap()
        .backup_to(&dir.path().join("Backups"))
        .unwrap();
    let mut permissions = std::fs::metadata(&backup).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&backup, permissions).unwrap();

    let target = dir.path().join("restored.ledgerly");
    drop(restore_verified(&backup, &target).unwrap());
    assert!(!std::fs::metadata(&target).unwrap().permissions().readonly());
    let mut api = Api::open(&target).unwrap();
    pay(&mut api, 3);
    assert!(api.verify().unwrap().is_ok());
    // The backup is as it was.
    assert!(std::fs::metadata(&backup).unwrap().permissions().readonly());
}

/// The encrypted copy goes through the same check: before, only its newest event was looked at.
#[test]
fn an_encrypted_company_with_an_altered_table_is_not_backed_up() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    outside(&path)
        .execute("UPDATE postings SET paise = 90000 WHERE voucher_id = 1", [])
        .unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    store.convert_to_vault("vault-pass").unwrap();
    let folder = dir.path().join("Backups");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let refusal = ledgerly_store::backup::backup_to(&store, &folder, clock).unwrap_err();
    assert!(matches!(refusal, StoreError::Damaged(_)), "{refusal:?}");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}
