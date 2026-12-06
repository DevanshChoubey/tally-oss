//! Round s32: restoring a backup of an encrypted company on the Backups screen (mock
//! `backup.restore-encrypted`, `design/mock-v2/index.html`).
//!
//! Provenance (`derived`): a backup of an encrypted company is encrypted too (round s23); it opens
//! with the vault password the company had when it was taken, or the recovery key, and the
//! restored file stays encrypted (`ledgerly-api/tests/s32_encrypted_restore.rs`). The words are
//! the mock state's. Every path and password is one the test wrote itself.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::update_check::UpdateChecker;
use ledgerly_api::{
    Api, Company, EntityKind, Features, NegativeStockPolicy, VaultSecret, open_vault,
};
use ledgerly_app::screens::backup::{BackupScreen, Tab};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::Address;
use time::OffsetDateTime;
use time::macros::date;

const NONE: Modifiers = Modifiers::NONE;
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::COMMAND;
const PASSWORD: &str = "monsoon ledger seventeen";

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s32-enc-{name}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// A new company in its own folder, and the app context holding it.
fn app_with_company(name: &str) -> (PathBuf, AppCtx) {
    let path = dir(name).join("fictional.ledgerly");
    let api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (path, app)
}

fn drawn_text(shapes: &[ClippedShape]) -> String {
    fn walk(shape: &Shape, out: &mut String) {
        if let Shape::Text(text) = shape {
            out.push_str(text.galley.text());
            out.push('\n');
        } else if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, out);
            }
        }
    }
    let mut out = String::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn frame(screen: &mut BackupScreen, app: &mut AppCtx, keys: &[(Key, Modifiers)]) -> String {
    let ctx = egui::Context::default();
    let events = keys
        .iter()
        .map(|&(key, modifiers)| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        })
        .collect();
    let out = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1600.0),
            )),
            ..RawInput::default()
        },
        |ui| {
            let _stay = screen.ui(ui, app);
        },
    );
    let text = drawn_text(&out.shapes);
    out.drop_without_applying_deltas();
    text
}

/// Frames until the screen is idle and has drawn `wanted`.
fn settle_on(screen: &mut BackupScreen, app: &mut AppCtx, wanted: &str) -> String {
    let mut text = frame(screen, app, &[]);
    for _ in 0..3000 {
        if screen.loaded() && !screen.busy() && text.contains(wanted) {
            return text;
        }
        std::thread::sleep(Duration::from_millis(2));
        text = frame(screen, app, &[]);
    }
    panic!("never drew {wanted:?}; last frame:\n{text}");
}

/// Runs `job` on the app's worker and waits for its answer.
fn on_worker<R: Send + 'static>(
    app: &AppCtx,
    job: impl FnOnce(&mut Api) -> R + Send + 'static,
) -> R {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    for _ in 0..5000 {
        match ticket.poll() {
            Poll::Ready(r) => return r,
            Poll::Pending => std::thread::sleep(Duration::from_millis(1)),
            Poll::Taken | Poll::Lost => panic!("the worker stopped"),
        }
    }
    panic!("the worker never answered");
}

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ledgerly_app::ui::shown_path::clear_shown_paths();
    guard
}

/// An encrypted company with one encrypted backup, the restore pane open on it; the recovery key.
fn encrypted_backup_open(name: &str) -> (PathBuf, AppCtx, BackupScreen, String) {
    let (path, mut app) = app_with_company(name);
    let key = on_worker(&app, |api| {
        api.encrypt_company(PASSWORD)
            .map(|k| k.expose().to_owned())
            .unwrap()
    });
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let _ = settle_on(&mut screen, &mut app, "Backup settings");
    let _ = frame(&mut screen, &mut app, &[(Key::B, ALT)]);
    let _ = settle_on(&mut screen, &mut app, "Backup taken and checked.");
    let _ = frame(&mut screen, &mut app, &[(Key::Enter, NONE)]);
    (path, app, screen, key)
}

#[test]
fn an_encrypted_backup_asks_for_its_vault_password_and_restores_encrypted() {
    let _one = one_at_a_time();
    let (path, mut app, mut screen, _key) = encrypted_backup_open("enc-password");
    let text = frame(&mut screen, &mut app, &[]);
    assert!(screen.restore_encrypted());
    assert!(
        text.contains(
            "This backup is encrypted, as the company is: it opens with the vault \
             password the company had when it was taken, or the recovery key. The restored file \
             stays encrypted with the same password and recovery key."
        ),
        "{text}"
    );
    assert!(text.contains("Open it with"), "{text}");
    assert!(text.contains("Recovery key"), "{text}");
    let target = path.with_file_name("fictional-restored.ledgerly");
    screen.set_restore_to(target.display().to_string());
    screen.set_vault_secret(PASSWORD);
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let text = settle_on(&mut screen, &mut app, "Restored to");
    assert!(text.contains("Audit chain verified"), "{text}");
    let reopened = open_vault(&target, VaultSecret::Password(PASSWORD)).unwrap();
    assert!(reopened.is_encrypted());
}

#[test]
fn no_secret_or_a_wrong_one_writes_nothing_and_says_so() {
    let _one = one_at_a_time();
    let (path, mut app, mut screen, _key) = encrypted_backup_open("enc-wrong");
    let target = path.with_file_name("fictional-restored.ledgerly");
    screen.set_restore_to(target.display().to_string());
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    assert_eq!(
        screen.notice(),
        Some("Type the vault password or the recovery key of this backup.")
    );
    screen.set_vault_secret("not it");
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let _ = settle_on(&mut screen, &mut app, "Not restored.");
    assert_eq!(
        screen.notice(),
        Some(
            "Not restored. The vault password or recovery key does not open this backup, so \
             nothing was written."
        )
    );
    assert!(!target.exists());
}

#[test]
fn the_recovery_key_restores_it_too() {
    let _one = one_at_a_time();
    let (path, mut app, mut screen, key) = encrypted_backup_open("enc-key");
    let target = path.with_file_name("by-key.ledgerly");
    screen.set_restore_to(target.display().to_string());
    screen.set_use_recovery_key(true);
    screen.set_vault_secret(&key);
    let text = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    assert!(text.contains("Recovery key"), "{text}");
    let _ = settle_on(&mut screen, &mut app, "Restored to");
    assert!(open_vault(&target, VaultSecret::Password(PASSWORD)).is_ok());
}

#[test]
fn a_plain_backup_asks_for_no_password() {
    let _one = one_at_a_time();
    let (_path, mut app) = app_with_company("enc-plain");
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let _ = settle_on(&mut screen, &mut app, "Backup settings");
    let _ = frame(&mut screen, &mut app, &[(Key::B, ALT)]);
    let _ = settle_on(&mut screen, &mut app, "Backup taken and checked.");
    let _ = frame(&mut screen, &mut app, &[(Key::Enter, NONE)]);
    let text = frame(&mut screen, &mut app, &[]);
    assert!(!screen.restore_encrypted());
    assert!(text.contains("Restore to"), "{text}");
    assert!(!text.contains("Open it with"), "{text}");
}
