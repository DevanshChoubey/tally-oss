//! Round s49: the Backups screen's method of backup (Incremental, the default, or Full) and a
//! scheduled backup of changes only in the list and in restore (mock `backup.default` and
//! `backup.restore`, `design/mock-v2/index.html`).
//!
//! Provenance (`derived`): TallyPrime help, "Local Backup"
//! (<https://help.tallysolutions.com/local-backup/>, read 2026-12-07): "Incremental (default,
//! recommended): Takes a full backup once, and only backs up changes made since the last
//! backup." and "Full: Takes a complete backup every time." "Restore Backup Data"
//! (<https://help.tallysolutions.com/restore-backup-data/>, read 2026-12-07): a scheduled backup
//! is restored by its version. The words are the mock's (`SCREENS.backup`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::update_check::UpdateChecker;
use ledgerly_api::{
    Api, BackupDays, BackupFrequency, BackupMethod, BackupSettings, Company, EntityKind, Features,
    NegativeStockPolicy,
};
use ledgerly_app::screens::backup::{BackupScreen, Tab};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::Address;
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s49-backup-{name}"));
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

fn app_with_company(name: &str) -> AppCtx {
    let path = dir(name).join("fictional.ledgerly");
    let api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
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

const CTRL: Modifiers = Modifiers::COMMAND;

#[test]
fn the_method_of_backup_is_incremental_by_default_and_full_is_saved() {
    let mut app = app_with_company("method");
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let text = settle_on(&mut screen, &mut app, "Backup settings");
    for words in [
        "Method of backup",
        "Incremental",
        "Full",
        "Incremental: a full backup once, then only the changes since the last backup. Full: a complete backup every time.",
        "A full backup is kept while changes kept need it.",
    ] {
        assert!(text.contains(words), "missing {words:?}:\n{text}");
    }
    assert_eq!(screen.method(), BackupMethod::Incremental);
    screen.set_method(BackupMethod::Full);
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let _ = settle_on(&mut screen, &mut app, "Backup settings saved.");
    assert_eq!(
        on_worker(&app, |api| api.backup_method().unwrap()),
        BackupMethod::Full
    );
}

#[test]
fn a_backup_of_changes_is_listed_as_such_and_restore_names_the_full_one_it_reads() {
    let mut app = app_with_company("changes");
    on_worker(&app, |api| {
        api.set_backup_settings(&BackupSettings {
            folder: None,
            frequency: BackupFrequency::Daily,
            keep: 7,
        })
        .unwrap();
        api.set_clock(Clock::Fixed(datetime!(2026-11-19 04:01 UTC)));
        api.run_scheduled_backup().unwrap().unwrap();
        api.set_backup_days(&BackupDays {
            weekdays: Vec::new(),
            dates: vec![1],
        })
        .unwrap();
        api.set_clock(Clock::Fixed(datetime!(2026-11-20 04:12 UTC)));
        api.run_scheduled_backup().unwrap().unwrap();
    });
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let text = settle_on(&mut screen, &mut app, "Changes only");
    assert!(
        text.contains("fictional-changes-20261120T041200Z.ledgerly"),
        "{text}"
    );
    screen.select(0);
    screen.start_restore();
    let text = frame(&mut screen, &mut app, &[]);
    assert!(
        text.contains("This backup holds only the changes since the one before it. Restore reads the full backup of 19 Nov 2026, 09:31 and the changes after it, in order, and checks each."),
        "{text}"
    );
    // And the restore itself writes the company file as it was.
    let target = dir("changes-target").join("restored.ledgerly");
    screen.set_restore_to(target.to_string_lossy().into_owned());
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let text = settle_on(&mut screen, &mut app, "restored.ledgerly");
    assert!(!text.contains("cannot be restored"), "{text}");
    let restored = Api::open(&target).unwrap();
    assert_eq!(restored.backup_days().unwrap().dates, vec![1]);
}
