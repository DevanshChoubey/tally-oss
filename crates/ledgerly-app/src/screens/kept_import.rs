//! What the last file or sheet import did, kept while the company is open (round s110).
//!
//! An import runs on the company's worker and goes on when its screen is left, but its result was
//! the screen's own, so the list of rows that were refused was gone. The worker now leaves the
//! result in its [`KeptImports`]; the screen, opened again, shows it, or the count while the
//! import still runs. Every company opened has its own worker, so only that company sees it.

use std::sync::{Arc, Mutex, PoisonError};

use ledgerly_api::{ImportSummary, ImportWatch, SheetImportSummary};

use crate::screens::import::FileImportState;

/// An import that runs, or what it did.
#[derive(Debug, Clone)]
pub enum Kept<T> {
    /// It is running; the watch says how far it has got.
    Running(ImportWatch),
    /// It ended with this.
    Done(T),
}

/// The last import of one kind in a company. Clones share it.
#[derive(Debug)]
pub struct KeptImport<T>(Arc<Mutex<Option<Kept<T>>>>);

impl<T> Clone for KeptImport<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for KeptImport<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }
}

impl<T: Clone> KeptImport<T> {
    /// An import starts; what the last one did is forgotten.
    pub fn start(&self) -> ImportWatch {
        let watch = ImportWatch::default();
        self.put(Kept::Running(watch.clone()));
        watch
    }

    /// The import ended.
    pub fn finish(&self, done: T) {
        self.put(Kept::Done(done));
    }

    /// The last import, if there was one.
    #[must_use]
    pub fn last(&self) -> Option<Kept<T>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn put(&self, kept: Kept<T>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(kept);
    }
}

/// The last imports of a company, by kind ([`crate::worker::ApiWorker::kept`]).
#[derive(Debug, Default)]
pub struct KeptImports {
    /// From an XML file.
    pub file: KeptImport<FileImportState>,
    /// From a spreadsheet, or why it did not run.
    pub sheet: KeptImport<Result<SheetImportSummary, String>>,
    /// From the other program running, or a file it exported, by either path.
    pub pull: KeptImport<ImportSummary>,
}

/// "Importing: 120 of 350", once the file has been read.
#[must_use]
pub(crate) fn progress_line(watch: &ImportWatch) -> Option<String> {
    let (done, total) = watch.counts();
    (total > 0).then(|| {
        crate::i18n::tf(
            "import.progress",
            &[("done", &done.to_string()), ("total", &total.to_string())],
        )
    })
}

/// The key of the button that brings the look-alikes in, on both import screens.
pub(crate) const BRING_IN_KEY: &str = "Alt+B";

/// Whether [`BRING_IN_KEY`] was pressed; the press is taken.
pub(crate) fn bring_in_pressed(ui: &egui::Ui) -> bool {
    ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::B))
}

/// Under a list of vouchers left out as look-alikes: what that means, and the button that brings
/// them in; `true` when it was pressed.
pub(crate) fn draw_bring_in(ui: &mut egui::Ui) -> bool {
    let why = crate::i18n::t("import.repeats_why");
    ui.add_space(4.0);
    crate::ui::para(
        ui,
        &why,
        crate::theme::TEXT_META,
        crate::ui::tokens(ui).text_2,
    );
    ui.add_space(6.0);
    let words = crate::i18n::t("import.bring_in");
    let kind = crate::ui::button::ButtonKind::Secondary;
    crate::ui::button::button_icon(ui, None, &words, Some(BRING_IN_KEY), kind).clicked()
}

#[cfg(test)]
mod tests {
    use super::{Kept, KeptImport};

    // derived: a clone is the same record, so what the worker leaves the screen finds, and a new
    // import replaces the last one.
    #[test]
    fn a_result_is_found_by_every_holder_until_the_next_import() {
        let kept: KeptImport<u32> = KeptImport::default();
        let on_the_worker = kept.clone();
        let _watch = kept.start();
        assert!(matches!(kept.last(), Some(Kept::Running(_))));
        on_the_worker.finish(7);
        assert!(matches!(kept.last(), Some(Kept::Done(7))));
        let _next = kept.start();
        assert!(matches!(kept.last(), Some(Kept::Running(_))));
    }
}
