//! Whether this person wants Reduce motion (round s28): loading skeletons are drawn still, with
//! no band sweeping across them. Kept in the user's config folder, outside every company file:
//! `<config>/ledgerly/reduce-motion.toml`. Off unless the file says `reduce = true`; a missing
//! file is off, and a file that cannot be read is reported.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ui::skeleton::{self, Motion};

/// The file name inside `<config>/ledgerly/`.
const FILE_NAME: &str = "reduce-motion.toml";

/// What the file holds.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    /// The user turned Reduce motion on.
    reduce: bool,
}

/// Whether Reduce motion is on, from the file in `dir`. A missing file is `Ok(false)`.
///
/// # Errors
/// The file exists and cannot be read or is not valid.
pub fn load(dir: &Path) -> Result<bool, String> {
    let path = dir.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str::<Stored>(&text)
            .map(|s| s.reduce)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Stores the choice in `dir`, creating the folder when needed.
///
/// # Errors
/// The folder or file cannot be written.
pub fn save(dir: &Path, reduce: bool) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(FILE_NAME);
    let text = toml::to_string(&Stored { reduce }).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Applies `reduce` to the skeletons drawn in `ctx` from the next frame on.
pub fn apply(ctx: &egui::Context, reduce: bool) {
    skeleton::set_motion(
        ctx,
        if reduce {
            Motion::Still
        } else {
            Motion::Animated
        },
    );
}

/// Turns Reduce motion to `reduce` in `ctx` and keeps the choice in `dir` (when there is one).
/// The choice applies for this run even when it cannot be kept.
///
/// # Errors
/// The choice could not be stored; the text says why.
pub fn set(ctx: &egui::Context, dir: Option<&Path>, reduce: bool) -> Result<(), String> {
    apply(ctx, reduce);
    dir.map_or(Ok(()), |d| save(d, reduce))
}
