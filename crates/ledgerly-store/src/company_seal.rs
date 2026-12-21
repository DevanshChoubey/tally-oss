//! Whether the company record in the `meta` table is the one the program wrote.
//!
//! The company's name, address and settings are kept in `meta`, outside the hashed log. Two things
//! say what the record should be:
//!
//! - every change of it is an event ([`crate::commit::COMPANY_RECORD_KEY`]) that holds the whole new record, so
//!   once it was changed in the program, the log says what it is, under the hash chain;
//! - a company never changed since it was created has no such event. For it, `meta` holds a hash of
//!   the record (the seal), written with it. A file made by an older build gets its seal at the
//!   first change a newer build saves; until then nothing says what its record was.
//!
//! The seal is in the same table as the record. It shows an edit by a tool that knows nothing of
//! it, and damage; it does not stop somebody who writes both.
//!
//! An older build changes the record without its seal, but not without its event, so the event
//! decides whenever there is one.

use ledgerly_core::EventSeq;
use ledgerly_model::Company;
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::verify::ChainProblem;
use crate::{SqliteStore, StoreError};

/// Key of the seal in `meta`.
const SEAL_KEY: &str = "company.seal";

/// Seals the company record as it stands. Call it in the transaction that writes the record.
pub(crate) fn write(conn: &Connection) -> Result<(), StoreError> {
    if let Some(blob) = value(conn, "company")? {
        conn.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![SEAL_KEY, hash(&blob)],
        )?;
    }
    Ok(())
}

/// Seals the company record of a file that has no seal yet.
pub(crate) fn write_if_missing(conn: &Connection) -> Result<(), StoreError> {
    if value(conn, SEAL_KEY)?.is_none() {
        write(conn)?;
    }
    Ok(())
}

/// Whether the file has a seal and the record agrees with it.
pub(crate) fn agrees(conn: &Connection) -> Result<bool, StoreError> {
    Ok(match (value(conn, "company")?, value(conn, SEAL_KEY)?) {
        (Some(blob), Some(seal)) => seal == hash(&blob),
        (None, _) | (_, None) => false,
    })
}

/// What is wrong with the company record, given the last change of it in the log: its sequence
/// number and the record it holds, as JSON.
pub(crate) fn problem(
    store: &SqliteStore,
    last_change: Option<&(EventSeq, String)>,
) -> Result<Option<ChainProblem>, StoreError> {
    let altered = |detail: String| Ok(Some(ChainProblem::CompanyRecordAltered { detail }));
    let Some(blob) = value(&store.conn, "company")? else {
        return altered("it is missing".to_owned());
    };
    let kept: Company = match ciborium::from_reader(blob.as_slice()) {
        Ok(company) => company,
        Err(e) => return altered(format!("it cannot be read: {e}")),
    };
    if let Some((seq, json)) = last_change {
        return match serde_json::from_str::<Company>(json) {
            Ok(company) if company == kept => Ok(None),
            Ok(_) => altered(format!("it differs from event {}, its last change", seq.0)),
            Err(e) => altered(format!("event {} cannot be compared: {e}", seq.0)),
        };
    }
    match value(&store.conn, SEAL_KEY)? {
        Some(seal) if seal != hash(&blob) => {
            altered("it was changed after the program wrote it".to_owned())
        }
        Some(_) | None => Ok(None),
    }
}

fn hash(blob: &[u8]) -> Vec<u8> {
    Sha256::digest(blob).to_vec()
}

fn value(conn: &Connection, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}
