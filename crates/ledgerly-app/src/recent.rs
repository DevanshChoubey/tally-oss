//! The companies this person opened lately, kept in a small file in the user's config folder,
//! outside every company file: `<config>/ledgerly/recent-companies.toml`.
//!
//! The list is a convenience for the Start screen. It holds a company's file path and the few
//! words the Start screen shows about it (name, kind and state, financial year, the day it was
//! opened). It never holds a figure. A list that cannot be read is reported, and the Start screen
//! then shows no list; it never guesses one.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The most companies the list keeps. The oldest one drops off.
pub const MAX_RECENT: usize = 10;

/// The file name inside `<config>/ledgerly/`.
const FILE_NAME: &str = "recent-companies.toml";

/// Why the list could not be read or written.
#[derive(Debug, Error)]
pub enum RecentError {
    /// The file or its folder could not be read or written.
    #[error("the recent companies list could not be read or written at {path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What the system said.
        source: std::io::Error,
    },
    /// The file is not a valid list.
    #[error("the recent companies list at {path} is not valid: {reason}")]
    Invalid {
        /// The file.
        path: PathBuf,
        /// What the parser said.
        reason: String,
    },
}

/// One company on the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentCompany {
    /// Where its file is.
    pub path: PathBuf,
    /// The company's name.
    pub name: String,
    /// The line under the name, for example "Partnership firm · Maharashtra".
    pub detail: String,
    /// The financial year, for example "2026-27".
    pub financial_year: String,
    /// The day it was last opened, as text, for example "21 Nov 2026".
    pub last_opened: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    company: Vec<RecentCompany>,
}

/// The folder the list lives in for the real app: `$XDG_CONFIG_HOME/ledgerly`, else
/// `$HOME/.config/ledgerly` (`%APPDATA%\ledgerly` on Windows, `~/Library/Application Support/ledgerly`
/// on macOS). `None` when no absolute location is known; the app then keeps no list.
#[must_use]
pub fn default_dir() -> Option<PathBuf> {
    let absolute = |v: std::ffi::OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").and_then(absolute)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .and_then(absolute)
            .map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .and_then(absolute)
            .or_else(|| {
                std::env::var_os("HOME")
                    .and_then(absolute)
                    .map(|h| h.join(".config"))
            })
    };
    base.map(|b| b.join("ledgerly"))
}

/// Reads the list in `dir`, newest first. A folder with no list file is an empty list.
///
/// # Errors
/// [`RecentError`] when the file exists and cannot be read or is not a valid list.
pub fn load(dir: &Path) -> Result<Vec<RecentCompany>, RecentError> {
    let path = dir.join(FILE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(RecentError::Io { path, source }),
    };
    let stored: Stored = toml::from_str(&text).map_err(|e| RecentError::Invalid {
        path: path.clone(),
        reason: e.to_string(),
    })?;
    Ok(stored.company)
}

/// Puts `entry` at the top of the list in `dir` (replacing an older line for the same file) and
/// keeps at most [`MAX_RECENT`]. Creates the folder when it is missing.
///
/// # Errors
/// [`RecentError`] when the existing list is not valid or the file cannot be written.
pub fn record(dir: &Path, entry: RecentCompany) -> Result<(), RecentError> {
    let mut list = load(dir)?;
    list.retain(|c| c.path != entry.path);
    list.insert(0, entry);
    list.truncate(MAX_RECENT);
    let path = dir.join(FILE_NAME);
    let text = toml::to_string(&Stored { company: list }).map_err(|e| RecentError::Invalid {
        path: path.clone(),
        reason: e.to_string(),
    })?;
    std::fs::create_dir_all(dir).map_err(|source| RecentError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    std::fs::write(&path, text).map_err(|source| RecentError::Io { path, source })
}

/// What the list says about the company open in `api` at `path`, opened on `today`. `None` when
/// the books are not readable, so nothing half-known is listed.
#[must_use]
pub fn describe(
    api: &ledgerly_api::Api,
    path: &Path,
    today: ledgerly_core::Date,
) -> Option<RecentCompany> {
    use ledgerly_core::Outcome;
    let Ok(Outcome::Value(books)) = api.books() else {
        return None;
    };
    Some(RecentCompany {
        last_opened: crate::ui::format::date(today),
        ..of_company(path, &books.company)
    })
}

/// The list line for `company` at `path`, not yet opened here.
fn of_company(path: &Path, company: &ledgerly_model::Company) -> RecentCompany {
    use ledgerly_core::FinancialYear;
    use ledgerly_model::EntityKind;
    let kind = match company.entity_kind {
        EntityKind::Company => "Company",
        EntityKind::Llp => "Limited liability partnership",
        EntityKind::Partnership => "Partnership firm",
        EntityKind::Proprietorship => "Sole proprietorship",
        EntityKind::Other => "Trust, society or other",
    };
    RecentCompany {
        path: path.to_path_buf(),
        name: company.name.clone(),
        detail: format!("{kind} · {}", company.state.name()),
        financial_year: FinancialYear {
            start: company.fy_start,
        }
        .label(),
        last_opened: crate::i18n::lit("Not opened yet"),
    }
}

/// The data folder new companies are saved in: `~/Documents/Ledgerly`.
#[must_use]
pub fn data_folder() -> Option<PathBuf> {
    crate::paths::home().map(|home| home.join("Documents").join("Ledgerly"))
}

/// The company switch's list (F3, mock `start.switch`): every company file (`*.ledgerly`) in
/// `folder` and every entry of `recent`, a file listed once, A to Z by name without regard to
/// case. A recent entry keeps what it recorded; a file only in the folder is read without being
/// changed. An encrypted file cannot be read without its password, so it shows its file name;
/// a file that is not a company file says so. A folder that cannot be read adds nothing.
///
/// The product's company selection lists the companies in its data folder
/// (<https://help.tallysolutions.com/tally-prime/set-up-tally-prime/set-up-tallyprime-auto-login-language-multiple-addresses/>,
/// read 2026-11-28).
#[must_use]
pub fn switch_list(folder: Option<&Path>, recent: Vec<RecentCompany>) -> Vec<RecentCompany> {
    let same = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let known: Vec<PathBuf> = recent.iter().map(|c| same(&c.path)).collect();
    let mut list = recent;
    let files = folder
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "ledgerly"));
    for path in files {
        if known.contains(&same(&path)) {
            continue;
        }
        list.push(of_file(&path));
    }
    list.sort_by_cached_key(|c| c.name.to_lowercase());
    tell_apart(&mut list);
    list
}

/// Adds the file name to the line of every company whose name another line has too (a restored
/// backup beside the company it came from), and the folder when the file names are the same as
/// well. A name only one line has is left as it is.
pub fn tell_apart(list: &mut [RecentCompany]) {
    let name = |c: &RecentCompany| c.name.to_lowercase();
    let file = |c: &RecentCompany| {
        c.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let keys: Vec<(String, String)> = list.iter().map(|c| (name(c), file(c))).collect();
    let mut names = std::collections::BTreeMap::new();
    let mut files = std::collections::BTreeMap::new();
    for key in &keys {
        *names.entry(key.0.as_str()).or_insert(0_usize) += 1;
        *files.entry(key).or_insert(0_usize) += 1;
    }
    for (company, key) in list.iter_mut().zip(&keys) {
        if names.get(key.0.as_str()).is_some_and(|n| *n > 1) {
            let shown = if files.get(key).is_some_and(|n| *n > 1) {
                company.path.display().to_string()
            } else {
                key.1.clone()
            };
            company.detail = format!("{shown} · {}", company.detail);
        }
    }
}

/// One group company file in the data folder, as the company list shows it beside the companies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupListing {
    /// The group file (`*.ledgerly-group`).
    pub path: PathBuf,
    /// The group's name; the file name when the file cannot be read.
    pub name: String,
    /// The line under the name: the members, or why the file cannot be read.
    pub detail: String,
    /// Whether the file was read as a group, so it can be opened and altered.
    pub readable: bool,
}

/// The group companies in `folder` (every `*.ledgerly-group` file), A to Z by name without regard
/// to case. A file that cannot be read is listed with its file name and the reason, so it can be
/// deleted. A folder that cannot be read lists none.
#[must_use]
pub fn group_list(folder: Option<&Path>) -> Vec<GroupListing> {
    let files = folder
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|e| e == ledgerly_api::GROUP_FILE_EXTENSION)
        });
    let mut list: Vec<GroupListing> = files.map(|path| group_line(&path)).collect();
    list.sort_by_cached_key(|g| g.name.to_lowercase());
    list
}

/// The list line for one group file.
fn group_line(path: &Path) -> GroupListing {
    match ledgerly_api::GroupCompany::load(path) {
        Ok(group) => {
            let names: Vec<&str> = group.members.iter().map(|m| m.name.as_str()).collect();
            GroupListing {
                path: path.to_path_buf(),
                name: group.name.clone(),
                detail: format!(
                    "{} · {}",
                    crate::i18n::lit("Group company"),
                    names.join(", ")
                ),
                readable: true,
            }
        }
        Err(_) => GroupListing {
            path: path.to_path_buf(),
            name: path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
            detail: crate::i18n::lit("This file could not be read as a group company."),
            readable: false,
        },
    }
}

/// The list line for a company file nobody opened here yet.
fn of_file(path: &Path) -> RecentCompany {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let unnamed = |detail: String| RecentCompany {
        path: path.to_path_buf(),
        name: stem.clone(),
        detail,
        financial_year: String::new(),
        last_opened: crate::i18n::lit("Not opened yet"),
    };
    match ledgerly_api::peek_company(path) {
        Ok(company) => of_company(path, &company),
        Err(ledgerly_api::StoreError::Encrypted(_)) => unnamed(crate::i18n::lit(
            "Encrypted: the name shows once it is unlocked",
        )),
        Err(_) => unnamed(crate::i18n::lit(
            "This file could not be read as a company.",
        )),
    }
}

/// Opens the company file at `path` ([`crate::open_company::open_company_noted`]) and, when the
/// list folder is known, records it there. A list that cannot be written does not stop the
/// company opening.
///
/// # Errors
/// The text to show when the file cannot be opened.
pub fn open_and_record(path: &Path, dir: Option<&Path>) -> Result<ledgerly_api::Api, String> {
    // Upgrades a file made by an older build (after a backup) and takes a due scheduled backup;
    // the home screen shows what happened (`crate::open_company`).
    let api = crate::open_company::open_company_noted(path)?;
    let _named = note_opened(&api, path, dir);
    Ok(api)
}

/// What [`open_and_name`] answers: the open company and its name as read from the file, or the
/// text to show when it could not be opened.
pub type Opened = Result<(ledgerly_api::Api, Option<crate::Opening>), String>;

/// Opens the company file at `path` as [`open_and_record`] does, and also returns the company
/// as the company chip names it while its books are read: the name and financial year read
/// from the file just opened (never from the list, which may be older), or `None` when the
/// file's company could not be described. Runs on the file job's thread, so reading the name
/// does not hold up the window.
///
/// # Errors
/// The text to show when the file cannot be opened.
pub fn open_and_name(path: &Path, dir: Option<&Path>) -> Opened {
    let api = crate::open_company::open_company_noted(path)?;
    let entry = describe(&api, path, crate::shell::navigate::today());
    let named = entry.as_ref().map(opening_of);
    if let (Some(dir), Some(entry)) = (dir, entry) {
        // The list is a convenience; a failed write must not stop the company opening.
        let _unrecorded = record(dir, entry);
    }
    Ok((api, named))
}

/// The company at `path`, open in `api`, as the company chip names it while its books are read
/// (read from the file), or `None` when it could not be described. It reads the books, so call
/// it off the window's thread.
#[must_use]
pub fn opening_from_file(api: &ledgerly_api::Api, path: &Path) -> Option<crate::Opening> {
    describe(api, path, crate::shell::navigate::today())
        .as_ref()
        .map(opening_of)
}

/// The company chip's words for a company described from its file.
fn opening_of(entry: &RecentCompany) -> crate::Opening {
    crate::Opening::Named {
        name: entry.name.clone(),
        year: entry.financial_year.clone(),
    }
}

/// Records the open company in the list in `dir`, if there is one. Returns the company as the
/// chip names it while its books are read (read from the file), or `None` with no list or when
/// it could not be described.
pub fn note_opened(
    api: &ledgerly_api::Api,
    path: &Path,
    dir: Option<&Path>,
) -> Option<crate::Opening> {
    let dir = dir?;
    let entry = describe(api, path, crate::shell::navigate::today())?;
    let named = opening_of(&entry);
    // The list is a convenience; a failed write must not stop the company opening.
    let _unrecorded = record(dir, entry);
    Some(named)
}
