//! Encrypting a company file (S23, gap report blocker 6): the vault equivalent with a recovery
//! key. The store does the cryptography (`ledgerly_store` module `vault`); this module guards who
//! may do it and reopens the books.
//!
//! The product documents that the vault password is set by the company's owner and "cannot be
//! recovered" (<https://help.tallysolutions.com/data-security-faq/>, read 2026-11-27). Here the
//! administrator (or, with security control off, whoever opened the company) encrypts the file;
//! a recovery key, shown once, opens it and sets a new password (DELIBERATE in PARITY-GAPS).

use std::path::{Path, PathBuf};

use ledgerly_store::check::verify_store;
use ledgerly_store::verify::VerifyReport;
use ledgerly_store::{RecoveryKey, SqliteStore, VaultSecret};

use crate::error::ApiError;
use crate::facade::Api;

/// Opens an encrypted company file with its password or recovery key. The books are decrypted
/// into memory only.
///
/// # Errors
/// [`ApiError::Store`] wrapping `StoreError::VaultRefused` for a wrong password or key or a
/// damaged file, and the errors of [`Api::open`].
pub fn open_vault(path: &Path, secret: VaultSecret<'_>) -> Result<Api, ApiError> {
    Api::from_store(SqliteStore::open_vault(path, secret)?)
}

/// Checks the whole of an encrypted company file, as [`crate::verify_file`] does for a
/// plain one.
///
/// # Errors
/// As [`open_vault`].
pub fn verify_vault_file(path: &Path, secret: VaultSecret<'_>) -> Result<VerifyReport, ApiError> {
    let store = SqliteStore::open_vault(path, secret)?;
    Ok(verify_store(&store)?)
}

impl Api {
    /// Whether the open company file is encrypted.
    #[must_use]
    pub fn is_encrypted(&self) -> bool {
        self.store().is_vault()
    }

    /// Refuses unless the signed-in user may encrypt the company file with `password` (the
    /// administrator; anyone when security control is off), the password is not empty and the
    /// file is not encrypted yet.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] or [`ApiError::SignInRequired`]; [`ApiError::Security`] for an
    /// empty password or a file that is already encrypted.
    pub fn may_encrypt(&self, password: &str) -> Result<(), ApiError> {
        self.guard_kept_here("encrypt the company file")?;
        self.may_save()?;
        self.guard_admin_when_secured("encrypt the company file")?;
        if password.is_empty() {
            return Err(ApiError::Security("enter a vault password".to_owned()));
        }
        if self.is_encrypted() {
            return Err(ApiError::Security(
                "this company file is already encrypted".to_owned(),
            ));
        }
        Ok(())
    }

    /// Encrypts the open company file in place with `password`; the company stays open.
    /// Returns the recovery key, which is shown to the user once and never stored.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] or [`ApiError::SignInRequired`] when security control is on
    /// and the signed-in user is not the administrator (nothing changes then);
    /// [`ApiError::Store`] when the file cannot be encrypted; the plain file then stays as it
    /// was and open.
    pub fn encrypt_company(&mut self, password: &str) -> Result<RecoveryKey, ApiError> {
        self.may_encrypt(password)?;
        Ok(self.store_mut().convert_to_vault(password)?)
    }

    /// Where the books of this company still lie readable by anyone, after or before the file is
    /// encrypted: the backups in its backup folder that were taken unencrypted, and the folder of
    /// raw replies an import from the other program left beside the file. They are named, never
    /// deleted here: a backup may be the only way back.
    ///
    /// # Errors
    /// As [`Api::backups`].
    pub fn plain_copies(&self) -> Result<Vec<PathBuf>, ApiError> {
        let mut found: Vec<PathBuf> = self
            .backups()?
            .into_iter()
            .map(|b| b.path)
            // One that cannot be read now is named too: it is not known to be encrypted.
            .filter(|path| !matches!(crate::is_encrypted_backup(path), Ok(true)))
            .collect();
        let replies = self.tally_capture_folder();
        if replies.is_dir() {
            found.push(replies);
        }
        Ok(found)
    }

    /// Sets a new vault password; the recovery key keeps working.
    ///
    /// # Errors
    /// As for [`Api::encrypt_company`]'s guard; [`ApiError::Store`] when the file is not
    /// encrypted or cannot be written.
    pub fn change_vault_password(&self, password: &str) -> Result<(), ApiError> {
        self.guard_kept_here("change the vault password")?;
        self.may_save()?;
        self.guard_admin_when_secured("change the vault password")?;
        Ok(self.store().change_vault_password(password)?)
    }
}
