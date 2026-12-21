//! SQLite event store (spec 4, 6.1, 6.6).
//!
//! The append-only, hash-chained event log is the source of truth. [`Store`] is the only seam
//! between the engine and storage (rule C2); [`SqliteStore`] is its only implementation.

mod event;
mod sqlite;

pub mod backup;
pub mod commit;
mod credentials;
pub mod follow;
pub mod load;
pub mod schema;
pub mod shared;
pub mod stock_load;
pub mod trail;
mod vault;
pub mod verify;

pub use event::{
    Actor, AuditMeta, AuditRecord, CommitReceipt, Event, StoredImsAction, StoredStatementLine,
};
pub use sqlite::SqliteStore;
pub use vault::{RecoveryKey, VAULT_MAGIC, VaultSecret, is_vault_file};

use ledgerly_core::{EventSeq, Period, VoucherId};
use ledgerly_model::Books;
use thiserror::Error;

/// Storage for one company.
pub trait Store {
    /// Appends `events` atomically, chaining each to the previous record's hash.
    ///
    /// # Errors
    /// [`StoreError`] when nothing was written.
    fn commit(&mut self, events: &[Event], meta: &AuditMeta) -> Result<CommitReceipt, StoreError>;

    /// Loads masters, vouchers, postings and stock movements. `period` limits vouchers by date;
    /// `None` loads everything.
    ///
    /// # Errors
    /// [`StoreError`] on a read failure.
    fn load_books(&self, period: Option<Period>) -> Result<Books, StoreError>;

    /// Reads up to `limit` audit records starting at `from`.
    ///
    /// # Errors
    /// [`StoreError`] on a read failure.
    fn events(&self, from: EventSeq, limit: usize) -> Result<Vec<AuditRecord>, StoreError>;
}

/// Storage errors.
#[derive(Debug, Error)]
pub enum StoreError {
    /// SQLite failed.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// File system failed.
    #[error("file error at {path}: {source}")]
    Io {
        /// Path involved.
        path: String,
        /// Cause.
        source: std::io::Error,
    },
    /// Serialising or deserialising an event failed, or stored data does not fit the replay.
    #[error("event encoding error: {0}")]
    Encoding(String),
    /// A voucher uses a feature whose effect is not documented, so no figure is computed for it.
    /// This is valid input that Ledgerly does not handle yet, not corrupt data.
    #[error("the voucher with id {} is not supported: {reason}", voucher.0)]
    Unsupported {
        /// The voucher that cannot be projected.
        voucher: VoucherId,
        /// What is not handled.
        reason: String,
    },
    /// The file was written by a newer version of Ledgerly.
    #[error("this company file uses schema version {found}; this build supports up to {supported}")]
    SchemaTooNew {
        /// Version in the file.
        found: u32,
        /// Newest version this build reads.
        supported: u32,
    },
    /// The file is not a Ledgerly company file.
    #[error("{0} is not a Ledgerly company file")]
    NotACompanyFile(String),
    /// Another writer saved first, so nothing was written: what was to be saved was worked out on
    /// books that are not the newest any more.
    #[error("the books changed while this was being saved; nothing was saved")]
    Moved,
    /// The audit chain is broken at this sequence number.
    #[error("audit chain broken at event {0:?}")]
    ChainBroken(EventSeq),
    /// A part of the store is not built yet (Wave 0 placeholder; names the plan card).
    #[error("not built yet (plan card {0})")]
    NotBuilt(&'static str),
    /// The file is an encrypted company file (a vault): it opens only with its password or
    /// recovery key, through [`SqliteStore::open_vault`].
    #[error("{0} is an encrypted company file; open it with its vault password")]
    Encrypted(String),
    /// A vault refused: a wrong password or key, a damaged file, or a file written by another
    /// program since this one opened it. The message says which, and never holds a secret.
    #[error("{0}")]
    VaultRefused(String),
    /// A backup of changes only (round s49) cannot be restored: a backup it builds on is missing
    /// or does not fit it. The message names the file.
    #[error("the backup cannot be restored: {0}")]
    BackupChain(String),
}

impl StoreError {
    /// Whether SQLite gave up because another connection holds the file, past the busy timeout.
    /// The file itself may be sound.
    #[must_use]
    pub fn is_in_use(&self) -> bool {
        matches!(
            self.sqlite_code(),
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
        )
    }

    /// Whether SQLite could not open or read the file at all (no such path, no permission, a
    /// failing disk or network folder). This says nothing of what the file holds.
    #[must_use]
    pub fn is_unreachable(&self) -> bool {
        matches!(
            self.sqlite_code(),
            Some(
                rusqlite::ErrorCode::CannotOpen
                    | rusqlite::ErrorCode::SystemIoFailure
                    | rusqlite::ErrorCode::PermissionDenied
            )
        )
    }

    fn sqlite_code(&self) -> Option<rusqlite::ErrorCode> {
        if let StoreError::Sqlite(error) = self {
            error.sqlite_error_code()
        } else {
            None
        }
    }
}
