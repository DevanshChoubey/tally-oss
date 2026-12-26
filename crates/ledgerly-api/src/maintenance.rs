//! Maintenance on the company file (card W2): verify the audit chain, back up, rebuild check, and
//! the engine-only check of a voucher proposal.
//!
//! Every function here reads the company file or writes a new backup file beside it. None of them
//! posts a voucher. A refused proposal is `Err(ApiError::Engine(..))`. Input this build cannot
//! compute is `Ok(Outcome::Unsupported(..))` (rule A1).

use std::path::{Path, PathBuf};

use ledgerly_core::{Clock, Outcome};
use ledgerly_model::Voucher;
use ledgerly_store::SqliteStore;
use ledgerly_store::backup::{RebuildReport, backup_to, rebuild_projections_and_compare};
use ledgerly_store::check::verify_store;
use ledgerly_store::verify::VerifyReport;

use crate::command::{self, Command};
use crate::error::ApiError;
use crate::facade::Api;

/// The engine's verdict on a voucher proposal. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherCheck {
    /// What posting it would leave short in stock, in sentences; empty when nothing.
    pub warnings: Vec<String>,
    /// Number of audit events that posting the voucher would write. Computed by the engine.
    pub events_that_would_be_written: usize,
}

/// Checks the whole company file at `path` without opening its books: SQLite's own integrity
/// check, the audit chain and its checkpoints, the company record, and the tables kept beside the
/// log ([`ledgerly_store::check`] says what each can and cannot show, and what it costs). A file
/// in a folder that cannot be written is checked too.
///
/// Unlike [`Api::open`] followed by [`Api::verify`], this works on a file whose events cannot be
/// decoded into books: a damaged log is reported as problems in the returned [`VerifyReport`].
///
/// # Errors
/// [`ApiError::Store`] when the file cannot be opened or read.
pub fn verify_file(path: &Path) -> Result<VerifyReport, ApiError> {
    let store = SqliteStore::open_for_reading(path)?;
    Ok(verify_store(&store)?)
}

impl Api {
    /// Checks the whole file of the open company, as [`verify_file`] does.
    ///
    /// A damaged log is not an error: it is a report whose [`VerifyReport::is_ok`] is `false`.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the file cannot be read.
    pub fn verify(&self) -> Result<VerifyReport, ApiError> {
        Ok(verify_store(self.store())?)
    }

    /// Writes a verified, self-contained copy of the open company file into `dir` and returns the
    /// path of the copy. `dir` is created when missing; an existing file is never overwritten.
    ///
    /// The copy's name carries the time of the injected clock in the store. This method uses the
    /// system clock for that name, because the facade does not expose the clock set by
    /// [`Api::set_clock`] to this module. Tests check the directory contents, not the name.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the copy cannot be written or does not verify. Nothing but a
    /// `.partial` file, removed on a best-effort basis, is left behind.
    pub fn backup_to(&self, dir: &Path) -> Result<PathBuf, ApiError> {
        Ok(backup_to(self.store(), dir, Clock::System)?)
    }

    /// Replays the event log and compares the result with the stored projection tables.
    ///
    /// The report is a match only when the stored projections were compared and equal the rebuild
    /// ([`RebuildReport::is_match`]). A file whose projections were never switched on
    /// ([`Api::enable_projections`]) and whose projection tables are empty is reported as
    /// `RebuildOutcome::NotMaintained`, which is not a match and is never reported as a mismatch
    /// with figures. After the switch, empty or altered tables are a mismatch.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or replayed. A voucher this build cannot
    /// project is named in the error (`StoreError::Unsupported`).
    pub fn rebuild_check(&self) -> Result<RebuildReport, ApiError> {
        Ok(rebuild_projections_and_compare(self.store())?)
    }

    /// Switches on maintenance of the projection tables (card C6): builds them from the event log
    /// and, from then on, every commit updates them in the same transaction as its events, so
    /// [`Api::rebuild_check`] reports a match. Returns `true` when this call switched it on and
    /// `false` when it already was. Opening a file never switches it on, so a file written
    /// before this existed stays `NotMaintained` until this is called.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be replayed, when the projection tables already
    /// hold rows that no writer of this build made, or when the file cannot be written.
    pub fn enable_projections(&self) -> Result<bool, ApiError> {
        self.may_save()?;
        Ok(self.store().enable_projections()?)
    }

    /// Checks a voucher proposal against the books with the engine, without posting it.
    ///
    /// The engine runs the same command it would run for a posting and reports how many events
    /// the posting would write. Nothing is committed, and the cache is not changed.
    ///
    /// # Errors
    /// - [`ApiError::Engine`] when the engine refuses the voucher. The message names the reason.
    /// - [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn check_voucher(&self, voucher: Voucher) -> Result<Outcome<VoucherCheck>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(unsupported) => return Ok(Outcome::Unsupported(unsupported)),
        };
        let events = match command::run(
            Command::PostVoucher(voucher),
            books,
            self.lock(),
            Some(self.numbers()),
        )? {
            Outcome::Value(events) => events,
            Outcome::Unsupported(unsupported) => return Ok(Outcome::Unsupported(unsupported)),
        };
        if let Some(reason) = self.stock_refusal(&events)? {
            return Err(ApiError::Engine(ledgerly_engine::EngineError::Invalid {
                field: "stock".to_owned(),
                reason,
            }));
        }
        Ok(Outcome::Value(VoucherCheck {
            warnings: self.stock_warnings(&events)?,
            events_that_would_be_written: events.len(),
        }))
    }
}
