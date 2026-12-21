//! Password hashes of company users (s23), kept in the `meta` table and never in the event log.
//!
//! The event log is append-only and every record is shown by the audit reports, so a hash
//! written there would stay readable for ever. The user directory itself (names, security
//! levels, active or not) is in the log as audited setting changes; only the PHC hash string of
//! each user's password is kept here, under the key `credential.<user id>`. Changing a password
//! replaces the row; the audit event that records the change carries no hash.

use ledgerly_core::UserId;
use rusqlite::OptionalExtension;

use crate::{SqliteStore, StoreError};

fn key(user: UserId) -> String {
    format!("credential.{}", user.0)
}

impl SqliteStore {
    /// The stored password hash of `user`, or `None` when the user has none.
    ///
    /// # Errors
    /// [`StoreError::Sqlite`] on a read failure, [`StoreError::Encoding`] when the stored value is
    /// not UTF-8.
    pub fn credential(&self, user: UserId) -> Result<Option<String>, StoreError> {
        let blob: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key(user)], |r| {
                r.get(0)
            })
            .optional()?;
        blob.map(|b| {
            String::from_utf8(b).map_err(|_| StoreError::Encoding("a stored credential".to_owned()))
        })
        .transpose()
    }

    /// Stores `phc` as the password hash of `user`, replacing any earlier one.
    ///
    /// # Errors
    /// [`StoreError::Sqlite`] on a write failure. Nothing is changed then.
    pub fn set_credential(&self, user: UserId, phc: &str) -> Result<(), StoreError> {
        let turn = self.begin_write()?;
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![key(user), phc.as_bytes()],
        )?;
        self.finish_write(turn)
    }
}
