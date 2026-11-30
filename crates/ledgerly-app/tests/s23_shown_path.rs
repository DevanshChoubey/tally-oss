//! S23: no committed capture shows a local path. Notes name files with `shown_path`, the capture
//! tool names its own folders `~/Documents/Ledgerly`, and every frame's painted text is checked
//! for `/media/` and `/home/` before it is photographed.

use std::path::{Path, PathBuf};

use ledgerly_app::ui::capture::{
    CAPTURE_DOCUMENTS, CAPTURE_SHOWN_FOLDER, painted_text, show_capture_paths,
};
use ledgerly_app::ui::shown_path::{first_local_path, show_paths_under, shown_path, typed_path};

/// A capture folder like the one `capture.sh` uses (`$TMPDIR/app-snapshots`; on the machine the
/// captures are taken on, that is under `/media/`).
fn capture_out() -> PathBuf {
    std::env::temp_dir()
        .join("s23-shown-path")
        .join("app-snapshots")
}

/// The folders named with `show_paths_under` are one table for the whole test process: each test
/// here that names or reads them holds this lock, from no names, so tests run in parallel by
/// `cargo test` cannot read each other's.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ledgerly_app::ui::shown_path::clear_shown_paths();
    guard
}

#[test]
fn a_saved_pdf_in_the_capture_folder_shows_the_neutral_folder() {
    let _one = one_at_a_time();
    show_capture_paths(&capture_out());
    let saved = capture_out()
        .join(CAPTURE_DOCUMENTS)
        .join("Profit and loss.pdf");
    // provenance: derived: the capture's documents folder is shown as the mock names the
    // user's documents (`~/Documents/...`, design/mock-v2/index.html).
    assert_eq!(shown_path(&saved), "~/Documents/Profit and loss.pdf");
}

#[test]
fn every_capture_flow_path_shows_no_local_folder() {
    let _one = one_at_a_time();
    show_capture_paths(&capture_out());
    // The names ui_snapshots' ScriptedFile and SaveTarget write, and the folders the engine
    // writes into under the capture folder (backups, raw XML).
    let paths = [
        capture_out()
            .join(CAPTURE_DOCUMENTS)
            .join("Profit and loss.pdf"),
        capture_out()
            .join(CAPTURE_DOCUMENTS)
            .join("no-such-folder")
            .join("Profit and loss.pdf"),
        capture_out()
            .join(CAPTURE_DOCUMENTS)
            .join("bank-reconciliation-statement.csv"),
        capture_out()
            .join(CAPTURE_DOCUMENTS)
            .join("saptagiri-nov-2026-cut.mt940"),
        capture_out()
            .join(CAPTURE_DOCUMENTS)
            .join("irn-response-SI-0412.json"),
        capture_out()
            .join("Backups")
            .join("godavari-backup.ledgerly"),
        capture_out().join("raw-xml"),
    ];
    let shown: Vec<String> = paths.iter().map(|p| shown_path(p)).collect();
    assert_eq!(
        first_local_path(shown.iter().map(String::as_str)),
        None,
        "shown: {shown:?}"
    );
    for text in &shown {
        assert!(text.starts_with(CAPTURE_SHOWN_FOLDER), "{text}");
    }
    // provenance: derived: the output folder itself shows as the setup wizard's company folder.
    assert_eq!(
        shown_path(
            &capture_out()
                .join("Backups")
                .join("godavari-backup.ledgerly")
        ),
        "~/Documents/Ledgerly/Backups/godavari-backup.ledgerly"
    );
}

#[test]
fn a_path_under_home_reads_with_a_tilde() {
    let _one = one_at_a_time();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return;
    };
    if !home.is_absolute() {
        return;
    }
    let file = home.join("Documents").join("Ledgerly").join("a.pdf");
    // provenance: derived: the setup wizard's own way of naming home (`~/Documents/Ledgerly/...`).
    assert_eq!(shown_path(&file), "~/Documents/Ledgerly/a.pdf");
    assert_eq!(typed_path("~/Documents/Ledgerly/a.pdf"), file);
}

#[test]
fn a_shown_path_in_a_field_reads_back_as_the_real_file() {
    let _one = one_at_a_time();
    let real = std::env::temp_dir().join("s23-shown-path").join("picked");
    show_paths_under(real.clone(), "~/Picked");
    let file = real.join("masters.xml");
    let shown = shown_path(&file);
    assert_eq!(shown, "~/Picked/masters.xml");
    assert_eq!(typed_path(&shown), file);
}

#[test]
fn a_shown_name_given_to_a_second_folder_reads_back_as_that_folder() {
    let _one = one_at_a_time();
    // A field's text names one file, so a shown name stands for one folder: the later call
    // replaces the earlier folder. (Seen failing: both folders were kept and the earlier one
    // read the field back.)
    let first = std::env::temp_dir().join("s23-shown-path").join("first");
    let second = std::env::temp_dir().join("s23-shown-path").join("second");
    show_paths_under(first.clone(), "~/Twice");
    show_paths_under(second.clone(), "~/Twice");
    assert_eq!(typed_path("~/Twice/a.ledgerly"), second.join("a.ledgerly"));
    // The first folder no longer shows as "~/Twice" (it may show under the home folder's "~").
    let shown = shown_path(&first.join("a.ledgerly"));
    assert!(!shown.starts_with("~/Twice"), "{shown}");
}

/// Both spellings of a capture folder reached through a link keep their names, also before the
/// documents folder under it is made. (Seen failing: the second spelling's documents folder
/// replaced the first, so a path through the link showed the local folder.)
#[cfg(unix)]
#[test]
fn a_linked_capture_folder_keeps_both_spellings_before_its_documents_folder_exists() {
    let _one = one_at_a_time();
    let base = std::env::temp_dir().join("s23-shown-path-link");
    let _gone = std::fs::remove_dir_all(&base);
    let real = base.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let link = base.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    show_capture_paths(&link);
    for out in [&link, &real] {
        let saved = out.join(CAPTURE_DOCUMENTS).join("a.pdf");
        assert_eq!(shown_path(&saved), "~/Documents/a.pdf", "{}", out.display());
    }
}

#[test]
fn a_path_outside_every_named_folder_is_shown_as_it_is() {
    let _one = one_at_a_time();
    let path = Path::new("srv").join("books").join("godavari.ledgerly");
    assert_eq!(shown_path(&path), path.display().to_string());
}

#[test]
fn the_frame_check_finds_a_local_path_in_painted_text() {
    let _one = one_at_a_time();
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.label("Saved PDF to /media/someone/disk/out/a.pdf.");
        ui.label("Saved PDF to ~/Documents/Ledgerly/b.pdf.");
        found = painted_text(ui.ctx());
    });
    out.drop_without_applying_deltas();
    assert!(found.iter().any(|t| t.contains("b.pdf")), "{found:?}");
    assert_eq!(
        first_local_path(found.iter().map(String::as_str)),
        Some("Saved PDF to /media/someone/disk/out/a.pdf.")
    );
}

#[test]
fn the_frame_check_passes_a_frame_with_shown_paths_only() {
    let _one = one_at_a_time();
    show_capture_paths(&capture_out());
    let shown = shown_path(&capture_out().join(CAPTURE_DOCUMENTS).join("c.pdf"));
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.label(format!("Saved PDF to {shown}."));
        found = painted_text(ui.ctx());
    });
    out.drop_without_applying_deltas();
    assert_eq!(first_local_path(found.iter().map(String::as_str)), None);
    assert!(found.iter().any(|t| t.contains("~/Documents/c.pdf")));
}

#[test]
fn a_file_shown_in_the_capture_documents_reads_back_as_the_real_file() {
    let _one = one_at_a_time();
    show_capture_paths(&capture_out());
    let file = capture_out()
        .join(CAPTURE_DOCUMENTS)
        .join("ledgers-from-old-app.xml");
    assert_eq!(typed_path(&shown_path(&file)), file);
    let backup = capture_out().join("Backups").join("b.ledgerly");
    assert_eq!(typed_path(&shown_path(&backup)), backup);
}
