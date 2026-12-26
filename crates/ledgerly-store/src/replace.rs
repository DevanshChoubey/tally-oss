//! Writing a new file whole and putting it in the place of another in one step, for the encrypted
//! company file ([`crate::vault`]).

use std::io::Write;
use std::path::{Path, PathBuf};

use rand_core::{OsRng, RngCore};

use crate::StoreError;

pub(crate) fn io(path: &Path, source: std::io::Error) -> StoreError {
    StoreError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// The file `path` names once links are followed. Every process locks and replaces that one.
pub(crate) fn real_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Suffix of the new file before it replaces the old one; a random number follows it.
const PART: &str = ".vault-part";

/// Writes `bytes`, flushed, to a new file beside `path` that no other writer uses, and returns it.
pub(crate) fn write_part(path: &Path, bytes: &[u8]) -> Result<PathBuf, StoreError> {
    let part = sibling(path, &format!("{PART}-{:016x}", OsRng.next_u64()));
    write_flushed(&part, bytes, true).inspect_err(|_| remove_if_there(&part))?;
    Ok(part)
}

pub(crate) fn write_flushed(path: &Path, bytes: &[u8], new: bool) -> Result<(), StoreError> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if new {
        options.create_new(true);
    } else {
        options.create(true).truncate(true);
    }
    options
        .open(path)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .map_err(|e| io(path, e))
}

/// Puts `part` in the place of `path` in one step.
pub(crate) fn replace_with(path: &Path, part: &Path) -> Result<(), StoreError> {
    if let Err(e) = std::fs::rename(part, path) {
        remove_if_there(part);
        return Err(io(path, e));
    }
    // The replacement itself is done, so a file system that cannot flush a folder is only noted.
    if let Err(e) = flush_folder(path) {
        tracing::debug!(error = %e, "the folder of the company file could not be flushed");
    }
    Ok(())
}

/// Flushes the folder of `path`: the name a file was just given reaches the disk with it. Windows
/// has no such call.
pub(crate) fn flush_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        std::fs::File::open(dir)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Removes new files that writers stopped before the replacement left beside `path`. Only for the
/// holder of the lock. (Where locks do not work, or beside an older build, this can take away a
/// file that is being written: that writer's replacement then fails and it reports no save.)
pub(crate) fn remove_old_parts(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let start = format!("{name}{PART}");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(&start))
        {
            remove_if_there(&entry.path());
        }
    }
}

pub(crate) fn remove_if_there(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "could not remove a file");
        }
    }
}

pub(crate) fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    PathBuf::from(p)
}
