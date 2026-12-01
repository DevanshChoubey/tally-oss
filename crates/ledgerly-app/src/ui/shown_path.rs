//! Paths as the app's words show them, and paths read back from a field.
//!
//! A note such as "Saved PDF to ..." names the file with [`shown_path`]: a path under the user's
//! home folder reads `~/...`, the way the setup wizard names the default company file
//! (`~/Documents/Ledgerly/<name>.ledgerly`). The capture tool also names a folder of its own with
//! [`show_paths_under`], so no committed image shows where the captures were taken.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Folders shown under another name: the real folder and the words shown for it. Empty in the
/// app; only the capture tool and tests add to it.
static ALIASES: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

/// Makes every path under `real` show as `shown` followed by the rest of the path, for example
/// `<capture dir>/scripted-saves/a.pdf` as `~/Documents/Ledgerly/a.pdf`. For the capture tool
/// and tests; the app never calls it. A later call for the same folder replaces the earlier one,
/// and so does a later call giving the same shown name to another folder: a field's text read
/// back by [`typed_path`] names one folder. Two spellings of one folder (a path and its
/// canonical form) may share a name.
pub fn show_paths_under(real: PathBuf, shown: &str) {
    let shown = shown.trim_end_matches('/').to_owned();
    let resolved_real = resolved(&real);
    let mut aliases = ALIASES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    aliases.retain(|(folder, name)| {
        *folder != real && (*name != shown || resolved(folder) == resolved_real)
    });
    aliases.push((real, shown));
    // The deepest folder is tried first, so a folder inside another keeps its own name.
    aliases.sort_by_key(|(folder, _)| std::cmp::Reverse(folder.components().count()));
}

/// `path` with links resolved as far as it exists: its deepest existing folder made canonical,
/// then the parts not made yet, so a folder through a link and its target agree before either
/// is created.
fn resolved(path: &Path) -> PathBuf {
    let mut tail = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = std::fs::canonicalize(at) {
            return tail.iter().rev().fold(real, |p, part| p.join(part));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_owned());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Forgets every folder named with [`show_paths_under`]. For tests, which share one process: a
/// test that names folders starts from none, so another test's names cannot read its fields.
pub fn clear_shown_paths() {
    ALIASES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// The user's home folder as [`crate::paths::home`] names it (so a test's or capture's override
/// counts here too), when it is absolute.
fn home() -> Option<PathBuf> {
    crate::paths::home().filter(|p| p.is_absolute())
}

/// `rest` written after `lead` with `/` between the parts.
fn joined(lead: &str, rest: &Path) -> String {
    let parts: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() {
        lead.to_owned()
    } else {
        format!("{lead}/{}", parts.join("/"))
    }
}

/// `path` as a note shows it: under a folder named with [`show_paths_under`], that name; under
/// the home folder, `~/...`; otherwise the path as it is. A folder matches as named, or with
/// links resolved on both sides the way [`show_paths_under`] resolves them, so a path spelled
/// through a link the folder was not named by (such as macOS's `/var` for `/private/var`)
/// still shows the name.
#[must_use]
pub fn shown_path(path: &Path) -> String {
    {
        let aliases = ALIASES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut resolved_path: Option<PathBuf> = None;
        for (folder, shown) in aliases.iter() {
            if let Ok(rest) = path.strip_prefix(folder) {
                return joined(shown, rest);
            }
            let whole = resolved_path.get_or_insert_with(|| resolved(path));
            if let Ok(rest) = whole.strip_prefix(resolved(folder)) {
                return joined(shown, rest);
            }
        }
    }
    if let Some(home) = home()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return joined("~", rest);
    }
    path.display().to_string()
}

/// The path a field's text names: the reverse of [`shown_path`], so a field filled with a shown
/// path opens the real file. `~/...` is read under the home folder; any other text is the path as
/// typed.
#[must_use]
pub fn typed_path(text: &str) -> PathBuf {
    {
        let aliases = ALIASES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // The longest shown name is tried first, so `~/Documents/Ledgerly/a` is not read as
        // `a` in a `Ledgerly` folder under the folder shown as `~/Documents`.
        let mut by_shown: Vec<&(PathBuf, String)> = aliases.iter().collect();
        by_shown.sort_by_key(|(_, shown)| std::cmp::Reverse(shown.len()));
        for (folder, shown) in by_shown {
            if text == shown {
                return folder.clone();
            }
            if let Some(rest) = text.strip_prefix(shown.as_str())
                && let Some(rest) = rest.strip_prefix('/')
            {
                return folder.join(rest);
            }
        }
    }
    if let Some(home) = home() {
        if text == "~" {
            return home;
        }
        if let Some(rest) = text.strip_prefix("~/") {
            return home.join(rest);
        }
    }
    PathBuf::from(text)
}

/// The local folder prefixes no committed image may show: `/media/` and `/home/`, and the macOS
/// and Windows home folders (`/Users/`, `C:\Users\`). The capture tool refuses a frame whose
/// words contain one.
pub const LOCAL_PREFIXES: [&str; 4] = ["/media/", "/home/", "/Users/", ":\\Users\\"];

/// The first of `texts` that names a local folder (see [`LOCAL_PREFIXES`]), if one does.
#[must_use]
pub fn first_local_path<'a>(texts: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    texts
        .into_iter()
        .find(|text| LOCAL_PREFIXES.iter().any(|prefix| text.contains(prefix)))
}
