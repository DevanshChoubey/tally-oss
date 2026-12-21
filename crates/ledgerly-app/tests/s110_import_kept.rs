//! Round s110: the result of an import from a file or a sheet is still there when its screen is
//! left and opened again, and only in the company it ran in.
//!
//! Provenance: `derived`. The file holds one ledger that can come in and one under a group the
//! company does not have, so one is created and one refused; the sheet's one row names a group the
//! company does not have, so none comes in.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use ledgerly_api::MasterBehaviour;
use ledgerly_app::screens::ca::{SheetImportScreen, SheetJob, SheetKind};
use ledgerly_app::screens::import::{FileImportState, FileKind, ImportScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::Clock;
use time::OffsetDateTime;
use time::macros::date;

const MASTERS: &str = "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>\
<LEDGER NAME=\"Meena Fabrics\"><NAME>Meena Fabrics</NAME><PARENT>Sundry Debtors</PARENT></LEDGER>\
<LEDGER NAME=\"Lost Ledger\"><NAME>Lost Ledger</NAME><PARENT>No Such Group</PARENT></LEDGER>\
</TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>";

fn worker(dir: &Path, name: &str) -> ApiWorker {
    let api =
        ledgerly_sample::create(&dir.join(name), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    ApiWorker::spawn(api).unwrap()
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// Draws `screen` until `done` says so.
fn until<S: Screen>(screen: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
    let start = Instant::now();
    loop {
        frame(screen, app);
        if done(screen) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "it never ended");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn import_screen() -> ImportScreen {
    ImportScreen::new(date!(2026 - 11 - 27)).unwrap()
}

fn refused(screen: &ImportScreen) -> Vec<String> {
    match screen.file_state() {
        FileImportState::Imported(s) => s.exceptions.iter().map(|e| e.object.clone()).collect(),
        FileImportState::Idle
        | FileImportState::Running
        | FileImportState::Refused(_)
        | FileImportState::Failed(_) => Vec::new(),
    }
}

#[test]
fn a_file_import_left_while_it_runs_shows_its_refusals_on_the_next_visit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("masters.xml");
    std::fs::write(&path, MASTERS).unwrap();
    let mut app = AppCtx {
        api: Some(worker(dir.path(), "a.ledgerly")),
        ..AppCtx::default()
    };
    let mut first = import_screen();
    frame(&mut first, &mut app);
    first.set_file_backup(Some(false));
    first.set_file_form(
        Some(FileKind::Masters),
        &path.display().to_string(),
        Some(MasterBehaviour::IgnoreDuplicates),
    );
    first.start_file_import(app.api.as_ref());
    drop(first);

    let mut again = import_screen();
    until(&mut again, &mut app, |s| {
        matches!(s.file_state(), FileImportState::Imported(_))
    });
    assert_eq!(refused(&again), ["ledger 'Lost Ledger'"]);

    // Another company opened in the same window has run no import.
    app.api = Some(worker(dir.path(), "b.ledgerly"));
    let mut other = import_screen();
    frame(&mut other, &mut app);
    assert_eq!(*other.file_state(), FileImportState::Idle);
}

#[test]
fn a_sheet_import_shows_its_refused_rows_on_the_next_visit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("groups.csv");
    std::fs::write(&path, "Name,Under\nNorth Branch,No Such Group\n").unwrap();
    let mut app = AppCtx {
        api: Some(worker(dir.path(), "c.ledgerly")),
        ..AppCtx::default()
    };
    let mut first = SheetImportScreen::default();
    let sheet = path.display().to_string();
    first.fill(SheetKind::Groups, "Groups", &sheet, &["Name", "Under"]);
    first.start(SheetJob::Import, &app);
    drop(first);

    let mut again = SheetImportScreen::default();
    until(&mut again, &mut app, |s| s.imported().is_some());
    let done = again.imported().unwrap();
    assert_eq!((done.created, done.exceptions.len()), (0, 1));
    assert_eq!(done.exceptions[0].row, 2);
}
