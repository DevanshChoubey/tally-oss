//! A backup while it is being written: `<name>.partial`, and the removal of those a stopped program
//! left behind.
//!
//! While it writes, a program holds a lock on `<name>.partial.lock` ([`crate::locking`]). Both files
//! are gone when the backup is finished or has failed. A program that is killed leaves them, but not
//! the lock. [`clear`] removes such leftovers when all of this holds:
//!
//! - the name is one of this company's backups;
//! - nothing holds the lock: the program that wrote it has ended;
//! - none of its files was written for a day. The lock alone is not proof for a file that a build
//!   from before this rule is writing (it takes no lock), or another computer on a network folder
//!   that does not pass locks on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use time::OffsetDateTime;

use crate::StoreError;
use crate::locking::FileLock;

/// Suffix of a backup that is still being written or verified.
pub(crate) const SUFFIX: &str = ".partial";

/// What a backup being written can leave, as suffixes of its final name: the file, SQLite's
/// journal for it, the temporary file older builds wrote encrypted backups through, and the lock.
const PARTS: [&str; 4] = [
    SUFFIX,
    ".partial-journal",
    ".partial.vault-part",
    ".partial.lock",
];

/// How long a leftover must have been left alone.
const UNTOUCHED: time::Duration = time::Duration::DAY;

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn io(path: &Path, source: std::io::Error) -> StoreError {
    StoreError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn taken(path: &Path) -> StoreError {
    io(path, std::io::ErrorKind::AlreadyExists.into())
}

fn remove(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "could not remove a partial backup");
        }
    }
}

/// The unfinished file of one backup. Dropping it removes the file.
#[derive(Debug)]
pub(crate) struct Partial {
    target: PathBuf,
    path: PathBuf,
    /// `None` in a folder that keeps no locks: the leftovers there are told by their age alone.
    _lock: Option<FileLock>,
}

impl Partial {
    /// Makes the empty unfinished file for the backup `target`. Nobody else has it: its creation
    /// fails when it exists.
    ///
    /// # Errors
    /// [`StoreError::Io`], of kind `AlreadyExists` when `target` or its unfinished file exists.
    pub(crate) fn start(target: &Path) -> Result<Partial, StoreError> {
        if target.exists() {
            return Err(taken(target));
        }
        let lock_file = beside(target, ".partial.lock");
        let lock = match FileLock::take(&lock_file, Duration::ZERO) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) => return Err(taken(target)),
            Err(e) => {
                tracing::debug!(error = %e, "the backup folder keeps no locks");
                None
            }
        };
        let path = beside(target, SUFFIX);
        if let Err(e) = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            remove(&lock_file);
            return Err(io(&path, e));
        }
        Ok(Partial {
            target: target.to_path_buf(),
            path,
            _lock: lock,
        })
    }

    /// The unfinished file.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Gives the finished backup its own name.
    ///
    /// # Errors
    /// [`StoreError::Io`], of kind `AlreadyExists` when a file of that name appeared meanwhile.
    pub(crate) fn finish(self) -> Result<(), StoreError> {
        if self.target.exists() {
            return Err(taken(&self.target));
        }
        std::fs::rename(&self.path, &self.target).map_err(|e| io(&self.target, e))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // After `finish` the first is not there any more. The lock is still held here.
        for part in PARTS {
            remove(&beside(&self.target, part));
        }
    }
}

/// Removes what stopped programs left in `dir` of backups whose final name `is_ours` knows, as the
/// module documentation says. A leftover that cannot be judged or removed stays.
pub(crate) fn clear(dir: &Path, now: OffsetDateTime, is_ours: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut names = BTreeSet::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let backup = PARTS.iter().find_map(|part| name.strip_suffix(part));
        if let Some(backup) = backup.filter(|b| is_ours(b)) {
            names.insert(backup.to_owned());
        }
    }
    for name in names {
        clear_one(&dir.join(name), now);
    }
}

fn clear_one(target: &Path, now: OffsetDateTime) {
    let left_alone = |suffix: &&str| match std::fs::metadata(beside(target, suffix)) {
        Ok(m) => m
            .modified()
            .is_ok_and(|at| now - OffsetDateTime::from(at) >= UNTOUCHED),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    // Asked before the lock is tried: trying it can create the lock file.
    if !PARTS.iter().all(left_alone) {
        return;
    }
    let lock_file = beside(target, ".partial.lock");
    let _held = if lock_file.exists() {
        match FileLock::take(&lock_file, Duration::ZERO) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) | Err(_) => return,
        }
    } else {
        None
    };
    for part in PARTS {
        remove(&beside(target, part));
    }
    tracing::info!(backup = %target.display(), "removed what an unfinished backup left behind");
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    const NAME: &str = "books-backup-20261201T000000Z.ledgerly";

    /// Writes a leftover last touched `ago` before now.
    fn leftover(dir: &Path, suffix: &str, ago: Duration) -> PathBuf {
        let path = beside(&dir.join(NAME), suffix);
        let file = std::fs::File::create(&path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + NOW - ago)
            .unwrap();
        path
    }

    /// The clock of these tests: day 20,000 after 1970-01-01.
    const NOW: Duration = Duration::from_hours(20_000 * 24);
    const TWO_DAYS: Duration = Duration::from_hours(48);
    const AN_HOUR: Duration = Duration::from_hours(1);

    fn clear_at_now(dir: &Path) {
        clear(dir, OffsetDateTime::UNIX_EPOCH + NOW, |name| name == NAME);
    }

    #[test]
    fn what_a_killed_backup_left_is_removed_after_a_day() {
        let dir = tempfile::tempdir().unwrap();
        for part in PARTS {
            leftover(dir.path(), part, TWO_DAYS);
        }
        let other = dir.path().join("other-backup-x.ledgerly.partial");
        std::fs::write(&other, b"x").unwrap();
        clear_at_now(dir.path());
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(left, [other], "only another company's file stays");
    }

    #[test]
    fn a_partial_whose_writer_lives_is_never_removed() {
        let dir = tempfile::tempdir().unwrap();
        let partial = leftover(dir.path(), SUFFIX, TWO_DAYS);
        let lock = leftover(dir.path(), ".partial.lock", TWO_DAYS);
        // Another handle holds the lock, as another process would.
        let held = FileLock::take(&lock, Duration::ZERO).unwrap().unwrap();
        clear_at_now(dir.path());
        assert!(partial.exists());
        drop(held);
        clear_at_now(dir.path());
        assert!(!partial.exists());
    }

    /// A build from before the lock may be writing it.
    #[test]
    fn a_fresh_partial_without_a_lock_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let partial = leftover(dir.path(), SUFFIX, AN_HOUR);
        // One of its files fresh is enough.
        leftover(dir.path(), ".partial-journal", TWO_DAYS);
        clear_at_now(dir.path());
        assert!(partial.exists());
    }

    #[test]
    fn two_writers_never_share_a_partial_and_a_dropped_one_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(NAME);
        let first = Partial::start(&target).unwrap();
        let second = Partial::start(&target).unwrap_err();
        assert!(
            matches!(&second, StoreError::Io { source, .. }
                if source.kind() == std::io::ErrorKind::AlreadyExists),
            "{second:?}"
        );
        assert!(first.path().exists(), "the second did not touch it");
        drop(first);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let again = Partial::start(&target).unwrap();
        again.finish().unwrap();
        assert!(target.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
