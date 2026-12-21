//! Reading a company file that cannot be written: a read-only file, folder or disk.
//!
//! A company file is in SQLite's WAL mode, and SQLite reads such a file only when it can make its
//! `-shm` file beside it. In a folder that cannot be written it refuses, although nothing is to be
//! changed. The whole file is then read into memory and opened there, for reading only.
//!
//! The copy in memory is the file as it was at one moment: a file that changed while it was read is
//! refused. Changes still in a `-wal` (or `-journal`) file beside it are not in the copy, so a file
//! that has them is refused too, never shown without them. The cost is the file's size in memory.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, MAIN_DB, OpenFlags};

use crate::StoreError;

/// Whether `error` says that the file or its folder cannot be written, so that a reader may still
/// get by with [`connect`].
pub(crate) fn cannot_write(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::PermissionDenied)
    )
}

/// A connection that reads the SQLite file at `path` and cannot change it.
///
/// # Errors
/// [`StoreError::NotACompanyFile`] when the file is not a SQLite database; the errors of
/// [`in_memory`]; [`StoreError::Sqlite`] otherwise.
pub(crate) fn connect(path: &Path) -> Result<Connection, StoreError> {
    let direct = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    // SQLite opens the file only when it is first read.
    .and_then(|conn| {
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
        Ok(conn)
    });
    match direct {
        Ok(conn) => Ok(conn),
        Err(e) if cannot_write(&e) => in_memory(path),
        Err(e) if e.sqlite_error_code() == Some(ErrorCode::NotADatabase) => {
            Err(StoreError::NotACompanyFile(path.display().to_string()))
        }
        Err(e) => Err(StoreError::Sqlite(e)),
    }
}

/// The file at `path` read whole into memory, open for reading only.
///
/// # Errors
/// [`StoreError::Io`] when it cannot be read; [`StoreError::FileBusy`] when it changed meanwhile;
/// [`StoreError::UnmergedChanges`] when changes are in a file beside it.
pub(crate) fn in_memory(path: &Path) -> Result<Connection, StoreError> {
    let io = |source| StoreError::Io {
        path: path.display().to_string(),
        source,
    };
    let stamp = || std::fs::metadata(path).and_then(|m| Ok((m.len(), m.modified()?)));
    refuse_unmerged(path)?;
    let before = stamp().map_err(io)?;
    let mut image = std::fs::read(path).map_err(io)?;
    refuse_unmerged(path)?;
    if stamp().map_err(io)? != before {
        return Err(StoreError::FileBusy(path.display().to_string()));
    }
    // Bytes 18 and 19 are the file format write and read versions: 2 is WAL, which a database in
    // memory cannot be, 1 is legacy.
    if let Some(versions) = image.get_mut(18..20) {
        versions.copy_from_slice(&[1, 1]);
    }
    let mut conn = Connection::open_in_memory()?;
    conn.deserialize_read_exact(MAIN_DB, Cursor::new(image.as_slice()), image.len(), true)?;
    crate::vault::configure_memory(&conn)?;
    Ok(conn)
}

fn refuse_unmerged(path: &Path) -> Result<(), StoreError> {
    for suffix in ["-wal", "-journal"] {
        let mut beside = path.as_os_str().to_owned();
        beside.push(suffix);
        let beside = PathBuf::from(beside);
        if std::fs::metadata(&beside).is_ok_and(|m| m.len() > 0) {
            return Err(StoreError::UnmergedChanges(beside.display().to_string()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in WAL mode, as a company file is, with one row; closed, so nothing is beside it.
    fn wal_file(dir: &Path) -> PathBuf {
        let path = dir.join("a.ledgerly");
        let conn = Connection::open(&path).unwrap();
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .unwrap();
        conn.execute_batch("CREATE TABLE t(x INTEGER); INSERT INTO t VALUES (42);")
            .unwrap();
        path
    }

    /// The tests may run as a user no permission stops, so the fallback itself is tested, not
    /// the folder that leads to it.
    #[test]
    fn the_copy_in_memory_reads_and_copies_and_never_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = wal_file(dir.path());
        let before = std::fs::read(&path).unwrap();
        // Byte 18 is 2 for a file in WAL mode (<https://sqlite.org/fileformat2.html>, 1.3.3).
        assert_eq!(before.get(18), Some(&2));
        let conn = in_memory(&path).unwrap();
        let x: i64 = conn.query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(x, 42);
        assert!(conn.execute("INSERT INTO t VALUES (1)", []).is_err());
        // What a backup does.
        let copy = dir.path().join("copy");
        conn.execute("VACUUM INTO ?1", [copy.to_str().unwrap()])
            .unwrap();
        let copied: i64 = Connection::open(&copy)
            .unwrap()
            .query_row("SELECT x FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(copied, 42);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn changes_left_beside_the_file_are_never_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let path = wal_file(dir.path());
        std::fs::write(dir.path().join("a.ledgerly-wal"), b"changes").unwrap();
        let refused = in_memory(&path).unwrap_err();
        assert!(
            matches!(&refused, StoreError::UnmergedChanges(file) if file.ends_with("-wal")),
            "{refused:?}"
        );
    }
}
