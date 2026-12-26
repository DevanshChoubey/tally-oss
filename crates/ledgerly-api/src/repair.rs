//! The repair of a company file whose stored tables disagree with its event log (round s111). The
//! store does the work and says what it can and cannot repair ([`ledgerly_store::repair`]); this
//! module guards who may do it and chooses where the copy taken first goes.

use std::path::{Path, PathBuf};

use ledgerly_store::VaultSecret;
use ledgerly_store::repair::{self, Finding, Repaired};
use ledgerly_store::verify::VerifyReport;

use crate::error::ApiError;
use crate::facade::Api;
use crate::password::Password;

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
    /// The tables were built again from the log.
    Repaired(Repaired),
}

/// Checks the company file at `path` and, when its log is whole and what is kept beside the log
/// differs from it, builds that again from the log, after a checked copy of the file as it is.
/// `secret` opens an encrypted file. `user` signs in to a company with security control, where only
/// the administrator may repair. The copy goes into `folder`, or the company's backup folder.
///
/// # Errors
/// [`ApiError::Store`] when the file cannot be opened, copied or written; the file is then as it
/// was. [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`] before anything is written.
pub fn repair_company(
    path: &Path,
    secret: Option<VaultSecret<'_>>,
    user: Option<(&str, &Password)>,
    folder: Option<&Path>,
) -> Result<RepairOutcome, ApiError> {
    let store = repair::open(path, secret)?;
    match repair::look(&store)? {
        Finding::Sound(report) => return Ok(RepairOutcome::Sound(report)),
        Finding::Refused { report, reason } => {
            return Ok(RepairOutcome::Refused { report, reason });
        }
        Finding::Repairable(_) => {}
    }
    // The books are read from the log, so they are right although the tables are not.
    let mut api = Api::from_store(store)?;
    if let Some((name, password)) = user {
        api.sign_in(name, password)?;
    }
    api.guard_admin_when_secured("repair the company file")?;
    let folder: PathBuf = match folder {
        Some(folder) => folder.to_path_buf(),
        None => api.backup_folder()?,
    };
    let clock = api.clock();
    let done = repair::repair(api.store_mut(), &folder, clock)?;
    Ok(RepairOutcome::Repaired(done))
}
