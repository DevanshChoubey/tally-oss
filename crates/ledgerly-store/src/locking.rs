//! A lock between processes, held on a small file beside the thing it guards.
//!
//! The lock is the operating system's own (`std::fs::File::try_lock`: `flock` on Linux and macOS,
//! `LockFileEx` on Windows). It belongs to the open file, not to the file on disk, so it ends when
//! the process that holds it ends, however it ends. A lock file left on disk means nothing by
//! itself: only an open handle with the lock on it does.
//!
//! # Network folders
//!
//! Whether two computers see each other's lock on a shared folder depends on the file server, its
//! protocol and how each computer mounted it. That was not shown to be safe here, and nothing in
//! this program can find it out. A folder that refuses locks gives an error, and what needed the
//! lock is not done; a folder that accepts a lock and does not tell the other computer cannot be
//! recognised.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::Duration;

/// Pause between two tries for a lock another process holds.
const PAUSE: Duration = Duration::from_millis(20);

/// A lock held until this value is dropped or the process ends.
#[derive(Debug)]
pub(crate) struct FileLock {
    _file: File,
}

impl FileLock {
    /// Takes the lock on `path`, creating the file when it is missing, and tries again for about
    /// `wait` while another handle holds it. `None` when it is still held then.
    ///
    /// # Errors
    /// What the system says when the file cannot be created or its folder keeps no locks.
    pub(crate) fn take(path: &Path, wait: Duration) -> std::io::Result<Option<FileLock>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let mut left = wait.as_millis() / PAUSE.as_millis();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Some(FileLock { _file: file })),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
            if left == 0 {
                return Ok(None);
            }
            left -= 1;
            std::thread::sleep(PAUSE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_keeps_a_second_handle_out_until_it_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.lock");
        let held = FileLock::take(&path, Duration::ZERO).unwrap();
        assert!(held.is_some());
        assert!(FileLock::take(&path, Duration::ZERO).unwrap().is_none());
        drop(held);
        assert!(path.exists(), "the file stays; it is not the lock");
        assert!(FileLock::take(&path, Duration::ZERO).unwrap().is_some());
    }
}
