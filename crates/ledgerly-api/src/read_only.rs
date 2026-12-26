//! A company open for reading only, because its file or its folder cannot be written (round s111).
//!
//! The store refuses every write to such a file on its own. What is here says so before any work is
//! done, in words the caller may set in the language on the screen, and lets a screen show it.

use crate::error::ApiError;
use crate::facade::Api;

/// Why nothing is saved, in English.
pub(crate) const READ_ONLY: &str = "the file or its folder is read-only, so nothing was saved: this \
     company is open for reading only. Copy the file to a folder you can write to, or make it \
     writable, and open it again";

impl Api {
    /// Whether the company is open for reading only. A copy of a company another computer keeps is
    /// not: that computer saves.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only.is_some() && !self.is_shared_copy()
    }

    /// Sets the words a refused change is answered with. Does nothing for a company that can be
    /// saved.
    pub fn say_read_only(&mut self, words: &str) {
        if let Some(said) = &mut self.read_only {
            words.clone_into(said);
        }
    }

    /// Refuses a change of a company open for reading only.
    ///
    /// # Errors
    /// [`ApiError::ReadOnly`].
    pub fn may_save(&self) -> Result<(), ApiError> {
        match &self.read_only {
            Some(why) if !self.is_shared_copy() => Err(ApiError::ReadOnly(why.clone())),
            Some(_) | None => Ok(()),
        }
    }
}
