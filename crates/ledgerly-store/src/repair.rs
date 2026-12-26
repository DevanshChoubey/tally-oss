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
//! 1. The file is checked, and every difference is given to the caller to show
//!    ([`crate::differences`]). Nothing is written, not even what is still in its `-wal` file.
//! 2. When a table may be newer than the log ([`needs_choice`]), nothing is done until the person
//!    says that the log is right ([`Plan::trust_log`]).
//! 3. Under the write lock the file is checked again. It must hold exactly the differences shown.
//!    It is copied whole, as it is, to `<stem>-before-repair-<time>.ledgerly`, and the copy is read
//!    back and compared. A normal backup is refused for such a company, so this copy is not one and
//!    is never listed or removed as one.
//! 4. In one transaction the tables are emptied and built from the log, as a commit builds them,
//!    and one entry is appended to the log that says so ([`RepairRecord`]): who, when, what
//!    differed, and the name and SHA-256 of the copy. The whole file is checked again. Only when
//!    it passes, with exactly the log of before and that one entry after it, is it saved. An
//!    encrypted file is worked on in memory and replaced in one step at the end.
//!
//! # The entry
//!
//! It is a [`Event::SettingChanged`] of the key [`REPAIR_KEY`], as the upgrade of a file is
//! recorded. A new kind of event would say it more plainly, but a build that does not know a kind
//! cannot read the log at all, so every older build would refuse the company. A key it does not
//! know, an older build shows in its audit log like any other.
//!
//! # Limits
//!
//! Somebody who knows the file can cut the newest entries and their checkpoint out of it. When
//! those altered, cancelled or deleted something, the log looks whole and only the tables still say
//! it. Nothing in the file tells that from a table changed from outside, so such a row is never
//! overwritten by default. Whoever chooses the log puts the file back to what the log says; the
//! copy and the new entry then hold what the tables said. When the tables were cut to fit too,
//! nothing here can see it: the head's number and hash kept outside the file can
//! ([`crate::verify`]).

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ledgerly_core::{Clock, EventSeq};
use rusqlite::config::DbConfig;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backup::{MasterKey, company_stem, master_key, utc_stamp};
use crate::check::{CompanyChange, examine};
use crate::commit::{GENESIS_HASH, chain, read_events};
use crate::differences::{Difference, Stored, only_in_tables};
use crate::partial::Partial;
use crate::replace::{flush_folder, io, real_path, sibling, write_flushed};
use crate::verify::{ChainProblem, VerifyReport};
use crate::{Actor, AuditMeta, Event, SqliteStore, StoreError, VaultSecret};

/// The setting key of the entry a repair leaves in the log. `after` holds a [`RepairRecord`] as
/// JSON; `before` is empty.
pub const REPAIR_KEY: &str = "file.repaired";

/// The most differences a [`RepairRecord`] names; it counts them all, and the copy holds them all.
pub const LISTED: usize = 200;

/// One difference in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// What it is about: the kind, number and date of a voucher, the kind and name of a master.
    pub what: String,
    /// What the log says.
    pub log: String,
    /// What the table said.
    pub table: String,
}

/// What a repair did, as its entry in the log says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepairRecord {
    /// The file name of the copy taken before.
    pub copy: String,
    /// Lower-case hex SHA-256 of that file.
    pub copy_sha256: String,
    /// Whether a table may have been newer than the log, and the person chose the log.
    pub log_chosen: bool,
    /// How many differences there were.
    pub differences: usize,
    /// The first [`LISTED`] of them.
    pub listed: Vec<Listed>,
}

/// How to repair a file.
#[derive(Debug, Clone)]
pub struct Plan<'a> {
    /// The folder for the copy.
    pub dir: &'a Path,
    /// Stamps the copy and the entry.
    pub clock: Clock,
    /// Who repairs.
    pub by: Actor,
    /// The program's version, for the entry.
    pub app_version: &'a str,
    /// The differences the person was shown.
    pub shown: &'a [Difference],
    /// The same in words, for the entry.
    pub listed: &'a [Listed],
    /// The person said that the log is right where a table may be newer.
    pub trust_log: bool,
}

/// What the check before a repair found.
#[derive(Debug)]
pub enum Finding {
    /// Everything agrees: there is nothing to repair.
    Sound(VerifyReport),
    /// The log is whole and what is kept beside it differs: [`repair`] builds it again.
    Repairable {
        /// Everything found.
        report: VerifyReport,
        /// Every difference; never empty.
        differences: Vec<Difference>,
    },
    /// The file cannot be repaired from its log.
    Refused {
        /// Everything found.
        report: VerifyReport,
        /// Why, in a sentence.
        reason: String,
        /// Every difference, when the log could be replayed to find them.
        differences: Vec<Difference>,
    },
}

/// Whether a table may be newer than the log in one of `differences`, so that the person must
/// choose the log.
#[must_use]
pub fn needs_choice(differences: &[Difference]) -> bool {
    differences.iter().any(Difference::may_be_newer)
}

/// What a repair did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repaired {
    /// What was wrong.
    pub found: VerifyReport,
    /// The copy of the file as it was before.
    pub copy: PathBuf,
    /// The entry the log now ends with.
    pub record: RepairRecord,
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

/// Copies the file, builds what is kept beside the log again from the log and appends the entry that
/// says so. On any error the file is as it was.
///
/// # Errors
/// [`StoreError::Damaged`] when [`look`] does not find the file repairable, when a table may be
/// newer than the log and [`Plan::trust_log`] is not set, or when the result does not pass its
/// check; [`StoreError::Moved`] when the differences are no longer the ones shown;
/// [`StoreError::FileBusy`] or [`StoreError::Sqlite`] while another program writes the file;
/// [`StoreError::Io`] when the copy cannot be written; [`StoreError::Encoding`] when the copy
/// differs from the file.
pub fn repair(store: &mut SqliteStore, plan: &Plan<'_>) -> Result<Repaired, StoreError> {
    let turn = store.begin_write()?;
    store.conn.execute_batch("BEGIN IMMEDIATE")?;
    let done = rebuild(store, plan).and_then(|done| {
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
fn rebuild(store: &SqliteStore, plan: &Plan<'_>) -> Result<Repaired, StoreError> {
    let (finding, company) = judge(store)?;
    let (found, differences) = match finding {
        Finding::Repairable {
            report,
            differences,
        } => (report, differences),
        Finding::Sound(_) => {
            return Err(StoreError::Damaged("there is nothing to repair".to_owned()));
        }
        Finding::Refused { reason, .. } => return Err(StoreError::Damaged(reason)),
    };
    if differences != plan.shown {
        return Err(StoreError::Moved);
    }
    let log_chosen = needs_choice(&differences);
    if log_chosen && !plan.trust_log {
        return Err(StoreError::Damaged(
            "the tables may be newer than the event log, and nobody chose the log".to_owned(),
        ));
    }
    let copy = copy_as_it_is(store, plan.dir, plan.clock)?;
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
    let record = RepairRecord {
        copy: copy
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        copy_sha256: hex::encode(file_hash(&copy)?),
        log_chosen,
        differences: differences.len(),
        listed: plan.listed.iter().take(LISTED).cloned().collect(),
    };
    let entry = write_entry(store, plan, &record, &found)?;
    let (after, _) = examine(store, &mut |_| ())?;
    if let Some(problem) = after.problems.first() {
        return Err(StoreError::Damaged(format!(
            "after the repair {}; the repair was not kept",
            problem.describe()
        )));
    }
    if !is_old_log_and(store, &found, &after, &entry)? {
        return Err(StoreError::Damaged(
            "the repair would have changed the log, so it was not kept".to_owned(),
        ));
    }
    Ok(Repaired {
        found,
        copy,
        record,
        after,
    })
}

/// Appends the entry that says what was done, as every other entry is appended.
fn write_entry(
    store: &SqliteStore,
    plan: &Plan<'_>,
    record: &RepairRecord,
    found: &VerifyReport,
) -> Result<(AuditMeta, Event), StoreError> {
    let json = serde_json::to_string(record)
        .map_err(|e| StoreError::Encoding(format!("repair record: {e}")))?;
    let event = Event::SettingChanged {
        key: REPAIR_KEY.to_owned(),
        before: String::new(),
        after: json,
    };
    let meta = AuditMeta {
        actor: plan.by.clone(),
        at: plan.clock.now(),
        reason: Some(record.reason()),
        app_version: plan.app_version.to_owned(),
    };
    let head = found
        .head
        .map_or((0, GENESIS_HASH), |(seq, hash)| (seq.0, hash));
    let events = std::slice::from_ref(&event);
    chain(&store.conn, head, events, &meta, store.keeps_checkpoints)?;
    Ok((meta, event))
}

impl RepairRecord {
    /// The reason of the entry, in one form that a screen can tell by its words.
    fn reason(&self) -> String {
        let chosen = if self.log_chosen {
            ", which was chosen where a table may have been newer"
        } else {
            ""
        };
        format!(
            "The stored tables were built again from the event log{chosen}; differences: {}. The \
             file as it was before is {}, SHA-256 {}.",
            self.differences, self.copy, self.copy_sha256
        )
    }
}

/// Whether the log is the one `found` saw with exactly `entry` after it, and the checkpoints are the
/// old ones with at most the one of its day moved to it. `after` has passed its check, so its newest
/// hash stands for every entry before it.
fn is_old_log_and(
    store: &SqliteStore,
    found: &VerifyReport,
    after: &VerifyReport,
    entry: &(AuditMeta, Event),
) -> Result<bool, StoreError> {
    let (old, old_hash) = found
        .head
        .map_or((0, GENESIS_HASH), |(seq, hash)| (seq.0, hash));
    let Some((seq, hash)) = after.head else {
        return Ok(false);
    };
    let last = read_events(store, EventSeq(old.saturating_add(1)), 2)?;
    let [last] = last.as_slice() else {
        return Ok(false);
    };
    let moved: Vec<_> = found
        .checkpoints
        .iter()
        .filter(|c| !after.checkpoints.contains(c))
        .collect();
    let new: Vec<_> = after
        .checkpoints
        .iter()
        .filter(|c| !found.checkpoints.contains(c))
        .collect();
    let checkpoints = match (moved.as_slice(), new.as_slice()) {
        ([], []) => !store.keeps_checkpoints,
        ([], [new]) => (new.seq, new.hash) == (seq, hash),
        ([moved], [new]) => (new.seq, new.hash) == (seq, hash) && new.day == moved.day,
        (_, _) => false,
    };
    Ok(checkpoints
        && after.events_checked == found.events_checked.saturating_add(1)
        && last.prev_hash == old_hash
        && (last.seq, last.hash) == (seq, hash)
        && (&last.meta, &last.event) == (&entry.0, &entry.1))
}

/// SHA-256 of a file, read in pieces.
fn file_hash(path: &Path) -> Result<[u8; 32], StoreError> {
    let mut file = std::fs::File::open(path).map_err(|e| io(path, e))?;
    let mut hash = Sha256::new();
    let mut part = vec![0_u8; 64 * 1024];
    loop {
        let read = match file.read(&mut part) {
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io(path, e)),
        };
        if read == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(part.get(..read).unwrap_or_default());
    }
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

impl Known {
    /// Whether the log ever held what `difference` is about.
    fn has(&self, difference: &Difference) -> bool {
        match difference {
            Difference::Master { kind, id, .. } => self
                .masters
                .iter()
                .any(|key| key.0 == kind && u64::try_from(*id) == Ok(key.1)),
            Difference::Voucher { id, .. } | Difference::StrayPostings { voucher: id, .. } => {
                u64::try_from(*id).is_ok_and(|id| self.vouchers.contains(&id))
            }
            Difference::Columns { .. }
            | Difference::Postings { .. }
            | Difference::Company { .. } => true,
        }
    }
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
    let refused = |report, reason, differences| Finding::Refused {
        report,
        reason,
        differences,
    };
    if let Some(reason) = log_fault(&report, &company) {
        return Ok((refused(report, reason, Vec::new()), company));
    }
    let mut differences = Vec::new();
    if record_altered(&report) {
        differences.push(company_difference(store, &company));
    }
    if crate::commit::projections_enabled(&store.conn)? {
        match crate::load::replay(store, |_| ()) {
            Ok(log) => differences.extend(crate::differences::of_tables(&store.conn, &log)?),
            Err(StoreError::Encoding(detail)) => {
                let reason =
                    format!("the entries of the event log do not fit each other: {detail}");
                return Ok((refused(report, reason, differences), company));
            }
            Err(e) => return Err(e),
        }
    }
    let lost = only_in_tables(&differences, |d| known.has(d));
    let finding = if !lost.is_empty() {
        let reason = format!(
            "the tables hold {}, which the event log never had, so the log may have lost its \
             newest entries",
            lost.join(", ")
        );
        refused(report, reason, differences)
    } else if differences.is_empty() {
        let reason = "what differs could not be listed".to_owned();
        refused(report, reason, differences)
    } else {
        Finding::Repairable {
            report,
            differences,
        }
    };
    Ok((finding, company))
}

fn company_difference(store: &SqliteStore, company: &CompanyChange) -> Difference {
    Difference::Company {
        log: company.as_ref().map(|(_, json)| json.clone()),
        table: store
            .company()
            .map_or(Stored::Unreadable, |c| Stored::Row(Box::new(c))),
    }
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
        // The copy must outlive a power cut that the repair outlives.
        for new in [target.as_path(), dir] {
            if let Err(e) = flush_folder(new) {
                tracing::debug!(error = %e, "the folder of the copy could not be flushed");
            }
        }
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
