//! Backup, restore and projection rebuild check (**card S6**, spec 6.6).
//!
//! Frozen interface:
//!
//! ```text
//! pub struct RebuildReport { .. }   // defined by S6
//! pub fn backup_to(store: &SqliteStore, dir: &Path, clock: Clock) -> Result<PathBuf, StoreError>;
//! pub fn restore_from(backup: &Path, target: &Path) -> Result<SqliteStore, StoreError>;
//! pub fn rebuild_projections_and_compare(store: &SqliteStore) -> Result<RebuildReport, StoreError>;
//! ```
//!
//! # Backup
//!
//! [`backup_to`] writes a consistent single-file copy with SQLite's `VACUUM INTO`, which reads one
//! snapshot of the database (including the WAL), so a backup taken while the company is open is a
//! complete, self-contained file. The copy is written under a `.partial` name, verified (SQLite's
//! `integrity_check`, same application id, same newest event sequence number and hash as the
//! source, and the check of the whole file, [`crate::check::verify_store`]) and only then
//! renamed to its final name, so a failed backup never leaves something that looks like a good
//! one. An existing file is never overwritten. The file name is
//! `<company file stem>-backup-<UTC time as YYYYMMDDTHHMMSSZ>.ledgerly`, taken from the injected
//! [`Clock`] (rule C5).
//!
//! [`write_backup`] (S23) is the same backup with a name that never collides: a second backup in
//! the same second gets `_1`, then `_2`, and a scheduled backup is named
//! `<stem>-scheduled-<stamp>.ledgerly`. [`list_backups`] lists a company's backups in a folder,
//! [`prune_scheduled`] keeps the newest scheduled ones, and [`restore_verified`] restores and then
//! runs the audit-chain verifier on the restored file.
//!
//! [`restore_from`] does not repeat the audit-chain check; it compares the newest event of the
//! backup (WAL included) with the restored file, so events left in a backup's `-wal` file are never
//! silently lost. Run `verify_chain` on a restored store to re-check its chain.
//!
//! # Rebuild and compare
//!
//! The event log is the source of truth. [`rebuild_projections_and_compare`] replays it (through
//! [`crate::load::load_books`]) and compares the result with the `masters`, `vouchers` and
//! `postings` projection tables. A file whose projections were never switched on
//! ([`SqliteStore::enable_projections`], card C6) has no writer for those tables, so a store with
//! events and empty projection tables reports [`RebuildOutcome::NotMaintained`] rather than a
//! match or a mismatch: nobody can say the tables are right, and calling them wrong would blame a
//! writer that does not exist. On a file with projections switched on, `commit` keeps the tables
//! current in the same transaction as the events, so a clean file reports a match and any change
//! made outside `commit` is a mismatch.
//!
//! What is compared:
//! - `masters`: the decoded `snapshot` of every row against the rebuilt masters, keyed by master
//!   kind and id. The text in the `kind` column is not interpreted (its spelling is not frozen);
//!   the `id` column must equal the id inside the snapshot.
//! - `vouchers`: the decoded `snapshot` against the rebuilt voucher; the `id` and `date` columns
//!   must equal the snapshot's id and ISO 8601 date.
//! - `postings`: per voucher, the ordered list of `(date, ledger, paise, side)` rows against the
//!   rebuilt postings of that voucher in line order. `line_no` is used for ordering only.
//!
//! `stock_moves` is not compared: its rebuild belongs to card S5, so the report lists it in
//! [`RebuildReport::not_compared`] instead of claiming a result.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_core::{Clock, DrCr};
use ledgerly_model::{Books, MasterSnapshot, Masters, Voucher};
use rusqlite::{Connection, OptionalExtension};
use time::UtcOffset;

use crate::partial::Partial;
use crate::{SqliteStore, StoreError};

/// Extension of company and backup files.
const EXTENSION: &str = "ledgerly";

/// Result of [`rebuild_projections_and_compare`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebuildReport {
    /// Number of events in the log that were replayed.
    pub events_replayed: u64,
    /// Row counts of the projections rebuilt from the log.
    pub rebuilt: ProjectionCounts,
    /// Row counts of the stored projection tables.
    pub stored: ProjectionCounts,
    /// What the comparison found.
    pub outcome: RebuildOutcome,
    /// Projection tables that were not compared, with the reason.
    pub not_compared: Vec<NotCompared>,
}

impl RebuildReport {
    /// `true` only when the stored projections were compared and equal the rebuild.
    pub fn is_match(&self) -> bool {
        match &self.outcome {
            RebuildOutcome::Match => true,
            RebuildOutcome::NotMaintained | RebuildOutcome::Mismatch(_) => false,
        }
    }
}

/// Row counts of the compared projections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProjectionCounts {
    /// Rows of `masters`.
    pub masters: usize,
    /// Rows of `vouchers`.
    pub vouchers: usize,
    /// Rows of `postings`.
    pub postings: usize,
}

impl ProjectionCounts {
    fn is_empty(self) -> bool {
        self.masters == 0 && self.vouchers == 0 && self.postings == 0
    }
}

/// Outcome of comparing stored projections with a rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebuildOutcome {
    /// The stored projections equal the rebuild (including: both are empty).
    Match,
    /// The log produced rows but every stored projection table is empty: nothing maintains the
    /// tables yet, so there is nothing to compare. This is not a match.
    NotMaintained,
    /// The stored projections differ from the rebuild.
    Mismatch(Vec<Difference>),
}

/// One difference between a stored projection and the rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// Projection table: `masters`, `vouchers` or `postings`.
    pub table: &'static str,
    /// Key of the row or group of rows, for example `voucher 4`.
    pub key: String,
    /// What differs.
    pub detail: String,
}

/// A projection table that the comparison did not cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCompared {
    /// Table name.
    pub table: &'static str,
    /// Why it was skipped.
    pub reason: &'static str,
}

/// Writes a verified, self-contained copy of the company file into `dir` and returns its path.
///
/// `dir` is created when missing. The file name carries the time of `clock` (see the module
/// documentation). An existing file of that name is never overwritten.
///
/// # Errors
/// [`StoreError::Io`] when `dir` or the file cannot be created, or when the target name exists
/// (kind `AlreadyExists`); [`StoreError::Sqlite`] when SQLite fails; [`StoreError::Encoding`]
/// when the copy does not verify (the message names the failed check); [`StoreError::ChainBroken`]
/// naming the first bad sequence number when the audit chain or a checkpoint of the copy does not
/// verify; [`StoreError::Damaged`] when another check of [`crate::check::verify_store`] fails.
/// Nothing but possibly a `.partial` file is left behind on error, and that is removed on a
/// best-effort basis.
///
/// First, `.partial` files of this company that a stopped program left in `dir` are removed, when
/// nothing is writing them and they were left alone for a day by `clock`.
pub fn backup_to(store: &SqliteStore, dir: &Path, clock: Clock) -> Result<PathBuf, StoreError> {
    std::fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
    clear_leftovers(store, dir, clock);
    let final_path = dir.join(backup_file_name(store.path(), clock));
    write_verified(store, &final_path)?;
    Ok(final_path)
}

/// Restores `backup` to a new company file at `target` and opens it.
///
/// The backup is checked first (SQLite `integrity_check` and a company-file identity check), then
/// copied to `target`, which must not exist, and opened with [`SqliteStore::open`]. On any failure
/// `target` is removed again and the backup is left untouched.
///
/// # Errors
/// [`StoreError::Io`] when `target` or a `-wal` or `-journal` file beside it exists (kind
/// `AlreadyExists`) or a file cannot be read or written; [`StoreError::NotACompanyFile`] and [`StoreError::SchemaTooNew`] as for
/// [`SqliteStore::open`]; [`StoreError::Encoding`] when the backup fails `integrity_check`, or
/// when the restored file's newest event differs from the backup's (for example because events
/// were only in the backup's `-wal` file, which is not copied); [`StoreError::Sqlite`] when
/// SQLite cannot read the backup. The target gets the backup's contents and not its permissions, so
/// a read-only backup restores to a company that can be written.
pub fn restore_from(backup: &Path, target: &Path) -> Result<SqliteStore, StoreError> {
    if !backup.is_file() {
        return Err(io_error(
            backup,
            std::io::Error::from(std::io::ErrorKind::NotFound),
        ));
    }
    // An encrypted backup is itself a vault: it is opened with its password, not restored here.
    if crate::vault::is_vault_file(backup)? {
        return Err(StoreError::Encrypted(backup.display().to_string()));
    }
    check_integrity(backup)?;
    refuse_side_files(target)?;
    // Reserve the target atomically; fails when it exists, so no other file is touched.
    drop(
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)
            .map_err(|source| io_error(target, source))?,
    );
    let restored = copy_and_open(backup, target);
    if restored.is_err() {
        remove_company_files(target);
    }
    restored
}

/// Replays the event log and compares the result with the stored projection tables.
///
/// See the module documentation for what is compared. Only differences that are found are
/// reported; the function never repairs a table.
///
/// # Errors
/// [`StoreError`] when the log cannot be replayed (see [`crate::load::load_books`]) or a stored
/// projection row cannot be read or decoded.
pub fn rebuild_projections_and_compare(store: &SqliteStore) -> Result<RebuildReport, StoreError> {
    let books = crate::load::load_books(store, None)?;
    let events_replayed = count_rows(&store.conn, "SELECT count(*) FROM events")?;
    let events_replayed = u64::try_from(events_replayed)
        .map_err(|_| StoreError::Encoding("negative event count".to_owned()))?;

    let rebuilt_masters = rebuilt_masters(&books.masters);
    let rebuilt_postings = rebuilt_postings(&books);
    let rebuilt = ProjectionCounts {
        masters: rebuilt_masters.len(),
        vouchers: books.vouchers.len(),
        postings: books.postings.len(),
    };

    let mut differences = Vec::new();
    let stored_masters = stored_masters(&store.conn, &mut differences)?;
    let stored_vouchers = stored_vouchers(&store.conn, &mut differences)?;
    let (stored_postings, stored_posting_rows) = stored_postings(&store.conn)?;
    let stored = ProjectionCounts {
        masters: table_rows(&store.conn, "masters")?,
        vouchers: table_rows(&store.conn, "vouchers")?,
        postings: stored_posting_rows,
    };

    // A file whose projections were switched on (`SqliteStore::enable_projections`, or the commit
    // path after it) is maintained: empty tables next to a non-empty log are then a mismatch, not
    // "never maintained".
    let maintained = crate::commit::projections_enabled(&store.conn)?;
    let outcome = if !maintained && stored.is_empty() && !rebuilt.is_empty() {
        RebuildOutcome::NotMaintained
    } else {
        diff_maps(
            "masters",
            &rebuilt_masters,
            &stored_masters,
            &mut differences,
        );
        diff_maps(
            "vouchers",
            &books.vouchers.to_btree(),
            &stored_vouchers,
            &mut differences,
        );
        diff_maps(
            "postings",
            &rebuilt_postings,
            &stored_postings,
            &mut differences,
        );
        if differences.is_empty() {
            RebuildOutcome::Match
        } else {
            RebuildOutcome::Mismatch(differences)
        }
    };
    Ok(RebuildReport {
        events_replayed,
        rebuilt,
        stored,
        outcome,
        not_compared: vec![NotCompared {
            table: "stock_moves",
            reason: "the stock rebuild belongs to card S5 and is not compared here",
        }],
    })
}

// ---------------------------------------------------------------------------------------------
// Backup helpers
// ---------------------------------------------------------------------------------------------

/// `<stem>-backup-<YYYYMMDDTHHMMSSZ>.ledgerly`, the time in UTC.
fn backup_file_name(company_file: &Path, clock: Clock) -> String {
    versioned_name(
        &company_stem(company_file),
        BackupKind::Manual,
        &utc_stamp(clock),
        0,
    )
}

fn write_and_verify(store: &SqliteStore, partial: &Path) -> Result<(), StoreError> {
    // An encrypted company is backed up encrypted, under the same keys; the copy is decrypted
    // again and its newest event compared before it is kept.
    if store.is_vault() {
        return store.write_vault_copy(partial);
    }
    let partial_str = partial.to_str().ok_or_else(|| {
        StoreError::Encoding(format!(
            "backup path {} is not valid UTF-8",
            partial.display()
        ))
    })?;
    // VACUUM INTO reads one consistent snapshot, WAL included, and writes a fresh file.
    // It takes the empty file the backup started with.
    store.conn.execute("VACUUM INTO ?1", [partial_str])?;
    let source_head = chain_head(&store.conn)?;
    let source_app_id = application_id(&store.conn)?;
    let copy = open_read_only(partial)?;
    let copy_head = chain_head(&copy)?;
    if copy_head != source_head {
        return Err(StoreError::Encoding(format!(
            "backup verification failed: newest event is {copy_head:?} in the copy but {source_head:?} in the company file"
        )));
    }
    let copy_app_id = application_id(&copy)?;
    if copy_app_id != source_app_id {
        return Err(StoreError::Encoding(
            "backup verification failed: application id differs from the company file".to_owned(),
        ));
    }
    // The head comparison above cannot see an altered stored event (its hash column is intact)
    // nor anything beside the log, so the copy also goes through the check of the whole file.
    crate::check::check_copy(&SqliteStore {
        conn: copy,
        path: partial.to_path_buf(),
        keeps_checkpoints: false,
        vault: None,
    })
}

/// Runs SQLite's `integrity_check` on the file at `path` (opened read-only).
fn check_integrity(path: &Path) -> Result<(), StoreError> {
    let conn = open_read_only(path)?;
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut problems = Vec::new();
    for row in rows {
        let line = row?;
        if line != "ok" {
            problems.push(line);
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(StoreError::Encoding(format!(
            "{} failed the SQLite integrity check: {}",
            path.display(),
            problems.join("; ")
        )))
    }
}

/// A connection that only reads, also of a file in a folder that cannot be written.
fn open_read_only(path: &Path) -> Result<Connection, StoreError> {
    crate::read_only::connect(path)
}

/// Sequence number and hash of the newest event, `None` for an empty log.
pub(crate) fn chain_head(conn: &Connection) -> Result<Option<(i64, [u8; 32])>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT seq, hash FROM events ORDER BY seq DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

fn application_id(conn: &Connection) -> Result<i64, StoreError> {
    Ok(conn.pragma_query_value(None, "application_id", |r| r.get(0))?)
}

fn copy_and_open(backup: &Path, target: &Path) -> Result<SqliteStore, StoreError> {
    // Read before copying: the backup's newest event, WAL included. The copy is only of the
    // main database file, so events still in a `-wal` file next to the backup are not in `target`.
    let source = open_read_only(backup)?;
    // A file that is not a company file has no events table; say so before reading it.
    crate::schema::read_version(&source, backup)?;
    let source_head = chain_head(&source)?;
    drop(source);
    copy_contents(backup, target)?;
    let restored = SqliteStore::open(target)?;
    let restored_head = chain_head(&restored.conn)?;
    if restored_head != source_head {
        return Err(StoreError::Encoding(format!(
            "restore verification failed: the newest event is {restored_head:?} in the restored \
             file but {source_head:?} in the backup; events only in the backup's WAL file were \
             not copied"
        )));
    }
    Ok(restored)
}

/// Copies what is in `backup` into the file at `target`, flushed to disk. Not its permissions:
/// a backup is often read-only, and the restored company is to be written.
fn copy_contents(backup: &Path, target: &Path) -> Result<(), StoreError> {
    let mut from = std::fs::File::open(backup).map_err(|e| io_error(backup, e))?;
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(target)
        .and_then(|mut to| {
            std::io::copy(&mut from, &mut to)?;
            to.sync_all()
        })
        .map_err(|e| io_error(target, e))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_if_present(path: &Path) -> Result<(), StoreError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(io_error(path, source)),
    }
}

/// Refuses a target beside which SQLite's side files of another company are left: that company's
/// file was moved away without them. SQLite would read their changes into the restored file, and a
/// failed restore would remove them, though they may hold the last changes of the moved one.
fn refuse_side_files(target: &Path) -> Result<(), StoreError> {
    for suffix in ["-wal", "-journal"] {
        let side = with_suffix(target, suffix);
        if side.exists() {
            return Err(io_error(
                &side,
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }
    }
    Ok(())
}

/// Best-effort removal of a half-restored company file and its WAL side files.
fn remove_company_files(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let candidate = with_suffix(path, suffix);
        if let Err(e) = remove_if_present(&candidate) {
            tracing::warn!(error = %e, "could not remove partial restore");
        }
    }
}

fn io_error(path: &Path, source: std::io::Error) -> StoreError {
    StoreError::Io {
        path: path.display().to_string(),
        source,
    }
}

// ---------------------------------------------------------------------------------------------
// Rebuild helpers
// ---------------------------------------------------------------------------------------------

/// Key of a master: kind name and raw id.
pub(crate) type MasterKey = (&'static str, u64);

/// One posting row as compared: `(date, ledger, paise, side)`.
type PostingRow = (String, u64, i64, &'static str);

pub(crate) fn master_key(snapshot: &MasterSnapshot) -> MasterKey {
    match snapshot {
        MasterSnapshot::Group(v) => ("group", v.id.0),
        MasterSnapshot::Ledger(v) => ("ledger", v.id.0),
        MasterSnapshot::VoucherType(v) => ("voucher type", v.id.0),
        MasterSnapshot::Unit(v) => ("unit", v.id.0),
        MasterSnapshot::StockGroup(v) => ("stock group", v.id.0),
        MasterSnapshot::StockItem(v) => ("stock item", v.id.0),
        MasterSnapshot::Godown(v) => ("godown", v.id.0),
        MasterSnapshot::Batch(v) => ("batch", v.id.0),
        MasterSnapshot::CostCategory(v) => ("cost category", v.id.0),
        MasterSnapshot::CostCentre(v) => ("cost centre", v.id.0),
        MasterSnapshot::Currency(v) => ("currency", v.id.0),
        MasterSnapshot::LedgerCurrency(v) => ("ledger currency", v.ledger.0),
        MasterSnapshot::OpeningBills(v) => ("opening bills", v.ledger.0),
        MasterSnapshot::VoucherClasses(v) => ("voucher classes", v.voucher_type.0),
        MasterSnapshot::CreditTerms(v) => ("credit terms", v.ledger.0),
    }
}

/// Every master as a snapshot, by its key.
pub(crate) fn rebuilt_masters(m: &Masters) -> BTreeMap<MasterKey, MasterSnapshot> {
    let mut out = BTreeMap::new();
    let mut put = |snapshot: MasterSnapshot| {
        out.insert(master_key(&snapshot), snapshot);
    };
    m.groups
        .values()
        .for_each(|v| put(MasterSnapshot::Group(v.clone())));
    m.ledgers
        .values()
        .for_each(|v| put(MasterSnapshot::Ledger(v.clone())));
    m.voucher_types
        .values()
        .for_each(|v| put(MasterSnapshot::VoucherType(v.clone())));
    m.units
        .values()
        .for_each(|v| put(MasterSnapshot::Unit(v.clone())));
    m.stock_groups
        .values()
        .for_each(|v| put(MasterSnapshot::StockGroup(v.clone())));
    m.stock_items
        .values()
        .for_each(|v| put(MasterSnapshot::StockItem(v.clone())));
    m.godowns
        .values()
        .for_each(|v| put(MasterSnapshot::Godown(v.clone())));
    m.batches
        .values()
        .for_each(|v| put(MasterSnapshot::Batch(v.clone())));
    m.cost_categories
        .values()
        .for_each(|v| put(MasterSnapshot::CostCategory(v.clone())));
    m.cost_centres
        .values()
        .for_each(|v| put(MasterSnapshot::CostCentre(v.clone())));
    m.currencies
        .values()
        .for_each(|v| put(MasterSnapshot::Currency(v.clone())));
    m.ledger_currencies
        .values()
        .for_each(|v| put(MasterSnapshot::LedgerCurrency(*v)));
    m.opening_bills
        .values()
        .for_each(|v| put(MasterSnapshot::OpeningBills(v.clone())));
    m.voucher_classes
        .values()
        .for_each(|v| put(MasterSnapshot::VoucherClasses(v.clone())));
    m.credit_terms
        .values()
        .for_each(|v| put(MasterSnapshot::CreditTerms(*v)));
    out
}

pub(crate) fn side_text(side: DrCr) -> &'static str {
    match side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    }
}

/// Rebuilt postings grouped by voucher id, each group in line order (`Books::postings` keeps the
/// lines of one voucher in line order).
fn rebuilt_postings(books: &Books) -> BTreeMap<u64, Vec<PostingRow>> {
    let mut out: BTreeMap<u64, Vec<PostingRow>> = BTreeMap::new();
    for p in &books.postings {
        out.entry(p.voucher.0).or_default().push((
            p.date.to_string(),
            p.ledger.0,
            p.amount.amount.get(),
            side_text(p.amount.side),
        ));
    }
    out
}

fn count_rows(conn: &Connection, sql: &str) -> Result<i64, StoreError> {
    Ok(conn.query_row(sql, [], |r| r.get(0))?)
}

fn table_rows(conn: &Connection, table: &'static str) -> Result<usize, StoreError> {
    // `table` is one of our own constant names, never user input.
    let n = count_rows(conn, &format!("SELECT count(*) FROM {table}"))?;
    usize::try_from(n).map_err(|_| StoreError::Encoding(format!("negative row count in {table}")))
}

fn to_u64(value: i64, what: &str) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Encoding(format!("negative {what} {value}")))
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T, StoreError> {
    ciborium::from_reader(bytes).map_err(|e| StoreError::Encoding(format!("{what}: {e}")))
}

fn stored_masters(
    conn: &Connection,
    differences: &mut Vec<Difference>,
) -> Result<BTreeMap<MasterKey, MasterSnapshot>, StoreError> {
    let mut stmt = conn.prepare("SELECT kind, id, snapshot FROM masters ORDER BY kind, id")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (kind, id, blob) = row?;
        let id = to_u64(id, "master id")?;
        let snapshot: MasterSnapshot = decode(&blob, "stored master snapshot")?;
        let key = master_key(&snapshot);
        if key.1 != id {
            differences.push(Difference {
                table: "masters",
                key: format!("{kind} {id}"),
                detail: format!("id column is {id} but the snapshot holds {}", key.1),
            });
        }
        if out.insert(key, snapshot).is_some() {
            differences.push(Difference {
                table: "masters",
                key: format!("{} {}", key.0, key.1),
                detail: "more than one stored row holds this master".to_owned(),
            });
        }
    }
    Ok(out)
}

fn stored_vouchers(
    conn: &Connection,
    differences: &mut Vec<Difference>,
) -> Result<BTreeMap<ledgerly_core::VoucherId, Voucher>, StoreError> {
    let mut stmt = conn.prepare("SELECT id, date, snapshot FROM vouchers ORDER BY id")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (id, date, blob) = row?;
        let id = to_u64(id, "voucher id")?;
        let voucher: Voucher = decode(&blob, "stored voucher snapshot")?;
        if voucher.id.0 != id {
            differences.push(Difference {
                table: "vouchers",
                key: format!("voucher {id}"),
                detail: format!("id column is {id} but the snapshot holds {}", voucher.id.0),
            });
        }
        if voucher.date.to_string() != date {
            differences.push(Difference {
                table: "vouchers",
                key: format!("voucher {id}"),
                detail: format!(
                    "date column is {date} but the snapshot holds {}",
                    voucher.date
                ),
            });
        }
        out.insert(voucher.id, voucher);
    }
    Ok(out)
}

/// Stored postings grouped like [`rebuilt_postings`], and the total number of rows.
fn stored_postings(
    conn: &Connection,
) -> Result<(BTreeMap<u64, Vec<PostingRow>>, usize), StoreError> {
    let mut stmt = conn.prepare(
        "SELECT voucher_id, date, ledger_id, paise, side FROM postings \
         ORDER BY voucher_id, line_no",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    let mut out: BTreeMap<u64, Vec<PostingRow>> = BTreeMap::new();
    let mut total = 0_usize;
    for row in rows {
        let (voucher, date, ledger, paise, side) = row?;
        let side = match side.as_str() {
            "Dr" => "Dr",
            "Cr" => "Cr",
            other => {
                return Err(StoreError::Encoding(format!(
                    "stored posting of voucher {voucher} has side {other:?}"
                )));
            }
        };
        out.entry(to_u64(voucher, "posting voucher id")?)
            .or_default()
            .push((date, to_u64(ledger, "posting ledger id")?, paise, side));
        total = total.saturating_add(1);
    }
    Ok((out, total))
}

/// Appends one [`Difference`] per key that is missing, extra or different.
fn diff_maps<K: Ord + Debug, V: PartialEq + Debug>(
    table: &'static str,
    rebuilt: &BTreeMap<K, V>,
    stored: &BTreeMap<K, V>,
    out: &mut Vec<Difference>,
) {
    for (key, want) in rebuilt {
        match stored.get(key) {
            None => out.push(Difference {
                table,
                key: format!("{key:?}"),
                detail: "present in the rebuild, missing from the stored projection".to_owned(),
            }),
            Some(have) if have != want => out.push(Difference {
                table,
                key: format!("{key:?}"),
                detail: "stored projection differs from the rebuild".to_owned(),
            }),
            Some(_) => {}
        }
    }
    for key in stored.keys() {
        if !rebuilt.contains_key(key) {
            out.push(Difference {
                table,
                key: format!("{key:?}"),
                detail: "present in the stored projection, absent from the rebuild".to_owned(),
            });
        }
    }
}

// ---------------------------------------------------------------------------------------------
// S23: backups that never collide, the list of backups, rotation, verified restore
// ---------------------------------------------------------------------------------------------

/// Whether a backup was asked for or taken by the schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupKind {
    /// Taken when asked: from the backup screen, the command line, or before an import or an
    /// upgrade. Never removed by rotation.
    Manual,
    /// Taken by the backup schedule. Rotation keeps the newest ones.
    Scheduled,
    /// Taken by the schedule with the incremental method (round s49): only the changes since the
    /// scheduled backup before it. Restoring it reads that backup, and the ones it builds on, back
    /// to a full one.
    Changes,
}

/// How a scheduled backup is taken (round s49; TallyPrime's "Method of Backup",
/// <https://help.tallysolutions.com/local-backup/>, read 2026-12-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupMethod {
    /// "Takes a full backup once, and only backs up changes made since the last backup." The
    /// product's default.
    Incremental,
    /// "Takes a complete backup every time."
    Full,
}

/// One backup of a company found in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFile {
    /// The backup file.
    pub path: PathBuf,
    /// Manual or scheduled, from the file name.
    pub kind: BackupKind,
    /// When it was taken (UTC, to the second), from the file name.
    pub taken_at: time::OffsetDateTime,
    /// `0` for the first backup in that second, then `1`, `2`, ... (the `_1` suffix).
    pub sequence: u32,
}

/// Writes a verified backup into `dir` and returns its path. Like [`backup_to`], but never fails
/// because the name is taken: the first backup in a second keeps the plain name, a second one in
/// the same second gets `_1`, the next `_2`, and so on, as TallyPrime names a backup the user
/// chose not to overwrite (<https://help.tallysolutions.com/local-backup/>, read 2026-11-27).
///
/// A manual backup is `<stem>-backup-<stamp>.ledgerly`; a scheduled one is
/// `<stem>-scheduled-<stamp>.ledgerly`, so rotation can tell them apart (TallyPrime too names a
/// scheduled backup differently from a manual one).
///
/// # Errors
/// As [`backup_to`], except that a taken name is not an error.
pub fn write_backup(
    store: &SqliteStore,
    dir: &Path,
    clock: Clock,
    kind: BackupKind,
) -> Result<PathBuf, StoreError> {
    if kind == BackupKind::Changes {
        return Err(StoreError::Encoding(
            "a backup of changes only is written by write_scheduled_backup".to_owned(),
        ));
    }
    std::fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
    clear_leftovers(store, dir, clock);
    let stem = company_stem(store.path());
    let stamp = utc_stamp(clock);
    for sequence in 0..=MAX_SEQUENCE {
        let name = versioned_name(&stem, kind, &stamp, sequence);
        let path = dir.join(&name);
        if name_taken(dir, &stem, kind, &stamp, sequence) {
            continue;
        }
        match write_verified(store, &path) {
            Err(StoreError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::AlreadyExists =>
            {
                // Taken between the check and the rename; try the next number.
            }
            other => return other.map(|()| path),
        }
    }
    Err(io_error(
        dir,
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("more than {MAX_SEQUENCE} backups in one second"),
        ),
    ))
}

/// Removes what stopped programs left of this company's backups in `dir`
/// ([`crate::partial::clear`]).
fn clear_leftovers(store: &SqliteStore, dir: &Path, clock: Clock) {
    let stem = company_stem(store.path());
    crate::partial::clear(dir, clock.now(), |name| {
        parse_backup_name(&stem, name).is_some()
    });
}

/// The most `_N` numbers tried in one second.
const MAX_SEQUENCE: u32 = 9_999;

/// The backups of the company file `company_file` in `dir`, newest first (by the time in the
/// name, then by the `_N` number). Only files named as [`write_backup`] names them for this
/// company are listed; half-written `.partial` files and look-alikes are left out. A folder that
/// does not exist has no backups.
///
/// # Errors
/// [`StoreError::Io`] when `dir` exists but cannot be read.
pub fn list_backups(dir: &Path, company_file: &Path) -> Result<Vec<BackupFile>, StoreError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(io_error(dir, source)),
    };
    let stem = company_stem(company_file);
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| io_error(dir, source))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Some((kind, taken_at, sequence)) = parse_backup_name(&stem, &name) {
            found.push(BackupFile {
                path: entry.path(),
                kind,
                taken_at,
                sequence,
            });
        }
    }
    found.sort_by(|a, b| {
        b.taken_at
            .cmp(&a.taken_at)
            .then(b.sequence.cmp(&a.sequence))
    });
    Ok(found)
}

/// Removes the oldest scheduled backups of `company_file` in `dir` so that the newest `keep`
/// remain ("No. of Restorable Versions", TallyPrime help "Local Backup",
/// <https://help.tallysolutions.com/local-backup/>, read 2026-11-27). Manual backups are never
/// removed. Returns the removed files, oldest first.
///
/// Round s49: scheduled backups of changes count as versions too, and a full backup is removed
/// only together with its changes, once none of the newest `keep` versions builds on it (see
/// [`write_scheduled_backup`]).
///
/// # Errors
/// [`StoreError::Encoding`] when `keep` is 0 (that would remove the backup just taken);
/// [`StoreError::Io`] when the folder cannot be read or a file cannot be removed.
pub fn prune_scheduled(
    dir: &Path,
    company_file: &Path,
    keep: u16,
) -> Result<Vec<PathBuf>, StoreError> {
    if keep == 0 {
        return Err(StoreError::Encoding(
            "the number of backups to keep must be at least 1".to_owned(),
        ));
    }
    let versions = scheduled_versions(dir, company_file)?;
    // Round s49: a kept backup of changes needs every backup it builds on, back to its full one;
    // those stay too. A kept version whose chain does not resolve keeps everything older.
    let mut needed: Vec<PathBuf> = Vec::new();
    let mut keep_all_older_than: Option<usize> = None;
    let mut links = Links::new(&versions);
    for (index, kept) in versions.iter().take(usize::from(keep)).enumerate() {
        needed.push(kept.path.clone());
        if kept.kind == BackupKind::Changes {
            match resolve_chain(&mut links, index) {
                Ok(chain) => needed.extend(chain.into_iter().map(|link| link.path)),
                Err(e) => {
                    tracing::warn!(error = %e, "a kept backup of changes does not resolve");
                    keep_all_older_than = Some(index);
                }
            }
        }
    }
    let mut removed = Vec::new();
    for (index, old) in versions.iter().enumerate().skip(usize::from(keep)).rev() {
        if needed.contains(&old.path) || keep_all_older_than.is_some_and(|i| index > i) {
            continue;
        }
        remove_if_present(&old.path)?;
        removed.push(old.path.clone());
    }
    Ok(removed)
}

/// Restores `backup` to a new company file at `target`, as [`restore_from`] does, then runs the
/// check of the whole file ([`crate::check::verify_store`]) on the restored one. A restored file
/// that does not pass is removed again and the restore is refused.
///
/// Round s49: `backup` may be a scheduled backup of changes only. The full backup it builds on and
/// every backup of changes between are found in the same folder, each is checked, and the
/// changes are applied in order to a copy of the full one; the result is what a full backup taken
/// at the same moment holds.
///
/// # Errors
/// As [`restore_from`]; [`StoreError::ChainBroken`] naming the first bad sequence number when the
/// restored file does not verify (nothing is left at `target`); [`StoreError::BackupChain`]
/// naming the file when a backup it builds on is missing or does not fit.
pub fn restore_verified(
    backup: &Path,
    target: &Path,
) -> Result<(SqliteStore, crate::verify::VerifyReport), StoreError> {
    if is_changes_file(backup) {
        return restore_changes(backup, target);
    }
    let restored = restore_from(backup, target)?;
    match checked(&restored) {
        Ok(report) => Ok((restored, report)),
        Err(e) => {
            drop(restored);
            remove_company_files(target);
            Err(e)
        }
    }
}

/// The report of [`crate::check::verify_store`] on a file that passes it.
fn checked(store: &SqliteStore) -> Result<crate::verify::VerifyReport, StoreError> {
    let report = crate::check::verify_store(store)?;
    match report.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(report),
    }
}

/// Restores the encrypted backup `backup` to a new file at `target` (round s32). The backup is
/// copied byte for byte, so the restored file stays encrypted with the same password and recovery
/// key; the copy is then opened with `secret` (the vault password the backup was taken with, or
/// the recovery key) and its audit chain verified, and it is removed when either fails. The backup is never changed, and `target`
/// must not exist.
///
/// # Errors
/// - [`StoreError::NotACompanyFile`] when `backup` is not an encrypted company file (a plain
///   backup is restored with [`restore_verified`]);
/// - [`StoreError::VaultRefused`] for a wrong password or key, or a damaged file;
/// - [`StoreError::ChainBroken`] when the backup's audit chain does not verify;
/// - [`StoreError::Io`] (kind `AlreadyExists`) when `target` exists, or when the file cannot be
///   written.
///
/// Nothing is left at `target` on any error.
pub fn restore_vault_verified(
    backup: &Path,
    target: &Path,
    secret: crate::VaultSecret<'_>,
) -> Result<(SqliteStore, crate::verify::VerifyReport), StoreError> {
    if !crate::vault::is_vault_file(backup)? {
        return Err(StoreError::NotACompanyFile(backup.display().to_string()));
    }
    // The copy is opened, never the backup: opening an older file upgrades it in place.
    let bytes = std::fs::read(backup).map_err(|source| io_error(backup, source))?;
    refuse_side_files(target)?;
    write_new(target, &bytes)?;
    let opened = SqliteStore::open_vault(target, secret)
        .and_then(|restored| checked(&restored).map(|report| (restored, report)));
    if opened.is_err() {
        remove_company_files(target);
    }
    opened
}

/// Writes `bytes` to a new file at `path`, flushed to disk; fails when `path` exists, and leaves
/// nothing behind when the write fails.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|source| io_error(path, source))?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(source) = written {
        remove_company_files(path);
        return Err(io_error(path, source));
    }
    Ok(())
}

/// The company file's stem, as backup names start with it.
pub(crate) fn company_stem(company_file: &Path) -> String {
    company_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("company")
        .to_owned()
}

/// The clock's time in UTC as `YYYYMMDDTHHMMSSZ`.
pub(crate) fn utc_stamp(clock: Clock) -> String {
    let at = clock.now().to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// The word between the stem and the stamp.
fn kind_word(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Manual => "backup",
        BackupKind::Scheduled => "scheduled",
        BackupKind::Changes => "changes",
    }
}

fn versioned_name(stem: &str, kind: BackupKind, stamp: &str, sequence: u32) -> String {
    let word = kind_word(kind);
    if sequence == 0 {
        format!("{stem}-{word}-{stamp}.{EXTENSION}")
    } else {
        format!("{stem}-{word}-{stamp}_{sequence}.{EXTENSION}")
    }
}

/// Reads a name made by [`versioned_name`] for `stem`; `None` for any other name.
fn parse_backup_name(stem: &str, name: &str) -> Option<(BackupKind, time::OffsetDateTime, u32)> {
    let rest = name.strip_prefix(stem)?.strip_prefix('-')?;
    let rest = rest.strip_suffix(EXTENSION)?.strip_suffix('.')?;
    let (kind, rest) = if let Some(r) = rest.strip_prefix("backup-") {
        (BackupKind::Manual, r)
    } else if let Some(r) = rest.strip_prefix("changes-") {
        (BackupKind::Changes, r)
    } else {
        (BackupKind::Scheduled, rest.strip_prefix("scheduled-")?)
    };
    let (stamp, sequence) = match rest.split_once('_') {
        Some((stamp, n)) => {
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || n.starts_with('0') {
                return None;
            }
            (stamp, n.parse::<u32>().ok()?)
        }
        None => (rest, 0),
    };
    Some((kind, parse_stamp(stamp)?, sequence))
}

/// Parses `YYYYMMDDTHHMMSSZ` as a UTC time.
fn parse_stamp(stamp: &str) -> Option<time::OffsetDateTime> {
    let format = time::macros::format_description!("[year][month][day]T[hour][minute][second]Z");
    time::PrimitiveDateTime::parse(stamp, &format)
        .ok()
        .map(time::PrimitiveDateTime::assume_utc)
}

/// Writes a verified copy of `store` to `final_path` through a `.partial` file of its own. Fails
/// with an `AlreadyExists` I/O error when `final_path` exists or another program is writing it;
/// never overwrites.
fn write_verified(store: &SqliteStore, final_path: &Path) -> Result<(), StoreError> {
    let partial = Partial::start(final_path)?;
    write_and_verify(store, partial.path())?;
    partial.finish()?;
    tracing::info!(path = %final_path.display(), "backup written");
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Round s49: incremental scheduled backups
// ---------------------------------------------------------------------------------------------
//
// TallyPrime's "Method of Backup" (<https://help.tallysolutions.com/local-backup/>, read
// 2026-12-07): "Incremental (default, recommended): Takes a full backup once, and only backs up
// changes made since the last backup." The page does not say how the changes are kept, so the
// file layout, the chain and its rotation below are Ledgerly's own.
//
// A backup of changes is a SQLite file named `<stem>-changes-<stamp>.ledgerly` with its own
// application id, so it never opens as a company file. It holds:
// - `changes`: one row naming the company file's stem, the newest record of the backup it builds
//   on (`base_seq`, `base_hash`), its own newest record (`head_seq`, `head_hash`) and the company
//   schema version;
// - `events`: the records after the base, byte for byte;
// - `meta` and `checkpoints`: the whole tables, which change in place (password hashes, the
//   company record, the table switch, the checkpoint of a day).
// The tables kept beside the log (masters, vouchers, postings) are rebuilt from the records on
// restore, as the commit path builds them.

/// The application id of a backup of changes (ASCII "LDGC").
const CHANGES_APPLICATION_ID: i64 = 0x4C44_4743;
/// The layout version of a backup of changes, in its `user_version`.
const CHANGES_FORMAT: i64 = 1;
/// The tables of a company file this build knows; a file with any other table is backed up full.
const KNOWN_TABLES: [&str; 7] = [
    "checkpoints",
    "events",
    "masters",
    "meta",
    "postings",
    "stock_moves",
    "vouchers",
];

/// Writes the scheduled backup of `store` into `dir`, by the method of backup, and returns its
/// path.
///
/// With [`BackupMethod::Incremental`] a backup of changes only (named
/// `<stem>-changes-<stamp>.ledgerly`) is written when the newest scheduled backup in `dir` can be
/// built on; otherwise, and always with [`BackupMethod::Full`], a full scheduled backup is written
/// as [`write_backup`] writes it. A full one is taken instead of changes when:
/// - there is no scheduled backup of this company in `dir`, or the newest one does not restore
///   back to a full one (a link missing or unreadable);
/// - the newest one, with the backups it builds on, already makes `keep` files, so rotation can
///   remove old chains (with `keep` 1 every backup is full);
/// - the company's log does not continue the newest backup's (another file of the same name, or
///   one restored from an older backup);
/// - the tables kept beside the log were switched on since, or the file holds a table this build
///   does not know;
/// - the company is encrypted: its changes are never written to a plain file.
///
/// The backup of changes is written through a `.partial` file and checked before it is kept: its
/// records continue the base record by record (each hash recomputed) and end at the company's
/// newest record.
///
/// # Errors
/// As [`write_backup`]; [`StoreError::ChainBroken`] when a written record does not verify.
pub fn write_scheduled_backup(
    store: &SqliteStore,
    dir: &Path,
    clock: Clock,
    method: BackupMethod,
    keep: u16,
) -> Result<PathBuf, StoreError> {
    if method == BackupMethod::Incremental
        && keep > 1
        && !store.is_vault()
        && let Some(base) = changes_base(store, dir, keep, clock)?
    {
        clear_leftovers(store, dir, clock);
        // The changes alone say nothing about the company record, which they carry whole. The
        // seal answers without reading the log; a file without one is checked in full.
        if !crate::company_seal::agrees(&store.conn)? {
            crate::check::check_copy(store)?;
        }
        let stem = company_stem(store.path());
        let stamp = utc_stamp(clock);
        for sequence in 0..=MAX_SEQUENCE {
            if name_taken(dir, &stem, BackupKind::Changes, &stamp, sequence) {
                continue;
            }
            let path = dir.join(versioned_name(&stem, BackupKind::Changes, &stamp, sequence));
            let partial = match Partial::start(&path) {
                Err(StoreError::Io { source, .. })
                    if source.kind() == std::io::ErrorKind::AlreadyExists =>
                {
                    continue;
                }
                started => started?,
            };
            if !write_changes(store, partial.path(), &stem, &base)? {
                drop(partial);
                return write_backup(store, dir, clock, BackupKind::Scheduled);
            }
            check_changes_file(partial.path(), &base)?;
            partial.finish()?;
            tracing::info!(path = %path.display(), "backup of changes written");
            return Ok(path);
        }
        return Err(io_error(
            dir,
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("more than {MAX_SEQUENCE} backups in one second"),
            ),
        ));
    }
    write_backup(store, dir, clock, BackupKind::Scheduled)
}

/// The newest record a backup holds, and whether the tables beside the log were maintained.
#[derive(Debug, Clone)]
struct Link {
    path: PathBuf,
    /// `None` for a full backup; the base record for a backup of changes.
    base: Option<(i64, [u8; 32])>,
    head: (i64, [u8; 32]),
    projections: bool,
}

/// Whether two names were made in the same second with the same `_N` for the same kind of
/// version: a scheduled full and a backup of changes share the numbers, so their order is plain.
fn name_taken(dir: &Path, stem: &str, kind: BackupKind, stamp: &str, sequence: u32) -> bool {
    let kinds: &[BackupKind] = match kind {
        BackupKind::Manual => &[BackupKind::Manual],
        BackupKind::Scheduled | BackupKind::Changes => {
            &[BackupKind::Scheduled, BackupKind::Changes]
        }
    };
    kinds.iter().any(|k| {
        let path = dir.join(versioned_name(stem, *k, stamp, sequence));
        path.exists() || with_suffix(&path, crate::partial::SUFFIX).exists()
    })
}

/// The scheduled versions (full and changes) of `company_file` in `dir`, newest first.
fn scheduled_versions(dir: &Path, company_file: &Path) -> Result<Vec<BackupFile>, StoreError> {
    Ok(list_backups(dir, company_file)?
        .into_iter()
        .filter(|b| b.kind != BackupKind::Manual)
        .collect())
}

/// Reads what a scheduled version holds, without changing it.
fn read_link(file: &BackupFile) -> Result<Link, StoreError> {
    let conn = open_read_only(&file.path)?;
    match file.kind {
        BackupKind::Changes => {
            let header = read_changes_header(&conn, &file.path)?;
            Ok(Link {
                path: file.path.clone(),
                base: Some(header.base),
                head: header.head,
                projections: flag_in(&conn)?,
            })
        }
        BackupKind::Scheduled | BackupKind::Manual => {
            crate::schema::read_version(&conn, &file.path)?;
            Ok(Link {
                path: file.path.clone(),
                base: None,
                head: chain_head(&conn)?.unwrap_or((0, crate::commit::GENESIS_HASH)),
                projections: flag_in(&conn)?,
            })
        }
    }
}

/// Whether the `meta` table of `conn` says the tables beside the log are maintained.
fn flag_in(conn: &Connection) -> Result<bool, StoreError> {
    crate::commit::projections_enabled(conn)
}

/// The header row of a backup of changes.
struct ChangesHeader {
    stem: String,
    base: (i64, [u8; 32]),
    head: (i64, [u8; 32]),
    schema_version: i64,
}

fn read_changes_header(conn: &Connection, path: &Path) -> Result<ChangesHeader, StoreError> {
    let not_changes = || StoreError::NotACompanyFile(path.display().to_string());
    if application_id(conn)? != CHANGES_APPLICATION_ID {
        return Err(not_changes());
    }
    let format: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if format != CHANGES_FORMAT {
        return Err(StoreError::BackupChain(format!(
            "{} was written by another version of Ledgerly (layout {format})",
            path.display()
        )));
    }
    Ok(conn.query_row(
        "SELECT stem, base_seq, base_hash, head_seq, head_hash, schema_version FROM changes",
        [],
        |r| {
            Ok(ChangesHeader {
                stem: r.get(0)?,
                base: (r.get(1)?, r.get(2)?),
                head: (r.get(3)?, r.get(4)?),
                schema_version: r.get(5)?,
            })
        },
    )?)
}

/// Whether `path` is a backup of changes (by its application id). Anything unreadable is not;
/// the ordinary restore then says what it is.
fn is_changes_file(path: &Path) -> bool {
    if !path.is_file() || crate::vault::is_vault_file(path).unwrap_or(true) {
        return false;
    }
    open_read_only(path)
        .and_then(|conn| application_id(&conn))
        .is_ok_and(|id| id == CHANGES_APPLICATION_ID)
}

/// The chain of `versions[index]`, a backup of changes: the full backup it builds on first, then
/// every backup of changes in order, ending with it. Each link is the newest older scheduled
/// version whose newest record is the base of the next.
fn resolve_chain(links: &mut Links<'_>, index: usize) -> Result<Vec<Link>, StoreError> {
    let mut chain = vec![links.get(index)?];
    let mut at = index;
    while let Some(current) = chain.last() {
        let Some(base) = current.base else {
            break;
        };
        let current_name = file_name_of(&current.path);
        let mut found = None;
        for older in at + 1..links.versions.len() {
            if let Ok(link) = links.get(older)
                && link.head == base
            {
                found = Some((older, link));
                break;
            }
        }
        let Some((older, link)) = found else {
            return Err(StoreError::BackupChain(format!(
                "{current_name} holds only the changes after record {}, and the scheduled \
                 backup it builds on is not in the folder",
                base.0
            )));
        };
        at = older;
        chain.push(link);
    }
    chain.reverse();
    Ok(chain)
}

/// The scheduled versions of a folder, each read at most once however many chains pass it.
struct Links<'a> {
    versions: &'a [BackupFile],
    read: Vec<Option<Result<Link, String>>>,
}

impl<'a> Links<'a> {
    fn new(versions: &'a [BackupFile]) -> Self {
        Self {
            versions,
            read: vec![None; versions.len()],
        }
    }

    /// The version at `index`, read the first time it is asked for.
    fn get(&mut self, index: usize) -> Result<Link, StoreError> {
        let (Some(file), Some(slot)) = (self.versions.get(index), self.read.get_mut(index)) else {
            return Err(StoreError::BackupChain("no such backup".to_owned()));
        };
        let read = slot.get_or_insert_with(|| read_link(file).map_err(|e| e.to_string()));
        read.clone().map_err(|e| {
            StoreError::BackupChain(format!("{} cannot be read: {e}", file_name_of(&file.path)))
        })
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("the backup")
        .to_owned()
}

/// The newest scheduled version a backup of changes can build on now, or `None` when a full one
/// is to be taken (see [`write_scheduled_backup`]).
fn changes_base(
    store: &SqliteStore,
    dir: &Path,
    keep: u16,
    clock: Clock,
) -> Result<Option<Link>, StoreError> {
    let versions = scheduled_versions(dir, store.path())?;
    let Some(newest) = versions.first() else {
        return Ok(None);
    };
    // The changes must sort after the backup they build on (by the time in the name), or the
    // chain could not be found again; a clock set back takes a full one.
    let now = parse_stamp(&utc_stamp(clock));
    if now.is_none_or(|now| now < newest.taken_at) {
        return Ok(None);
    }
    let chain = match newest.kind {
        BackupKind::Changes => match resolve_chain(&mut Links::new(&versions), 0) {
            Ok(chain) => chain,
            Err(e) => {
                tracing::warn!(error = %e, "the newest backup does not restore; taking a full one");
                return Ok(None);
            }
        },
        BackupKind::Scheduled | BackupKind::Manual => match read_link(newest) {
            Ok(link) => vec![link],
            Err(e) => {
                tracing::warn!(error = %e, "the newest backup cannot be read; taking a full one");
                return Ok(None);
            }
        },
    };
    if chain.len() >= usize::from(keep) {
        return Ok(None);
    }
    Ok(chain.into_iter().last())
}

/// Writes the changes of `store` after `base` to `partial`. `Ok(false)` when the company file
/// does not fit `base` (its log does not continue it, the table switch differs, or it holds a
/// table this build does not know): a full backup is taken then.
fn write_changes(
    store: &SqliteStore,
    partial: &Path,
    stem: &str,
    base: &Link,
) -> Result<bool, StoreError> {
    let partial_str = partial.to_str().ok_or_else(|| {
        StoreError::Encoding(format!(
            "backup path {} is not valid UTF-8",
            partial.display()
        ))
    })?;
    // The backup started with an empty file, which SQLite takes as a new database.
    let conn = &store.conn;
    conn.execute("ATTACH DATABASE ?1 AS changes_out", [partial_str])?;
    let written = fill_changes(conn, stem, base);
    let detached = conn.execute("DETACH DATABASE changes_out", []);
    let done = written?;
    detached?;
    Ok(done)
}

fn fill_changes(conn: &Connection, stem: &str, base: &Link) -> Result<bool, StoreError> {
    conn.pragma_update(
        Some("changes_out"),
        "application_id",
        CHANGES_APPLICATION_ID,
    )?;
    conn.pragma_update(Some("changes_out"), "user_version", CHANGES_FORMAT)?;
    // One transaction: every table is read from the same moment of the company file.
    conn.execute_batch("BEGIN")?;
    let filled = fill_changes_in_transaction(conn, stem, base);
    match filled {
        Ok(true) => {
            conn.execute_batch("COMMIT")?;
            Ok(true)
        }
        Ok(false) => {
            conn.execute_batch("ROLLBACK")?;
            Ok(false)
        }
        Err(e) => {
            if let Err(rollback) = conn.execute_batch("ROLLBACK") {
                tracing::warn!(error = %rollback, "could not roll back the backup of changes");
            }
            Err(e)
        }
    }
}

fn fill_changes_in_transaction(
    conn: &Connection,
    stem: &str,
    base: &Link,
) -> Result<bool, StoreError> {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM main.sqlite_master WHERE type = 'table'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if tables.iter().any(|t| !KNOWN_TABLES.contains(&t.as_str())) {
        return Ok(false);
    }
    if crate::commit::projections_enabled(conn)? != base.projections {
        return Ok(false);
    }
    let (base_seq, base_hash) = base.head;
    if base_seq > 0 {
        let at_base: Option<[u8; 32]> = conn
            .query_row(
                "SELECT hash FROM main.events WHERE seq = ?1",
                [base_seq],
                |r| r.get(0),
            )
            .optional()?;
        if at_base != Some(base_hash) {
            return Ok(false);
        }
    }
    let head = chain_head(conn)?.unwrap_or((0, crate::commit::GENESIS_HASH));
    if head.0 < base_seq {
        return Ok(false);
    }
    let schema_version: i64 =
        conn.pragma_query_value(Some("main"), "user_version", |r| r.get(0))?;
    conn.execute_batch(
        "CREATE TABLE changes_out.changes (
             stem TEXT NOT NULL, base_seq INTEGER NOT NULL, base_hash BLOB NOT NULL,
             head_seq INTEGER NOT NULL, head_hash BLOB NOT NULL, schema_version INTEGER NOT NULL
         ) STRICT;
         CREATE TABLE changes_out.events (
             seq INTEGER PRIMARY KEY NOT NULL, prev_hash BLOB NOT NULL, hash BLOB NOT NULL,
             meta BLOB NOT NULL, event BLOB NOT NULL
         ) STRICT;
         CREATE TABLE changes_out.meta (key TEXT PRIMARY KEY NOT NULL, value BLOB NOT NULL) STRICT;
         CREATE TABLE changes_out.checkpoints (
             day TEXT PRIMARY KEY NOT NULL, seq INTEGER NOT NULL, hash BLOB NOT NULL
         ) STRICT;",
    )?;
    conn.execute(
        "INSERT INTO changes_out.events SELECT seq, prev_hash, hash, meta, event \
         FROM main.events WHERE seq > ?1",
        [base_seq],
    )?;
    conn.execute(
        "INSERT INTO changes_out.meta SELECT key, value FROM main.meta",
        [],
    )?;
    conn.execute(
        "INSERT INTO changes_out.checkpoints SELECT day, seq, hash FROM main.checkpoints",
        [],
    )?;
    conn.execute(
        "INSERT INTO changes_out.changes VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![stem, base_seq, base_hash, head.0, head.1, schema_version],
    )?;
    Ok(true)
}

/// Checks a written backup of changes against `base`: SQLite's integrity check, its header, and
/// its records, which must continue `base` one by one with every hash recomputed and end at the
/// header's newest record. Returns the header.
fn check_changes_file(path: &Path, base: &Link) -> Result<ChangesHeader, StoreError> {
    check_integrity(path)?;
    let conn = open_read_only(path)?;
    let header = read_changes_header(&conn, path)?;
    if header.base != base.head {
        return Err(StoreError::BackupChain(format!(
            "{} does not build on the backup before it",
            file_name_of(path)
        )));
    }
    for_each_change(&conn, &header, path, |_, _| Ok(()))?;
    Ok(header)
}

/// Walks the records of a backup of changes in order, checking that each continues the one
/// before (sequence and hash, the hash recomputed) from the header's base to its head, and hands
/// each to `each` with its decoded event.
fn for_each_change(
    conn: &Connection,
    header: &ChangesHeader,
    path: &Path,
    mut each: impl FnMut(&crate::commit::RawRecord, &crate::Event) -> Result<(), StoreError>,
) -> Result<(), StoreError> {
    let mut stmt =
        conn.prepare("SELECT seq, prev_hash, hash, meta, event FROM events ORDER BY seq ASC")?;
    let mut rows = stmt.query([])?;
    let (mut seq, mut hash) = header.base;
    while let Some(row) = rows.next()? {
        let raw = crate::commit::RawRecord {
            seq: row.get(0)?,
            prev_hash: row.get(1)?,
            hash: row.get(2)?,
            meta: row.get(3)?,
            event: row.get(4)?,
        };
        let expected = seq
            .checked_add(1)
            .ok_or_else(|| StoreError::Encoding("event sequence number overflow".to_owned()))?;
        if raw.seq != expected || raw.prev_hash != hash {
            return Err(StoreError::BackupChain(format!(
                "{} does not continue record {seq} at record {}",
                file_name_of(path),
                raw.seq
            )));
        }
        let record = crate::commit::decode_record(&raw)?;
        let recomputed =
            crate::commit::record_hash(record.seq, &record.prev_hash, &record.meta, &record.event)?;
        if recomputed != raw.hash {
            return Err(StoreError::ChainBroken(record.seq));
        }
        each(&raw, &record.event)?;
        (seq, hash) = (raw.seq, raw.hash);
    }
    if (seq, hash) != header.head {
        return Err(StoreError::BackupChain(format!(
            "{} ends at record {seq}, but says it ends at record {}",
            file_name_of(path),
            header.head.0
        )));
    }
    Ok(())
}

/// Restores the backup of changes `backup` to a new company file at `target` (see
/// [`restore_verified`]). Nothing is left at `target` on any error.
fn restore_changes(
    backup: &Path,
    target: &Path,
) -> Result<(SqliteStore, crate::verify::VerifyReport), StoreError> {
    let chain = chain_for(backup)?;
    let Some((full, changes)) = chain.split_first() else {
        return Err(StoreError::BackupChain("no backup to restore".to_owned()));
    };
    let mut restored = restore_from(&full.path, target)?;
    let applied = changes
        .iter()
        .try_for_each(|link| apply_changes(&mut restored, link))
        .and_then(|()| finish_restore(&restored, changes.last().map_or(full.head, |l| l.head)));
    match applied {
        Ok(report) => Ok((restored, report)),
        Err(e) => {
            drop(restored);
            remove_company_files(target);
            Err(e)
        }
    }
}

/// The files restoring `backup` reads, in the order they are read: for a scheduled backup of
/// changes only (round s49), the full backup it builds on first, then each backup of changes up to
/// `backup`; for any other backup, `backup` alone. Nothing is changed.
///
/// # Errors
/// [`StoreError::BackupChain`] naming the file when a backup it builds on is not in its folder;
/// [`StoreError::Sqlite`] or [`StoreError::Io`] when a file cannot be read.
pub fn backup_chain(backup: &Path) -> Result<Vec<PathBuf>, StoreError> {
    if !is_changes_file(backup) {
        return Ok(vec![backup.to_path_buf()]);
    }
    Ok(chain_for(backup)?
        .into_iter()
        .map(|link| link.path)
        .collect())
}

/// The chain of the backup of changes `backup`, read from its folder.
fn chain_for(backup: &Path) -> Result<Vec<Link>, StoreError> {
    let dir = backup.parent().unwrap_or_else(|| Path::new("."));
    let header = {
        let conn = open_read_only(backup)?;
        read_changes_header(&conn, backup)?
    };
    let company_file = PathBuf::from(format!("{}.{EXTENSION}", header.stem));
    let versions = scheduled_versions(dir, &company_file)?;
    let index = versions
        .iter()
        .position(|v| v.path.file_name() == backup.file_name())
        .ok_or_else(|| {
            StoreError::BackupChain(format!(
                "{} is not named as a scheduled backup of {}",
                file_name_of(backup),
                header.stem
            ))
        })?;
    resolve_chain(&mut Links::new(&versions), index)
}

/// Applies one backup of changes to the restored file, in one transaction.
fn apply_changes(restored: &mut SqliteStore, link: &Link) -> Result<(), StoreError> {
    check_integrity(&link.path)?;
    let source = open_read_only(&link.path)?;
    let header = read_changes_header(&source, &link.path)?;
    if header.schema_version != i64::from(crate::schema::SCHEMA_VERSION) {
        return Err(StoreError::BackupChain(format!(
            "{} was taken of a company file of schema version {}",
            file_name_of(&link.path),
            header.schema_version
        )));
    }
    let tx = restored.conn.transaction()?;
    let head = chain_head(&tx)?.unwrap_or((0, crate::commit::GENESIS_HASH));
    if head != header.base {
        return Err(StoreError::BackupChain(format!(
            "{} does not build on the backup before it",
            file_name_of(&link.path)
        )));
    }
    let project = crate::commit::projections_enabled(&tx)?;
    if project != flag_in(&source)? {
        return Err(StoreError::BackupChain(format!(
            "{} does not fit the backup before it",
            file_name_of(&link.path)
        )));
    }
    {
        let mut insert = tx.prepare(
            "INSERT INTO events(seq, prev_hash, hash, meta, event) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for_each_change(&source, &header, &link.path, |raw, event| {
            insert.execute(rusqlite::params![
                raw.seq,
                raw.prev_hash,
                raw.hash,
                raw.meta,
                raw.event
            ])?;
            if project {
                let seq = u64::try_from(raw.seq)
                    .map_err(|_| StoreError::Encoding("negative event sequence".to_owned()))?;
                crate::commit::project_event(&tx, seq, event)?;
            }
            Ok(())
        })?;
    }
    tx.execute("DELETE FROM checkpoints", [])?;
    tx.execute("DELETE FROM meta", [])?;
    {
        let mut read = source.prepare("SELECT key, value FROM meta")?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(0)?;
            let value: Vec<u8> = row.get(1)?;
            tx.execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )?;
        }
        let mut read = source.prepare("SELECT day, seq, hash FROM checkpoints")?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let day: String = row.get(0)?;
            let seq: i64 = row.get(1)?;
            let hash: Vec<u8> = row.get(2)?;
            tx.execute(
                "INSERT INTO checkpoints(day, seq, hash) VALUES (?1, ?2, ?3)",
                rusqlite::params![day, seq, hash],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// The last checks of a restore from changes: the newest record is the one the newest backup
/// recorded, and the whole file passes its check (the chain, the company record, the tables).
fn finish_restore(
    restored: &SqliteStore,
    head: (i64, [u8; 32]),
) -> Result<crate::verify::VerifyReport, StoreError> {
    let now = chain_head(&restored.conn)?.unwrap_or((0, crate::commit::GENESIS_HASH));
    if now != head {
        return Err(StoreError::BackupChain(format!(
            "the restored file ends at record {}, but the backup at record {}",
            now.0, head.0
        )));
    }
    checked(restored)
}
