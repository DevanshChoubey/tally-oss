//! The CA screens show paths under the home folder as `~/...` and read a typed `~/...` back
//! (S23). The capture flows type and show exactly these paths, and the repository is public, so
//! no capture may show a machine path or a user name: every text these screens draw is checked
//! for `/media/`, `/home/` and the test's own folder. Its own test binary, since the home folder
//! override is set once per process.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, RawInput, Rect, Shape, pos2, vec2};
use ledgerly_app::screens::ca::{ExportScreen, SheetImportScreen, SheetJob, SheetKind};
use ledgerly_app::{AppCtx, Screen};
use std::path::Path;

/// The sample's own today, at 04:30 UTC.
fn sample_clock() -> ledgerly_core::Clock {
    let today = ledgerly_sample::today().unwrap();
    ledgerly_core::Clock::Fixed(today.with_hms(4, 30, 0).unwrap().assume_utc())
}

/// Every text `shape` draws, nested shapes included.
fn texts(shape: &Shape, out: &mut Vec<String>) {
    match shape {
        Shape::Text(text) => out.push(text.galley.text().to_owned()),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        Shape::Noop
        | Shape::Circle(_)
        | Shape::Ellipse(_)
        | Shape::LineSegment { .. }
        | Shape::Path(_)
        | Shape::Rect(_)
        | Shape::Mesh(_)
        | Shape::QuadraticBezier(_)
        | Shape::CubicBezier(_)
        | Shape::Band(_)
        | Shape::Callback(_) => {}
    }
}

/// Draws `screen` once and answers every text on it.
fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> Vec<String> {
    let ctx = Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0))),
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let _ = screen.ui(ui, app);
    });
    out.textures_delta.clear();
    let mut found = Vec::new();
    for clipped in &out.shapes {
        texts(&clipped.shape, &mut found);
    }
    found
}

/// Draws `screen` until `busy` says nothing runs, and answers the last frame's texts.
fn settle<S: Screen>(screen: &mut S, app: &mut AppCtx, busy: impl Fn(&S) -> bool) -> Vec<String> {
    for _ in 0..600 {
        let shown = frame(screen, app);
        if !busy(screen) {
            return frame(screen, app);
        }
        drop(shown);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the screen never settled");
}

/// Panics when any text names a machine path.
fn assert_no_machine_path(shown: &[String], own: &Path) {
    let own = own.display().to_string();
    for text in shown {
        // Built from the folder names, so the portable-paths check does not take the list for
        // a machine path.
        let roots = ["media", "home", "Users"].map(|d| format!("/{d}/"));
        for bad in roots.iter().map(String::as_str).chain([own.as_str()]) {
            assert!(!text.contains(bad), "{text:?} shows a machine path ({bad})");
        }
    }
}

#[test]
fn the_export_and_sheet_screens_show_and_read_home_paths_as_tilde() {
    let home = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(home.path()).unwrap();
    ledgerly_app::paths::set_home_override(home.clone());
    let books = home.join("Documents").join("Ledgerly");
    std::fs::create_dir_all(&books).unwrap();
    let (api, path) = ledgerly_sample::create_under(&books, sample_clock()).unwrap();
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap()),
        company_file: Some(path.clone()),
        ..AppCtx::default()
    };

    let mut export = ExportScreen::for_company(&app);
    let shown = frame(&mut export, &mut app);
    // Written with `/` on every system (paths.rs: a capture shows the same text on every
    // machine), so Windows shows `~/Documents/Ledgerly/<company>/Exports` too.
    let company_dir = path.parent().unwrap();
    assert_eq!(company_dir.parent(), Some(books.as_path()));
    let folder = format!(
        "~/Documents/Ledgerly/{}/Exports",
        company_dir.file_name().unwrap().to_string_lossy()
    );
    assert!(shown.contains(&folder), "{shown:?}");
    assert_no_machine_path(&shown, &home);
    export.export(&app);
    let shown = settle(&mut export, &mut app, ExportScreen::is_busy);
    let done = export
        .summary()
        .unwrap_or_else(|| panic!("{:?}", export.error()));
    assert!(
        done.masters_path.starts_with(&home),
        "written under the home folder"
    );
    assert_no_machine_path(&shown, &home);

    // The capture's sheet: a typed `~/Documents/...` file is read from the home folder.
    std::fs::write(
        home.join("Documents").join("may-payments.csv"),
        "Name,Group\nPetty cash,Cash-in-Hand\n",
    )
    .unwrap();
    let mut sheet = SheetImportScreen::default();
    let _ = settle(&mut sheet, &mut app, SheetImportScreen::is_busy);
    sheet.fill(
        SheetKind::Masters,
        "Ledgers",
        "~/Documents/may-payments.csv",
        &["Name", "Group"],
    );
    sheet.start(SheetJob::Preview, &app);
    let shown = settle(&mut sheet, &mut app, SheetImportScreen::is_busy);
    let plan = sheet
        .preview()
        .unwrap_or_else(|| panic!("{:?}", sheet.error()));
    assert_eq!(plan.ledgers.len(), 1);
    assert!(shown.iter().any(|t| t == "~/Documents/may-payments.csv"));
    assert_no_machine_path(&shown, &home);
}
