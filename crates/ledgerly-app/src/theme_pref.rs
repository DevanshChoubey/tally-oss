//! The theme this person chose (UX review F-42): light, dark, high contrast, or the system's.
//! Kept in the user's config folder, outside every company file: `<config>/ledgerly/theme.toml`.
//! Light unless the file says otherwise; a missing file is light, and a file that cannot be read
//! is reported.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeKind;

/// The file name inside `<config>/ledgerly/`.
const FILE_NAME: &str = "theme.toml";

/// What the theme menu offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    /// Always light.
    #[default]
    Light,
    /// Always dark.
    Dark,
    /// Always high contrast.
    HighContrast,
    /// Light or dark, as the system is.
    System,
}

impl ThemeChoice {
    /// Every choice, in the menu's order.
    pub const ALL: [Self; 4] = [Self::Light, Self::Dark, Self::HighContrast, Self::System];

    /// The theme drawn when the system is dark (`Some(true)`), light, or does not say.
    #[must_use]
    pub fn drawn(self, system_dark: Option<bool>) -> ThemeKind {
        match self {
            Self::Dark => ThemeKind::Dark,
            Self::HighContrast => ThemeKind::HighContrast,
            Self::System if system_dark == Some(true) => ThemeKind::Dark,
            Self::Light | Self::System => ThemeKind::Light,
        }
    }
}

impl From<ThemeKind> for ThemeChoice {
    fn from(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Light => Self::Light,
            ThemeKind::Dark => Self::Dark,
            ThemeKind::HighContrast => Self::HighContrast,
        }
    }
}

/// What the file holds.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    theme: ThemeChoice,
}

/// The choice kept in `dir`. A missing file is light.
///
/// # Errors
/// The file exists and cannot be read or is not valid.
pub fn load(dir: &Path) -> Result<ThemeChoice, String> {
    let path = dir.join(FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str::<Stored>(&text)
            .map(|s| s.theme)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ThemeChoice::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Keeps `theme` in `dir`, creating the folder when needed.
///
/// # Errors
/// The folder or file cannot be written.
pub fn save(dir: &Path, theme: ThemeChoice) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(FILE_NAME);
    let text = toml::to_string(&Stored { theme }).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}
