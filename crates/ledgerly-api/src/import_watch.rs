//! How far a file or sheet import has got (round s110), for a screen to show while it runs.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Api;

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
