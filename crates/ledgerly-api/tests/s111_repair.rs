//! Round s111: the repair of a company whose stored tables disagree with its event log.
//!
//! derived: each test makes one change to a sound file from outside. A repair must give back the
//! rows the file had before that change, read from the file itself with SQLite and not worked out
//! by the engine; a refusal must leave every byte of the file as it was. The amounts are those the
//! test posts: Rs 100 = 100 x 100 = 10,000 paise.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, ChainProblem, Command, CommandResult, Listed, Password, REPAIR_KEY,
    RepairOutcome, RepairRecord, RepairRequest, Repaired, VaultSecret, Voucher, open_vault,
    repair_company, verify_file, verify_vault_file,
};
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
use ledgerly_store::SqliteStore;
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

fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(bytes))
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

/// A repair with nothing chosen, and the differences it showed.
fn look(path: &Path) -> (RepairOutcome, Vec<Listed>) {
    run(&RepairRequest::of(path)).unwrap()
}

fn run(request: &RepairRequest<'_>) -> Result<(RepairOutcome, Vec<Listed>), ApiError> {
    let mut shown = Vec::new();
    let done = repair_company(request, &mut |listed| {
        // Shown before anything is changed: no copy is there yet.
        assert!(!request.path.with_file_name("Backups").exists());
        shown = listed.to_vec();
    })?;
    Ok((done, shown))
}

/// The repair of a file whose tables may be newer than its log. Without the choice nothing is
/// done; with it the file is repaired.
fn repaired(path: &Path) -> Repaired {
    let before = rows(&outside(path));
    let (first, shown) = look(path);
    let RepairOutcome::ChoiceNeeded { maybe_newer, .. } = first else {
        panic!("{first:?}");
    };
    assert_ne!(maybe_newer, Vec::new());
    assert!(maybe_newer.iter().all(|l| shown.contains(l)));
    assert_eq!(rows(&outside(path)), before, "nothing is done by default");
    assert!(!path.with_file_name("Backups").exists(), "no copy is taken");
    let trusted = RepairRequest {
        trust_log: true,
        ..RepairRequest::of(path)
    };
    match run(&trusted).unwrap().0 {
        RepairOutcome::Repaired(done) => {
            assert!(done.record.log_chosen);
            *done
        }
        other @ (RepairOutcome::Sound(_)
        | RepairOutcome::Refused { .. }
        | RepairOutcome::ChoiceNeeded { .. }) => panic!("{other:?}"),
    }
}

/// The repair of a file whose postings alone were changed, which needs no choice.
fn repaired_postings(path: &Path) -> (Repaired, Vec<Listed>) {
    let (done, shown) = look(path);
    let RepairOutcome::Repaired(done) = done else {
        panic!("{done:?}");
    };
    assert!(!done.record.log_chosen);
    (*done, shown)
}

/// `now` holds every row of `sound`, and besides them only one more entry of the log and the
/// checkpoint of its day.
fn is_sound_and_one_entry(now: &[String], sound: &[String]) {
    assert!(sound.iter().all(|row| now.contains(row)), "a row was lost");
    let new: Vec<&String> = now.iter().filter(|row| !sound.contains(row)).collect();
    assert_eq!(new.len(), 2, "{new:?}");
    assert!(new[0].starts_with('e') && new[1].starts_with('c'));
}

/// The newest entry of the log: who made it, and what it says.
fn newest_entry(path: &Path) -> (ledgerly_store::AuditMeta, RepairRecord) {
    let store = SqliteStore::open(path).unwrap();
    let all = ledgerly_store::Store::events(&store, ledgerly_core::EventSeq(1), 1_000).unwrap();
    let last = all.last().unwrap();
    let ledgerly_store::Event::SettingChanged { key, before, after } = &last.event else {
        panic!("{:?}", last.event);
    };
    assert_eq!((key.as_str(), before.as_str()), (REPAIR_KEY, ""));
    (last.meta.clone(), serde_json::from_str(after).unwrap())
}

/// Every row of the tables beside the log, as text.
fn rows(conn: &Connection) -> Vec<String> {
    let mut out = Vec::new();
    for sql in [
        "SELECT 'm' || kind || id || hex(snapshot) FROM masters ORDER BY kind, id",
        "SELECT 'v' || id || date || status || hex(snapshot) FROM vouchers ORDER BY id",
        "SELECT 'p' || voucher_id || '.' || line_no || date || ledger_id || ' ' || paise || side \
         || hex(snapshot) FROM postings ORDER BY voucher_id, line_no",
        "SELECT 'k' || key || hex(value) FROM meta ORDER BY key",
        "SELECT 'e' || seq || hex(hash) || hex(event) FROM events ORDER BY seq",
        "SELECT 'c' || day || seq || hex(hash) FROM checkpoints ORDER BY day",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        let found = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        out.extend(found.map(Result::unwrap));
    }
    out
}

/// The refusal of `path`, which must leave the file and its folder as they were.
fn refused(path: &Path) -> String {
    let before = std::fs::read(path).unwrap();
    let reason = match look(path).0 {
        RepairOutcome::Refused { reason, .. } => reason,
        other @ (RepairOutcome::Sound(_)
        | RepairOutcome::Repaired(_)
        | RepairOutcome::ChoiceNeeded { .. }) => panic!("{other:?}"),
    };
    // Nor does choosing the log help when the log itself is at fault.
    let trusted = RepairRequest {
        trust_log: true,
        ..RepairRequest::of(path)
    };
    assert!(matches!(
        run(&trusted).unwrap().0,
        RepairOutcome::Refused { .. }
    ));
    assert_eq!(std::fs::read(path).unwrap(), before, "every byte is kept");
    assert!(!path.with_file_name("Backups").exists(), "no copy is taken");
    reason
}

#[test]
fn an_altered_a_deleted_and_a_missing_row_are_built_again_from_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let sound = rows(&outside(&path));
    let conn = outside(&path);
    conn.execute_batch(
        "UPDATE postings SET paise = 90000 WHERE voucher_id = 1 AND line_no = 1; \
         DELETE FROM postings WHERE voucher_id = 2; DELETE FROM vouchers WHERE id = 2; \
         DELETE FROM masters WHERE rowid = (SELECT min(rowid) FROM masters);",
    )
    .unwrap();
    let tampered = rows(&conn);
    assert_ne!(tampered, sound);
    drop(conn);

    let done = repaired(&path);
    assert!(matches!(
        done.found.problems.as_slice(),
        [ChainProblem::TablesDiffer { .. }]
    ));
    assert!(verify_file(&path).unwrap().is_ok());
    is_sound_and_one_entry(&rows(&outside(&path)), &sound);
    // The entry names the copy and its hash, taken here with another tool's code path: the bytes.
    let (meta, record) = newest_entry(&path);
    assert_eq!(record, done.record);
    assert_eq!(
        record.copy,
        done.copy.file_name().unwrap().to_str().unwrap()
    );
    let bytes = std::fs::read(&done.copy).unwrap();
    assert_eq!(record.copy_sha256, sha256(&bytes));
    assert!(matches!(meta.actor, ledgerly_store::Actor::User(_)));
    assert!(meta.reason.unwrap().contains(&record.copy_sha256));
    // One master, the postings of voucher 1 and the whole of voucher 2.
    assert_eq!((record.differences, record.listed.len()), (3, 3));
    // The copy holds the file as it was before, fault and all.
    assert!(done.copy.starts_with(dir.path().join("Backups")));
    assert_eq!(rows(&outside(&done.copy)), tampered);
    // A normal backup is taken again, and the copy is not listed as one.
    let api = Api::open(&path).unwrap();
    api.back_up_now().unwrap();
    assert_eq!(api.backups().unwrap().len(), 1);
}

/// What another program saved and SQLite has not yet moved into the main file is in the copy and
/// in the repaired company.
#[test]
fn changes_still_in_the_wal_file_are_copied_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let sound = rows(&outside(&path));
    // This connection stays open, so its change stays in the `-wal` file.
    let other = outside(&path);
    other
        .execute("UPDATE postings SET paise = 5 WHERE voucher_id = 1", [])
        .unwrap();
    let wal = dir.path().join("company.ledgerly-wal");
    assert!(std::fs::metadata(&wal).unwrap().len() > 0);
    let tampered = rows(&other);

    let (done, shown) = repaired_postings(&path);
    assert_eq!(rows(&outside(&done.copy)), tampered);
    is_sound_and_one_entry(&rows(&other), &sound);
    // Rs 100.00 in the log, 5 paise in the table.
    assert_eq!(shown.len(), 1);
    assert!(shown[0].what.starts_with("Payment "), "{shown:?}");
    assert!(shown[0].what.contains("of 2026-05-01"), "{shown:?}");
    assert!(shown[0].log.contains("Rent Dr 100.00"), "{shown:?}");
    assert!(shown[0].table.contains("Rent Dr 0.05"), "{shown:?}");
}

#[test]
fn an_altered_company_record_is_repaired_only_when_the_log_holds_it() {
    let alter = |path: &Path| {
        let conn = outside(path);
        let mut blob: Vec<u8> = conn
            .query_row("SELECT value FROM meta WHERE key = 'company'", [], |r| {
                r.get(0)
            })
            .unwrap();
        // The same length, so the stored bytes stay a valid record.
        let at = blob.windows(4).position(|w| w == b"Test").unwrap();
        blob[at..at + 4].copy_from_slice(b"Best");
        conn.execute("UPDATE meta SET value = ?1 WHERE key = 'company'", [blob])
            .unwrap();
    };
    // Never changed since it was created: only a hash of it is kept.
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    alter(&path);
    assert!(refused(&path).contains("the log holds no copy of it"));

    // Changed once in the program: the log holds the whole record.
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let record = serde_json::to_string(&Company {
        mailing_name: Some("Test Traders, Pune".to_owned()),
        ..company()
    })
    .unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    store.keep_checkpoints();
    let meta = ledgerly_store::AuditMeta {
        actor: ledgerly_store::Actor::User(ledgerly_core::UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "1.1.0".to_owned(),
    };
    ledgerly_store::Store::commit(
        &mut store,
        &[ledgerly_store::Event::SettingChanged {
            key: ledgerly_store::commit::COMPANY_RECORD_KEY.to_owned(),
            before: String::new(),
            after: record,
        }],
        &meta,
    )
    .unwrap();
    drop(store);
    let sound = rows(&outside(&path));
    alter(&path);
    repaired(&path);
    is_sound_and_one_entry(&rows(&outside(&path)), &sound);
}

#[test]
fn a_damaged_cut_or_altered_log_is_refused_and_the_file_is_untouched() {
    // Besides the log, a table is altered too: that alone would be repaired.
    let cases: [(&str, &str); 4] = [
        (
            "one event altered",
            "UPDATE events SET event = (SELECT event FROM events WHERE seq = 1) WHERE seq = 2",
        ),
        (
            "an event taken out of the middle",
            "DELETE FROM events WHERE seq = 3",
        ),
        (
            "the newest event cut",
            "DELETE FROM events WHERE seq = (SELECT max(seq) FROM events)",
        ),
        (
            "a checkpoint altered",
            "UPDATE checkpoints SET hash = zeroblob(32)",
        ),
    ];
    for (what, sql) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (path, _) = two_payments(dir.path());
        let conn = outside(&path);
        conn.execute("UPDATE postings SET paise = 90000 WHERE voucher_id = 1", [])
            .unwrap();
        assert!(conn.execute(sql, []).unwrap() > 0, "{what}");
        drop(conn);
        let reason = refused(&path);
        assert!(reason.contains("event log itself"), "{what}: {reason}");
    }
}

/// The end of the log and its checkpoint are both gone, so the log looks whole; the table still has
/// the voucher that was posted last. To build the table again would lose it for good.
#[test]
fn a_voucher_only_the_tables_have_is_not_thrown_away() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    outside(&path)
        .execute_batch(
            "DELETE FROM checkpoints; \
             DELETE FROM events WHERE seq = (SELECT max(seq) FROM events);",
        )
        .unwrap();
    let reason = refused(&path);
    assert!(reason.contains("voucher 2"), "{reason}");
    assert!(reason.contains("lost its newest entries"), "{reason}");
}

#[test]
fn a_sound_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(look(&path).0, RepairOutcome::Sound(_)));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!dir.path().join("Backups").exists());
}

/// The folder for the copy cannot be made (a file has its name), so nothing is repaired.
#[test]
fn without_the_copy_nothing_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    outside(&path)
        .execute("UPDATE postings SET paise = 90000 WHERE voucher_id = 1", [])
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    let taken = dir.path().join("taken");
    std::fs::write(&taken, b"a file").unwrap();
    let request = RepairRequest {
        folder: Some(&taken),
        ..RepairRequest::of(&path)
    };
    assert!(run(&request).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn an_encrypted_file_is_repaired_and_stays_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    outside(&path)
        .execute("UPDATE postings SET paise = 90000 WHERE voucher_id = 1", [])
        .unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    store.convert_to_vault("vault-pass").unwrap();
    drop(store);
    let before = std::fs::read(&path).unwrap();
    // Without its password nothing is done.
    assert!(run(&RepairRequest::of(&path)).is_err());
    let secret = VaultSecret::Password("vault-pass");
    let request = RepairRequest {
        secret: Some(secret),
        ..RepairRequest::of(&path)
    };
    let RepairOutcome::Repaired(done) = run(&request).unwrap().0 else {
        panic!("not repaired");
    };
    assert_eq!(std::fs::read(&done.copy).unwrap(), before);
    assert!(ledgerly_api::is_vault_file(&path).unwrap());
    assert!(verify_vault_file(&path, secret).unwrap().is_ok());
    let api = open_vault(&path, secret).unwrap();
    assert!(api.rebuild_check().unwrap().is_match());
}

#[test]
fn with_security_control_only_the_administrator_repairs() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let password = Password::new("admin-pass");
    let mut api = Api::open(&path).unwrap();
    api.enable_security("Asha", &password).unwrap();
    drop(api);
    outside(&path)
        .execute("UPDATE postings SET paise = 90000 WHERE voucher_id = 1", [])
        .unwrap();
    let before = rows(&outside(&path));
    let mut seen = false;
    let error = repair_company(&RepairRequest::of(&path), &mut |_| seen = true).unwrap_err();
    assert!(!seen, "nobody is shown the books before signing in");
    assert!(matches!(error, ApiError::SignInRequired), "{error:?}");
    assert_eq!(rows(&outside(&path)), before);
    let request = RepairRequest {
        user: Some(("Asha", &password)),
        ..RepairRequest::of(&path)
    };
    assert!(matches!(
        run(&request).unwrap().0,
        RepairOutcome::Repaired(_)
    ));
    assert!(verify_file(&path).unwrap().is_ok());
}

/// The last entry cancelled voucher 2, and somebody cut it out with its checkpoint. The log looks
/// whole and says the voucher stands; only the table still says it was cancelled.
#[test]
fn a_cut_cancellation_is_named_and_never_undone_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = two_payments(dir.path());
    let old = rows(&outside(&path));
    let mut api = Api::open(&path).unwrap();
    value(api.execute(Command::CancelVoucher(VoucherId(2))));
    drop(api);
    let conn = outside(&path);
    let checkpoints: Vec<String> = old.iter().filter(|r| r.starts_with('c')).cloned().collect();
    // Cut back to the entry before, with a checkpoint that fits it, as somebody who knows would.
    conn.execute_batch(
        "DELETE FROM events WHERE seq = (SELECT max(seq) FROM events); \
         DELETE FROM checkpoints; \
         INSERT INTO checkpoints (day, seq, hash) \
         SELECT '1970-01-01', seq, hash FROM events ORDER BY seq DESC LIMIT 1;",
    )
    .unwrap();
    let cut = rows(&conn);
    assert_eq!(
        cut.iter()
            .filter(|r| r.starts_with('c'))
            .collect::<Vec<_>>(),
        checkpoints.iter().collect::<Vec<_>>()
    );
    drop(conn);

    let (first, shown) = look(&path);
    let RepairOutcome::ChoiceNeeded { maybe_newer, .. } = first else {
        panic!("{first:?}");
    };
    assert_eq!(maybe_newer, shown);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].what.contains("of 2026-05-01"), "{shown:?}");
    assert!(shown[0].log.starts_with("Regular"), "{shown:?}");
    assert!(shown[0].table.starts_with("Cancelled"), "{shown:?}");
    assert_eq!(rows(&outside(&path)), cut, "nothing is changed");

    // Chosen all the same: the copy and the new entry still say what the table said.
    let done = repaired(&path);
    is_sound_and_one_entry(&rows(&outside(&path)), &old);
    assert_eq!(rows(&outside(&done.copy)), cut);
    assert_eq!(newest_entry(&path).1.listed, shown);
}
