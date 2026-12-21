//! What a person is told when SQLite fails: what is wrong and what to do, once, with SQLite's own
//! code for whoever helps them.

use rusqlite::ErrorCode;

/// The message for `error`.
pub(crate) fn sqlite(error: &rusqlite::Error) -> String {
    let (Some(code), Some(raw)) = (error.sqlite_error_code(), error.sqlite_error()) else {
        return format!("database error: {error}");
    };
    let Some(what) = plain(code) else {
        return format!("database error: {error}");
    };
    format!("{what} (SQLite code {})", raw.extended_code)
}

fn plain(code: ErrorCode) -> Option<&'static str> {
    const WORDS: [(ErrorCode, &str); 10] = [
        (
            ErrorCode::DatabaseCorrupt,
            "the file is damaged: a part of it cannot be read. Keep the file and restore the newest \
             backup that passes its check",
        ),
        (
            ErrorCode::NotADatabase,
            "the file is not a company file, or its beginning is damaged",
        ),
        (
            ErrorCode::SystemIoFailure,
            "the disk or network folder failed while the file was being read or written. Check the \
             disk and its free space, then try again",
        ),
        (
            ErrorCode::DiskFull,
            "the disk is full, so nothing was saved. Free some space and try again",
        ),
        (
            ErrorCode::ReadOnly,
            "the file or its folder is read-only, so nothing was saved. Copy the file to a folder \
             you can write to, or make it writable",
        ),
        (
            ErrorCode::CannotOpen,
            "the file could not be opened. Check that it is there and that you may read it and \
             write to its folder",
        ),
        (
            ErrorCode::PermissionDenied,
            "the system does not allow this file to be used. Check who may read and write it",
        ),
        (
            ErrorCode::DatabaseBusy,
            "another program is using the file. Try again in a moment",
        ),
        (
            ErrorCode::DatabaseLocked,
            "the file is in use. Try again in a moment",
        ),
        (
            ErrorCode::OutOfMemory,
            "there is not enough memory for this file. Close other programs and try again",
        ),
    ];
    WORDS
        .iter()
        .find_map(|(known, words)| (*known == code).then_some(*words))
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi;

    use crate::StoreError;

    fn said(code: i32, text: &str) -> StoreError {
        StoreError::from(rusqlite::Error::SqliteFailure(
            ffi::Error::new(code),
            Some(text.to_owned()),
        ))
    }

    /// Codes from <https://sqlite.org/rescode.html>: 11 is `SQLITE_CORRUPT`; 4874 is
    /// `SQLITE_IOERR_SHMSIZE`, 10 | (19 << 8) = 10 + 4864.
    #[test]
    fn a_sqlite_failure_is_said_once_in_plain_words_with_its_code() {
        let damaged = said(11, "database disk image is malformed");
        let text = damaged.to_string();
        assert!(text.contains("the file is damaged"), "{text}");
        assert!(text.ends_with("(SQLite code 11)"), "{text}");
        assert!(!text.contains("malformed"), "{text}");
        // A caller that prints the whole chain of causes prints nothing twice.
        assert!(std::error::Error::source(&damaged).is_none());

        let disk = said(4874, "disk I/O error").to_string();
        assert!(disk.contains("disk or network folder failed"), "{disk}");
        assert!(disk.ends_with("(SQLite code 4874)"), "{disk}");
    }
}
