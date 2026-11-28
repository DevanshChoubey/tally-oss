//! The user's home folder, and paths as the screens show them: under the home folder a path is
//! written `~/...`, and a typed `~/...` means the home folder. A screen never shows the machine's
//! own home path (its user name), and a capture shows the same text on every machine.

use std::path::{Path, PathBuf};

/// A home folder to use instead of `$HOME` (captures and tests).
static HOME_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Makes [`home`] answer `dir` instead of the user's home folder. The first call wins; the real
/// window never calls it.
pub fn set_home_override(dir: PathBuf) {
    let _first = HOME_OVERRIDE.set(dir);
}

/// Whether [`set_home_override`] has been called (captures check it before writing a file under
/// `~`).
#[must_use]
pub fn home_is_overridden() -> bool {
    HOME_OVERRIDE.get().is_some()
}

/// The home folder: the override, `$HOME` or `%USERPROFILE%`.
#[must_use]
pub fn home() -> Option<PathBuf> {
    HOME_OVERRIDE
        .get()
        .cloned()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

/// `path` as a screen shows it: `~/...` under the home folder, else in full.
#[must_use]
pub fn display(path: &Path) -> String {
    if let Some(rest) = home().and_then(|h| path.strip_prefix(&h).ok().map(Path::to_path_buf)) {
        if rest.as_os_str().is_empty() {
            return "~".to_owned();
        }
        // Joined with `/` on every system, so a capture taken on Windows shows the same text.
        let parts: Vec<String> = rest
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        return format!("~/{}", parts.join("/"));
    }
    path.display().to_string()
}

/// The path a typed `text` means: `~` and `~/...` are under the home folder; anything else is
/// taken as typed. Surrounding blanks are ignored.
#[must_use]
pub fn expand(text: &str) -> PathBuf {
    let text = text.trim();
    let rest = if text == "~" {
        Some("")
    } else {
        text.strip_prefix("~/")
    };
    match (rest, home()) {
        (Some(rest), Some(home)) => home.join(rest),
        (Some(_), None) | (None, _) => PathBuf::from(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_outside_home_is_shown_and_read_as_typed() {
        assert_eq!(
            expand(" /srv/books/x.csv "),
            PathBuf::from("/srv/books/x.csv")
        );
        assert_eq!(expand("relative/x.csv"), PathBuf::from("relative/x.csv"));
    }

    #[test]
    fn home_round_trips_through_the_tilde() {
        let Some(home) = home() else { return };
        let file = home.join("Documents").join("a.csv");
        assert_eq!(display(&file), "~/Documents/a.csv");
        assert_eq!(expand("~/Documents/a.csv"), file);
        assert_eq!(display(&home), "~");
    }
}
