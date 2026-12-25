use std::path::PathBuf;

use ledgerly_core::{EventSeq, Period};
use ledgerly_model::Books;

use crate::{AuditMeta, AuditRecord, CommitReceipt, Event, Store, StoreError};

/// A company stored in one SQLite file (WAL mode). Created and opened by
/// `SqliteStore::create`/`SqliteStore::open` in [`crate::schema`] (card S1).
#[derive(Debug)]
pub struct SqliteStore {
    /// The open connection.
    #[allow(dead_code, reason = "read by cards S1-S6; Wave 0 only declares it")]
    pub(crate) conn: rusqlite::Connection,
    /// Path of the company file.
    pub(crate) path: PathBuf,
    /// The keys of an encrypted file; `None` for a plain file. See [`SqliteStore::open_vault`].
    pub(crate) vault: Option<crate::vault::VaultState>,
    /// Whether every commit writes the day's checkpoint. See [`SqliteStore::keep_checkpoints`].
    pub(crate) keeps_checkpoints: bool,
}

impl SqliteStore {
    /// Path of the company file.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Whether the file is open for reading only, because it or its folder cannot be written: every
    /// write then fails and changes nothing.
    ///
    /// # Errors
    /// [`StoreError::Sqlite`] when the connection cannot be asked.
    pub fn is_read_only(&self) -> Result<bool, StoreError> {
        if self.vault.is_some() {
            return Ok(self.folder_takes_a_file().is_err());
        }
        // A plain file is in memory only when it could not be opened where it is.
        // Asked of SQLite itself, which has more than one reason: the write lock is taken and given
        // back, and nothing is written. Somebody else holding it says that the file can be written.
        self.conn.busy_timeout(std::time::Duration::ZERO)?;
        let turn = self.conn.execute_batch("BEGIN IMMEDIATE");
        let back = match &turn {
            Ok(()) => self.conn.execute_batch("ROLLBACK"),
            Err(_) => Ok(()),
        };
        self.conn.busy_timeout(std::time::Duration::from_secs(5))?;
        back?;
        match turn {
            Ok(()) => Ok(false),
            Err(e) if crate::read_only::cannot_write(&e) => Ok(true),
            Err(e) => {
                let e = StoreError::from(e);
                if e.is_in_use() { Ok(false) } else { Err(e) }
            }
        }
    }

    /// Switches on maintenance of the `masters`, `vouchers` and `postings` projection tables
    /// (card C6). The tables are first built from the whole event log, then every later
    /// [`Store::commit`] updates them in the same transaction as its events, so
    /// [`crate::backup::rebuild_projections_and_compare`] reports a match.
    ///
    /// Returns `true` when this call switched maintenance on and `false` when it already was.
    /// Files are never switched on by opening them: a file written before this existed keeps
    /// empty tables and the rebuild check reports them as not maintained. The call refuses
    /// (without changing anything) a file whose projection tables already hold rows, and a file
    /// whose log cannot be replayed.
    ///
    /// # Errors
    /// [`StoreError::Encoding`] as above, [`StoreError::Sqlite`] on a write failure.
    pub fn enable_projections(&self) -> Result<bool, StoreError> {
        crate::commit::enable_projections(self)
    }

    /// From now on every commit through this store also writes the checkpoint of its day, in the
    /// same transaction, so the newest checkpoint always names the newest event
    /// ([`crate::verify`]), and seals the company record of a file that has no seal yet. The
    /// program switches this on for every company it opens; nothing is written by the call.
    pub fn keep_checkpoints(&mut self) {
        self.keeps_checkpoints = true;
    }

    /// Whether `commit` maintains the projection tables of this file.
    ///
    /// # Errors
    /// [`StoreError::Sqlite`] on a read failure.
    pub fn projections_enabled(&self) -> Result<bool, StoreError> {
        crate::commit::projections_enabled(&self.conn)
    }
}

impl Store for SqliteStore {
    fn commit(&mut self, events: &[Event], meta: &AuditMeta) -> Result<CommitReceipt, StoreError> {
        crate::commit::commit_events(self, events, meta)
    }

    fn load_books(&self, period: Option<Period>) -> Result<Books, StoreError> {
        crate::load::load_books(self, period)
    }

    fn events(&self, from: EventSeq, limit: usize) -> Result<Vec<AuditRecord>, StoreError> {
        crate::commit::read_events(self, from, limit)
    }
}
