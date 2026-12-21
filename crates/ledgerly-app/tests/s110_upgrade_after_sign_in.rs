//! S110: a company file of an older build with security control is upgraded at the sign-in, and the
//! home screen is told.
//!
//! Provenance: `derived`. The fixture is the old company of `ledgerly-api/tests/s23_upgrade.rs`,
//! which has no Profit & Loss A/c; the upgrade creates it, after a backup. An Auditor changes
//! nothing, so their sign-in opens the company as it was and names the user who may.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Context, RawInput};
use ledgerly_api::{Api, Password};
use ledgerly_app::open_company::{OpenNote, open_company, take_pending};
use ledgerly_app::screens::gate::GateScreen;
use ledgerly_app::{AppCtx, Screen};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../ledgerly-api/tests/fixtures/pre-s22.ledgerly"
);

/// Opens the file at `path` as the app does, signs `name` in and gives the note left for the home
/// screen.
fn signed_in(path: &Path, name: &str, password: &str) -> OpenNote {
    let (api, note) = open_company(path).unwrap();
    // Nothing is said before the sign-in: the upgrade is only waiting for it.
    assert_eq!(note, None);
    let mut gate = GateScreen::sign_in(api, path.to_path_buf(), None);
    gate.type_user(name);
    gate.type_password(password);
    gate.submit();
    let mut app = AppCtx::default();
    let ctx = Context::default();
    let start = Instant::now();
    while gate.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(60), "timed out");
        std::thread::sleep(Duration::from_millis(10));
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _action = gate.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
    }
    assert_eq!(gate.error(), None);
    assert!(app.signed_in.is_some());
    take_pending().unwrap()
}

/// One test, since the note is kept for the whole program.
#[test]
fn the_upgrade_waits_for_a_user_who_may_make_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old-traders.ledgerly");
    std::fs::copy(FIXTURE, &path).unwrap();
    let mut api = Api::open(&path).unwrap();
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.create_user("Kavya", "Auditor", &Password::new("kavya-pass"))
        .unwrap();
    drop(api);

    let note = signed_in(&path, "Kavya", "kavya-pass");
    assert_eq!(note.upgrade, None);
    let why = note.not_upgraded.unwrap();
    assert!(why.contains("Kavya (Auditor level) may not"), "{why}");
    assert!(why.contains("Meera"), "{why}");
    assert!(!dir.path().join("Backups").exists());

    let note = signed_in(&path, "Meera", "admin-pass");
    assert_eq!(note.not_upgraded, None);
    let done = note.upgrade.unwrap();
    assert_eq!(done.backup.parent().unwrap(), dir.path().join("Backups"));
}
