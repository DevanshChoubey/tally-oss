//! Round s110: words people type in Ctrl+K find the screen that does the job.
//!
//! provenance: derived. An item's GST rate is set in its master, and the spreadsheet import reads
//! Excel files; the desktop test typed both words and found neither.
use ledgerly_app::palette::{PaletteTarget, rank};
use ledgerly_app::shell::navigate::{MASTERS_KEY, SHEET_IMPORT_KEY, screen_entries};

#[test]
fn gst_rate_finds_the_masters_and_excel_the_spreadsheet_import() {
    let entries = screen_entries(None);
    for (typed, key) in [("gst rate", MASTERS_KEY), ("excel", SHEET_IMPORT_KEY)] {
        let first = rank(typed, &entries, &[])
            .first()
            .and_then(|i| entries.get(*i))
            .map(|e| e.target.clone());
        assert_eq!(
            first,
            Some(PaletteTarget::Report(key.to_owned())),
            "{typed}"
        );
    }
}
