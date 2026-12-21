//! How far a file or sheet import has got (round s110), for a screen to show while it runs.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Api, ApiError};

/// The objects an import has gone through, out of all it has: read by the screen while the import
/// runs on another thread. Clones share the counts.
#[derive(Debug, Clone, Default)]
pub struct ImportWatch(Arc<Counts>);

#[derive(Debug, Default)]
struct Counts {
    done: AtomicUsize,
    total: AtomicUsize,
}

impl ImportWatch {
    /// The objects gone through and all of them; the second is 0 until the file has been read.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        (
            self.0.done.load(Ordering::Relaxed),
            self.0.total.load(Ordering::Relaxed),
        )
    }
}

impl Api {
    /// Keeps `watch` up to date during the file and sheet imports that follow; `None` stops it.
    pub fn set_import_watch(&mut self, watch: Option<ImportWatch>) {
        self.import_watch = watch;
    }

    /// An import is about to go through `total` objects.
    pub(crate) fn import_begins(&self, total: usize) {
        if let Some(w) = &self.import_watch {
            w.0.done.store(0, Ordering::Relaxed);
            w.0.total.store(total, Ordering::Relaxed);
        }
    }

    /// One more object was gone through.
    pub(crate) fn import_steps(&self) {
        if let Some(w) = &self.import_watch {
            w.0.done.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Whether `e` refuses the one object an import was saving, so that it is listed and the rest go in
/// (round s110). Any other error is of the company file, the session or the file read: it would meet
/// the next object too, and ends the import ([`stopped`]).
pub(crate) fn refuses_one(e: &ApiError) -> bool {
    matches!(
        e,
        ApiError::Engine(_)
            | ApiError::DeletedLedger { .. }
            | ApiError::CreditLimit(_)
            | ApiError::StockBelowZero(_)
            | ApiError::AccessDenied(_)
            | ApiError::Gst(_)
            | ApiError::Tds(_)
            | ApiError::Payroll(_)
            | ApiError::BadSetting { .. }
    )
}

/// `why`, which ended an import of `total` objects, with what was `saved` before it. With nothing
/// saved the error stands alone, as nothing was imported.
pub(crate) fn stopped(why: ApiError, saved: usize, total: usize, again: &'static str) -> ApiError {
    if saved == 0 {
        return why;
    }
    ApiError::ImportStopped {
        saved,
        total,
        why: Box::new(why),
        again,
    }
}

#[cfg(test)]
mod tests {
    use super::stopped;
    use crate::ApiError;

    // derived: 3 changes saved out of 10 objects are said, with what stopped the import; with
    // nothing saved the reason stands alone.
    #[test]
    fn a_stopped_import_says_what_it_saved() {
        let why = || ApiError::Shared("the disk is full".to_owned());
        let text = stopped(why(), 3, 10, "Import it again.").to_string();
        assert!(text.contains("the disk is full"), "{text}");
        assert!(text.contains("3 change(s)"), "{text}");
        assert!(text.contains("10 object(s)"), "{text}");
        assert!(text.ends_with("Import it again."), "{text}");
        let alone = stopped(why(), 0, 10, "Import it again.").to_string();
        assert_eq!(alone, "the disk is full");
    }
}
