//! The repair of a company file whose stored tables disagree with its event log (round s111). The
//! store does the work and says what it can and cannot repair ([`ledgerly_store::repair`]); this
//! module guards who may do it, puts the differences in words, shows them before anything is
//! changed, and chooses where the copy taken first goes.

use std::path::{Path, PathBuf};

use ledgerly_core::Outcome;
use ledgerly_store::differences::Difference;
use ledgerly_store::repair::{self, Finding, Listed, Plan, Repaired};
use ledgerly_store::verify::VerifyReport;
use ledgerly_store::{SqliteStore, StoreError, VaultSecret};

use crate::error::ApiError;
use crate::facade::Api;
use crate::password::Password;

/// What to repair and how.
#[derive(Debug, Clone, Copy)]
pub struct RepairRequest<'a> {
    /// The company file.
    pub path: &'a Path,
    /// Opens an encrypted file.
    pub secret: Option<VaultSecret<'a>>,
    /// Signs in to a company with security control, where only the administrator may repair.
    pub user: Option<(&'a str, &'a Password)>,
    /// Where the copy goes; the company's backup folder when it is `None`.
    pub folder: Option<&'a Path>,
    /// The person has looked at the differences and says that the log is right. Without it a file
    /// whose tables may be newer than its log is not changed.
    pub trust_log: bool,
}

impl<'a> RepairRequest<'a> {
    /// The repair of the plain file at `path`, with nothing else chosen.
    #[must_use]
    pub const fn of(path: &'a Path) -> Self {
        RepairRequest {
            path,
            secret: None,
            user: None,
            folder: None,
            trust_log: false,
        }
    }
}

/// What [`repair_company`] did.
#[derive(Debug)]
pub enum RepairOutcome {
    /// The file passes its check: nothing was changed and no copy was taken.
    Sound(VerifyReport),
    /// The file cannot be repaired from its log: nothing was changed and no copy was taken.
    Refused {
        /// Everything found.
        report: VerifyReport,
        /// Why, in a sentence.
        reason: String,
    },
    /// The tables may be newer than the log, and [`RepairRequest::trust_log`] is not set: nothing
    /// was changed and no copy was taken.
    ChoiceNeeded {
        /// Everything found.
        report: VerifyReport,
        /// Those of the differences where the table may be the newer one.
        maybe_newer: Vec<Listed>,
    },
    /// The tables were built again from the log.
    Repaired(Box<Repaired>),
}

/// Checks the company file and, when its log is whole and what is kept beside the log differs from
/// it, builds that again from the log, after a checked copy of the file as it is. One entry is added
/// to the log that says so.
///
/// `show` is given every difference before anything is changed, also when the repair is then
/// refused or needs a choice. In a company with security control it is called only for its
/// administrator.
///
/// # Errors
/// [`ApiError::Store`] when the file cannot be opened, copied or written, or changed meanwhile; the
/// file is then as it was. [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`] before
/// anything is shown or written.
pub fn repair_company(
    request: &RepairRequest<'_>,
    show: &mut dyn FnMut(&[Listed]),
) -> Result<RepairOutcome, ApiError> {
    let store = repair::open(request.path, request.secret)?;
    let (report, differences) = match repair::look(&store)? {
        Finding::Sound(report) => return Ok(RepairOutcome::Sound(report)),
        Finding::Refused {
            report,
            reason,
            differences,
        } => {
            // The refusal stands whoever asks; what the rows hold is only for who may see it.
            if !differences.is_empty()
                && let Ok(api) = administrator(store, request)
                && let Ok(listed) = in_words(&api, &differences)
            {
                show(&listed);
            }
            return Ok(RepairOutcome::Refused { report, reason });
        }
        Finding::Repairable {
            report,
            differences,
        } => (report, differences),
    };
    let mut api = administrator(store, request)?;
    let listed = in_words(&api, &differences)?;
    show(&listed);
    if repair::needs_choice(&differences) && !request.trust_log {
        let maybe_newer = differences
            .iter()
            .zip(listed)
            .filter(|(d, _)| d.may_be_newer())
            .map(|(_, words)| words)
            .collect();
        return Ok(RepairOutcome::ChoiceNeeded {
            report,
            maybe_newer,
        });
    }
    let folder: PathBuf = match request.folder {
        Some(folder) => folder.to_path_buf(),
        None => api.backup_folder()?,
    };
    let plan = Plan {
        dir: &folder,
        clock: api.clock(),
        by: api.actor().clone(),
        app_version: env!("CARGO_PKG_VERSION"),
        shown: &differences,
        listed: &listed,
        trust_log: request.trust_log,
    };
    let done = repair::repair(api.store_mut(), &plan)?;
    Ok(RepairOutcome::Repaired(Box::new(done)))
}

/// The company opened by somebody who may repair it. The books are read from the log, so they are
/// right although the tables are not.
fn administrator(store: SqliteStore, request: &RepairRequest<'_>) -> Result<Api, ApiError> {
    let mut api = Api::from_store(store)?;
    if let Some((name, password)) = request.user {
        api.sign_in(name, password)?;
    }
    api.guard_admin_when_secured("repair the company file")?;
    Ok(api)
}

fn in_words(api: &Api, differences: &[Difference]) -> Result<Vec<Listed>, ApiError> {
    match api.cached_books()? {
        Outcome::Value(books) => Ok(crate::repair_words::listed(books, differences)),
        Outcome::Unsupported(u) => {
            Err(StoreError::Damaged(format!("{}: {}", u.what, u.reason)).into())
        }
    }
}
