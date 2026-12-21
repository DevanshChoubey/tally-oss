//! The language this person chose (round s110), kept in the user's config folder, outside every
//! company file: `<config>/ledgerly/language.toml`, holding the code of a translation file
//! (`language = "hi"`). A missing file is no choice, which is English.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file name inside `<config>/ledgerly/`.
const FILE_NAME: &str = "language.toml";

/// What the file holds.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    /// The language's code.
    language: String,
}

/// The code kept in `dir`, or `None` when there is no file.
///
/// # Errors
/// The file exists and cannot be read or is not valid.
pub fn load(dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str::<Stored>(&text)
            .map(|s| Some(s.language))
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Keeps `code` in `dir`, creating the folder when needed.
///
/// # Errors
/// The folder or file cannot be written.
pub fn save(dir: &Path, code: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(FILE_NAME);
    let stored = Stored {
        language: code.to_owned(),
    };
    let text = toml::to_string(&stored).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}
