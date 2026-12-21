//! A company file that several computers work on (round s30).
//!
//! One computer keeps the file. Another takes a [`SqliteStore::snapshot`] of it and works on that
//! copy, held in memory only. What it wants to save is committed by the computer that keeps the
//! file, on one condition: the file still stands where the copy stands ([`SqliteStore::commit_at`]).
//! So every change is worked out on the books it is saved to, and the hash chain has one writer.
//! The records come back and are added to the copy as they are ([`SqliteStore::append_records`]):
//! a copy never hashes a record of its own.
//!
//! The password hashes of the company's users stay in the file; a snapshot has none.

use std::io::Cursor;
use std::path::PathBuf;

use ledgerly_core::EventSeq;
use rusqlite::{Connection, MAIN_DB, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::commit::{append, commit_on, projections_enabled, read_head, record_hash};
use crate::{AuditMeta, AuditRecord, CommitReceipt, Event, SqliteStore, StoreError};

/// Where a log stands: its newest record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    /// Its sequence number; 0 for an empty log.
    pub seq: EventSeq,
    /// Its hash; 32 zero bytes for an empty log.
    pub hash: [u8; 32],
}

impl SqliteStore {
    /// The newest record of the log.
    ///
    /// # Errors
    /// [`StoreError`] on a read failure.
    pub fn head(&self) -> Result<Head, StoreError> {
        let (seq, hash) = read_head(&self.conn)?;
        Ok(Head {
            seq: EventSeq(seq),
            hash,
        })
    }

    /// [`crate::Store::commit`], but only when the log stands at `expected`: the events were worked
    /// out on the books as they were there.
    ///
    /// # Errors
    /// [`StoreError::Moved`] when another writer was first; as [`crate::Store::commit`] otherwise.
    /// Nothing is written on error.
    pub fn commit_at(
        &mut self,
        expected: Head,
        events: &[Event],
        meta: &AuditMeta,
    ) -> Result<CommitReceipt, StoreError> {
        commit_on(self, Some(expected), events, meta)
    }

    /// The whole file as one image for another computer, without any password hash.
    ///
    /// # Errors
    /// [`StoreError`] when the file cannot be read.
    pub fn snapshot(&self) -> Result<Vec<u8>, StoreError> {
        let mut copy = open_image(&crate::vault::image_of(&self.conn)?)?;
        // What is deleted is also overwritten, so no hash stays behind in a free page.
        copy.pragma_update(None, "secure_delete", true)?;
        copy.execute("DELETE FROM meta WHERE key LIKE 'credential.%'", [])?;
        Ok(copy.serialize(MAIN_DB)?.to_vec())
    }

    /// A store over a [`SqliteStore::snapshot`], in memory. `name` stands where a file's path does.
    ///
    /// # Errors
    /// [`StoreError::NotACompanyFile`] or [`StoreError::SchemaTooNew`] when the image is not one
    /// this build reads.
    pub fn from_snapshot(name: &str, image: &[u8]) -> Result<SqliteStore, StoreError> {
        let path = PathBuf::from(name);
        let conn = open_image(image)?;
        let found = crate::schema::read_version(&conn, &path)?;
        crate::schema::refuse_too_new(found)?;
        let store = SqliteStore {
            conn,
            path: path.clone(),
            keeps_checkpoints: false,
            vault: None,
        };
        store.require_company_row(&path)?;
        Ok(store)
    }

    /// Adds records another computer committed, as they are. Each must follow the one before it,
    /// the first the newest one here, and carry its own right hash.
    ///
    /// # Errors
    /// [`StoreError::ChainBroken`] at the first record that does not; the errors of
    /// [`crate::Store::commit`]. Nothing is written on error.
    pub fn append_records(&mut self, records: &[AuditRecord]) -> Result<(), StoreError> {
        let keeps_checkpoints = self.keeps_checkpoints;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (mut seq, mut hash) = read_head(&tx)?;
        let project = projections_enabled(&tx)?;
        for record in records {
            let next = seq.checked_add(1) == Some(record.seq.0);
            let own = record_hash(record.seq, &record.prev_hash, &record.meta, &record.event)?;
            if !next || record.prev_hash != hash || record.hash != own {
                return Err(StoreError::ChainBroken(record.seq));
            }
            append(&tx, record, project)?;
            if keeps_checkpoints {
                let day = record.meta.at.date();
                crate::verify::keep_checkpoint(&tx, day, record.seq, &record.hash)?;
            }
            (seq, hash) = (record.seq.0, record.hash);
        }
        tx.commit()?;
        Ok(())
    }
}

fn open_image(image: &[u8]) -> Result<Connection, StoreError> {
    let mut conn = Connection::open_in_memory()?;
    conn.deserialize_read_exact(MAIN_DB, Cursor::new(image), image.len(), false)?;
    crate::vault::configure_memory(&conn)?;
    Ok(conn)
}
