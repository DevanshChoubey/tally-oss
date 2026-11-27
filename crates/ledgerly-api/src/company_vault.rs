//! Encrypting a company file (S23, gap report blocker 6): the vault equivalent with a recovery
//! key. The store does the cryptography (`ledgerly_store` module `vault`); this module guards who
//! may do it and reopens the books.
//!
//! The product documents that the vault password is set by the company's owner and "cannot be
//! recovered" (<https://help.tallysolutions.com/data-security-faq/>, read 2026-11-27). Here the
//! administrator (or, with security control off, whoever opened the company) encrypts the file;
//! a recovery key, shown once, opens it and sets a new password (DELIBERATE in PARITY-GAPS).

use std::path::Path;

use ledgerly_store::verify::{VerifyReport, verify_chain};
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

/// Verifies the audit chain of an encrypted company file, as [`crate::verify_file`] does for a
/// plain one.
///
/// # Errors
/// As [`open_vault`].
pub fn verify_vault_file(path: &Path, secret: VaultSecret<'_>) -> Result<VerifyReport, ApiError> {
    let store = SqliteStore::open_vault(path, secret)?;
    Ok(verify_chain(&store)?)
}

impl Api {
    /// Whether the open company file is encrypted.
    #[must_use]
    pub fn is_encrypted(&self) -> bool {
        self.store().is_vault()
    }

    /// Refuses unless the signed-in user may encrypt the company file (the administrator; anyone
    /// when security control is off). Screens check this before asking for a password, since
    /// [`Api::encrypt_company`] consumes the company.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] or [`ApiError::SignInRequired`].
    pub fn may_encrypt(&self) -> Result<(), ApiError> {
        self.guard_admin_when_secured("encrypt the company file")
    }

    /// Encrypts the open company file in place with `password` and returns the company, still
    /// open, with the recovery key. The key is shown to the user once and never stored.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] or [`ApiError::SignInRequired`] when security control is on
    /// and the signed-in user is not the administrator (nothing changes then);
    /// [`ApiError::Store`] when the file cannot be encrypted. After a store error the company is
    /// closed and must be opened again; the plain file is left as it was unless the encrypted
    /// file was already written in its place.
    pub fn encrypt_company(self, password: &str) -> Result<(Api, RecoveryKey), ApiError> {
        self.may_encrypt()?;
        self.replace_store(|store| store.convert_to_vault(password))
    }

    /// Sets a new vault password; the recovery key keeps working.
    ///
    /// # Errors
    /// As for [`Api::encrypt_company`]'s guard; [`ApiError::Store`] when the file is not
    /// encrypted or cannot be written.
    pub fn change_vault_password(&self, password: &str) -> Result<(), ApiError> {
        self.guard_admin_when_secured("change the vault password")?;
        Ok(self.store().change_vault_password(password)?)
    }
}
