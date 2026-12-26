//! Building the tables beside the log again (round s111): the repair of a company whose stored
//! masters, vouchers and postings, or whose company record, disagree with its event log.
//!
//! The log is the truth. So a file is repaired only when its log, checkpoints and pages pass every
//! check ([`crate::check`]); otherwise nothing is written and the reason is given
//! ([`Finding::Refused`]). It is refused too when the tables hold a master or voucher the log never
//! had: a log that lost its end together with its newest checkpoints looks sound, and those rows
//! may be all that is left of the lost entries.
//!
//! # Order of work
//!
//! 1. The file is checked. Nothing is written, not even what is still in its `-wal` file.
//! 2. Under the write lock it is checked again and copied whole, as it is, to
//!    `<stem>-before-repair-<time>.ledgerly`, and the copy is read back and compared. A normal
//!    backup is refused for such a company, so this copy is not one and is never listed or removed
//!    as one.
//! 3. In one transaction the tables are emptied and built from the log, as a commit builds them,
//!    and the whole file is checked again. Only when it passes, with the same log as before, is it
//!    saved. An encrypted file is worked on in memory and replaced in one step at the end.
//!
//! # Limits
//!
//! A log whose last *alteration* was cut out together with its checkpoint, by somebody who knows
//! the file, cannot be told from an altered table: the file then goes back to what the log says,
//! and the copy holds what the table said.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ledgerly_core::Clock;
use rusqlite::config::DbConfig;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

use crate::backup::{MasterKey, company_stem, master_key, utc_stamp};
use crate::check::{CompanyChange, examine};
use crate::partial::Partial;
use crate::replace::{io, real_path, sibling, write_flushed};
use crate::verify::{ChainProblem, VerifyReport};
use crate::{Event, SqliteStore, StoreError, VaultSecret};

/// What the check before a repair found.
#[derive(Debug)]
pub enum Finding {
    /// Everything agrees: there is nothing to repair.
    Sound(VerifyReport),
    /// The log is whole and what is kept beside it differs: [`repair`] builds it again.
    Repairable(VerifyReport),
    /// The file cannot be repaired from its log.
    Refused {
        /// Everything found.
        report: VerifyReport,
        /// Why, in a sentence.
        reason: String,
    },
}

/// What a repair did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repaired {
    /// What was wrong.
    pub found: VerifyReport,
    /// The copy of the file as it was before.
    pub copy: PathBuf,
    /// The check of the repaired file.
    pub after: VerifyReport,
}

/// Opens the company file at `path` for [`look`] and [`repair`]. Unlike [`SqliteStore::open`] it
/// changes nothing: the file is not upgraded and its `-wal` file is left as it is.
///
/// # Errors
/// As [`SqliteStore::open`] and [`SqliteStore::open_vault`]; [`StoreError::Encoding`] for a file
/// of an older schema.
pub fn open(path: &Path, secret: Option<VaultSecret<'_>>) -> Result<SqliteStore, StoreError> {
    if let Some(secret) = secret {
        return SqliteStore::open_vault(path, secret);
    }
    if crate::vault::is_vault_file(path)? {
        return Err(StoreError::Encrypted(path.display().to_string()));
    }
    let left_over = std::fs::metadata(sibling(path, "-wal")).is_ok_and(|m| m.len() > 0);
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    if left_over {
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    }
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    let found = crate::schema::read_version(&conn, path)?;
    crate::schema::refuse_too_new(found)?;
    if found < crate::schema::SCHEMA_VERSION {
        return Err(StoreError::Encoding(format!(
            "{} was written by an older build; open it once to bring it up to date",
            path.display()
        )));
    }
    let store = SqliteStore {
        conn,
        path: path.to_path_buf(),
        keeps_checkpoints: false,
        vault: None,
    };
    store.require_company_row(path)?;
    Ok(store)
}

/// Says whether the file of `store` can be repaired. Nothing is changed.
///
/// # Errors
/// As [`crate::check::verify_store`].
pub fn look(store: &SqliteStore) -> Result<Finding, StoreError> {
    let _one_moment = store.conn.unchecked_transaction()?;
    Ok(judge(store)?.0)
}

/// Copies the file into `dir`, then builds what is kept beside the log again from the log. On any
/// error the file is as it was.
///
/// # Errors
/// [`StoreError::Damaged`] when [`look`] does not find the file repairable or the result does not
/// pass its check; [`StoreError::FileBusy`] or [`StoreError::Sqlite`] while another program writes
/// it; [`StoreError::Io`] when the copy cannot be written; [`StoreError::Encoding`] when the copy
/// differs from the file.
pub fn repair(store: &mut SqliteStore, dir: &Path, clock: Clock) -> Result<Repaired, StoreError> {
    let turn = store.begin_write()?;
    store.conn.execute_batch("BEGIN IMMEDIATE")?;
    let done = rebuild(store, dir, clock).and_then(|done| {
        store.conn.execute_batch("COMMIT")?;
        Ok(done)
    });
    match done {
        Ok(done) => {
            store.finish_write(turn)?;
            tracing::info!("company tables built again from the log");
            Ok(done)
        }
        Err(e) => {
            if !store.conn.is_autocommit()
                && let Err(rollback) = store.conn.execute_batch("ROLLBACK")
            {
                tracing::warn!(error = %rollback, "could not roll back the repair");
            }
            Err(e)
        }
    }
}

/// The work of [`repair`] inside its transaction.
fn rebuild(store: &SqliteStore, dir: &Path, clock: Clock) -> Result<Repaired, StoreError> {
    let (finding, company) = judge(store)?;
    let found = match finding {
        Finding::Repairable(found) => found,
        Finding::Sound(_) => {
            return Err(StoreError::Damaged("there is nothing to repair".to_owned()));
        }
        Finding::Refused { reason, .. } => return Err(StoreError::Damaged(reason)),
    };
    let copy = copy_as_it_is(store, dir, clock)?;
    if crate::commit::projections_enabled(&store.conn)? {
        store
            .conn
            .execute_batch("DELETE FROM postings; DELETE FROM vouchers; DELETE FROM masters;")?;
        crate::commit::project_log(store)?;
    }
    if let Some((_, json)) = company
        && record_altered(&found)
    {
        crate::commit::write_company(&store.conn, &json)?;
    }
    let (after, _) = examine(store, &mut |_| ())?;
    if let Some(problem) = after.problems.first() {
        return Err(StoreError::Damaged(format!(
            "after the repair {}; the repair was not kept",
            problem.describe()
        )));
    }
    if (after.events_checked, &after.head, &after.checkpoints)
        != (found.events_checked, &found.head, &found.checkpoints)
    {
        return Err(StoreError::Damaged(
            "the repair would have changed the log, so it was not kept".to_owned(),
        ));
    }
    Ok(Repaired { found, copy, after })
}

fn record_altered(report: &VerifyReport) -> bool {
    report
        .problems
        .iter()
        .any(|p| matches!(p, ChainProblem::CompanyRecordAltered { .. }))
}

/// The masters and vouchers the log ever held.
#[derive(Default)]
struct Known {
    masters: BTreeSet<MasterKey>,
    vouchers: BTreeSet<u64>,
}

/// The finding, and the last change of the company record in the log.
fn judge(store: &SqliteStore) -> Result<(Finding, CompanyChange), StoreError> {
    let mut known = Known::default();
    let (report, company) = examine(store, &mut |event| match event {
        Event::MasterCreated(snapshot) => {
            known.masters.insert(master_key(snapshot));
        }
        Event::VoucherPosted(voucher) => {
            known.vouchers.insert(voucher.id.0);
        }
        Event::MasterAltered { .. }
        | Event::MasterDeleted(_)
        | Event::VoucherAltered { .. }
        | Event::VoucherCancelled { .. }
        | Event::VoucherDeleted { .. }
        | Event::MatchConfirmed(_)
        | Event::MatchRemoved(_)
        | Event::SettingChanged { .. }
        | Event::PeriodLocked { .. }
        | Event::StatementImported(_)
        | Event::BankStatementStored { .. }
        | Event::Gstr2bImported { .. }
        | Event::ImsActionRecorded { .. }
        | Event::Gstr3bFiled { .. }
        | Event::DuplicateDismissed { .. }
        | Event::AiActivityRecorded(_)
        | Event::EDocRecorded(_)
        | Event::AiProposalRecorded(_) => {}
    })?;
    if report.is_ok() {
        return Ok((Finding::Sound(report), company));
    }
    let reason = match log_fault(&report, &company) {
        Some(reason) => Some(reason),
        None => match unknown_row(store, &known)? {
            Some(reason) => Some(reason),
            None => cannot_replay(store)?,
        },
    };
    let finding = match reason {
        Some(reason) => Finding::Refused { report, reason },
        None => Finding::Repairable(report),
    };
    Ok((finding, company))
}

/// Why the log cannot be trusted to rebuild from, as far as the check says.
fn log_fault(report: &VerifyReport, company: &CompanyChange) -> Option<String> {
    report.problems.iter().find_map(|problem| match problem {
        ChainProblem::Gap { .. }
        | ChainProblem::PrevHashMismatch { .. }
        | ChainProblem::HashMismatch { .. }
        | ChainProblem::Undecodable { .. }
        | ChainProblem::NonCanonical { .. }
        | ChainProblem::MalformedHash { .. }
        | ChainProblem::CheckpointEventMissing { .. }
        | ChainProblem::CheckpointMismatch { .. } => Some(format!(
            "the event log itself is damaged, cut or altered: {}",
            problem.describe()
        )),
        ChainProblem::FileDamaged { .. } => Some(problem.describe()),
        ChainProblem::CompanyRecordAltered { .. } if company.is_none() => Some(format!(
            "{}, and the log holds no copy of it",
            problem.describe()
        )),
        ChainProblem::CompanyRecordAltered { .. } | ChainProblem::TablesDiffer { .. } => None,
    })
}

/// A stored master or voucher the log never had.
fn unknown_row(store: &SqliteStore, known: &Known) -> Result<Option<String>, StoreError> {
    if !crate::commit::projections_enabled(&store.conn)? {
        return Ok(None);
    }
    let masters: BTreeSet<(&str, u64)> = known.masters.iter().copied().collect();
    let refusal = |what: String| {
        Some(format!(
            "the tables hold {what}, which the event log never had, so the log may have lost its \
             newest entries"
        ))
    };
    let mut stmt = store
        .conn
        .prepare("SELECT kind, id FROM masters ORDER BY kind, id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, id): (String, i64) = (row.get(0)?, row.get(1)?);
        if !u64::try_from(id).is_ok_and(|id| masters.contains(&(kind.as_str(), id))) {
            return Ok(refusal(format!("{kind} {id}")));
        }
    }
    let mut stmt = store.conn.prepare("SELECT id FROM vouchers ORDER BY id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        if !u64::try_from(id).is_ok_and(|id| known.vouchers.contains(&id)) {
            return Ok(refusal(format!("voucher {id}")));
        }
    }
    Ok(None)
}

/// Why the entries of the log do not fit each other, when they do not.
fn cannot_replay(store: &SqliteStore) -> Result<Option<String>, StoreError> {
    match crate::load::replay(store, |_| ()) {
        Ok(_) => Ok(None),
        Err(StoreError::Encoding(detail)) => Ok(Some(format!(
            "the entries of the event log do not fit each other: {detail}"
        ))),
        Err(e) => Err(e),
    }
}

/// The most `_N` numbers tried in one second.
const MAX_SEQUENCE: u32 = 999;

/// Writes the file as it is, with what is still in its `-wal` file, to a new file in `dir` and
/// compares the two. The caller holds the write lock and has written nothing yet.
fn copy_as_it_is(store: &SqliteStore, dir: &Path, clock: Clock) -> Result<PathBuf, StoreError> {
    std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    let start = format!("{}-before-repair-", company_stem(store.path()));
    crate::partial::clear(dir, clock.now(), |name| name.starts_with(&start));
    let stamp = utc_stamp(clock);
    for sequence in 0..=MAX_SEQUENCE {
        let end = if sequence == 0 {
            String::new()
        } else {
            format!("_{sequence}")
        };
        let target = dir.join(format!("{start}{stamp}{end}.ledgerly"));
        let partial = match Partial::start(&target) {
            Err(StoreError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::AlreadyExists =>
            {
                continue;
            }
            started => started?,
        };
        if store.is_vault() {
            copy_vault(store, partial.path())?;
        } else {
            copy_plain(store, partial.path())?;
        }
        partial.finish()?;
        return Ok(target);
    }
    Err(io(
        dir,
        std::io::Error::from(std::io::ErrorKind::AlreadyExists),
    ))
}

fn differs() -> StoreError {
    StoreError::Encoding(
        "the copy taken before the repair differs from the file; nothing was repaired".to_owned(),
    )
}

/// The encrypted file byte for byte. That it is the file this store opened was asked with the lock.
fn copy_vault(store: &SqliteStore, copy: &Path) -> Result<(), StoreError> {
    let path = real_path(store.path());
    let bytes = std::fs::read(&path).map_err(|e| io(&path, e))?;
    write_flushed(copy, &bytes, false)?;
    if std::fs::read(copy).map_err(|e| io(copy, e))? != bytes {
        return Err(differs());
    }
    Ok(())
}

/// Every page of the plain database through SQLite's backup, read by a second connection: SQLite
/// copies nothing from one that is writing. The write lock keeps the file as it is meanwhile.
fn copy_plain(store: &SqliteStore, copy: &Path) -> Result<(), StoreError> {
    let source = Connection::open_with_flags(
        store.path(),
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    source.busy_timeout(Duration::from_secs(5))?;
    source.pragma_update(None, "query_only", true)?;
    let mut target = Connection::open_with_flags(
        copy,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    {
        let pages = rusqlite::backup::Backup::new(&source, &mut target)?;
        pages.run_to_completion(i32::MAX, Duration::from_millis(50), None)?;
    }
    // One file, with nothing left beside it.
    target.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
    target.close().map_err(|(_, e)| StoreError::from(e))?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(copy)
        .and_then(|f| f.sync_all())
        .map_err(|e| io(copy, e))?;
    let written = crate::read_only::connect(copy)?;
    if contents(&written)? != contents(&source)? {
        return Err(differs());
    }
    Ok(())
}

/// A hash of the schema and of every row of every table.
fn contents(conn: &Connection) -> Result<[u8; 32], StoreError> {
    let mut hash = Sha256::new();
    let mut tables = vec!["sqlite_schema".to_owned()];
    {
        let mut stmt =
            conn.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")?;
        for name in stmt.query_map([], |r| r.get::<_, String>(0))? {
            tables.push(name?);
        }
    }
    for table in tables {
        hash.update(table.as_bytes());
        let quoted = table.replace('"', "\"\"");
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{quoted}\" ORDER BY rowid"))?;
        let columns = stmt.column_count();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            for at in 0..columns {
                let (kind, bytes) = match row.get_ref(at)? {
                    ValueRef::Null => (0_u8, Vec::new()),
                    ValueRef::Integer(n) => (1, n.to_le_bytes().to_vec()),
                    ValueRef::Real(x) => (2, x.to_bits().to_le_bytes().to_vec()),
                    ValueRef::Text(text) => (3, text.to_vec()),
                    ValueRef::Blob(blob) => (4, blob.to_vec()),
                };
                hash.update([kind]);
                hash.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
                hash.update(&bytes);
            }
        }
    }
    Ok(hash.finalize().into())
}
