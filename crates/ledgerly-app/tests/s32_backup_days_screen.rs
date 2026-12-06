//! Round s32: the Backups screen's days of the week for a weekly schedule and dates of the month
//! for a monthly one (mock states `backup.weekly-days` and `backup.monthly-dates`,
//! `design/mock-v2/index.html`), and the scheduled backup taken when a company is closed.
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Local Backup" (<https://help.tallysolutions.com/local-backup/>, read
//!   2026-12-06): "For Weekly or Monthly schedules, you can select multiple days of the week or
//!   multiple dates of the month as needed"; scheduled backups run at their time even with the
//!   product closed. Ledgerly runs no background service, so the schedule runs when the company
//!   is opened and when it is closed (`design/PARITY-GAPS.md`, Backups).
//! - The words are the mock's (`SCREENS.backup`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::update_check::UpdateChecker;
use ledgerly_api::{
    Api, BackupDays, BackupFrequency, BackupSettings, Company, EntityKind, Features,
    NegativeStockPolicy,
};
use ledgerly_app::screens::backup::{BackupScreen, Tab};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::Address;
use time::OffsetDateTime;
use time::Weekday;
use time::macros::date;

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s32-backup-{name}"));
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
fn weekly_shows_the_days_and_saves_the_ones_chosen() {
    let mut app = app_with_company("weekly");
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let text = settle_on(&mut screen, &mut app, "Backup settings");
    assert!(
        !text.contains("On these days"),
        "daily has no days:\n{text}"
    );
    screen.set_frequency(BackupFrequency::Weekly);
    let text = frame(&mut screen, &mut app, &[]);
    for words in [
        "On these days",
        "Mon",
        "Tue",
        "Wed",
        "Thu",
        "Fri",
        "Sat",
        "Sun",
        "None chosen: seven days after the last scheduled backup.",
        "A scheduled backup is taken when you open or close the company and one is due.",
    ] {
        assert!(text.contains(words), "missing {words:?}:\n{text}");
    }
    screen.toggle_weekday(Weekday::Thursday);
    screen.toggle_weekday(Weekday::Monday);
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let _ = settle_on(&mut screen, &mut app, "Backup settings saved.");
    let stored = on_worker(&app, |api| api.backup_days().unwrap());
    assert_eq!(
        stored.weekdays,
        vec![Weekday::Monday, Weekday::Thursday],
        "kept in the week's order"
    );
    assert_eq!(
        on_worker(&app, |api| api.backup_settings().unwrap()).frequency,
        BackupFrequency::Weekly
    );
}

#[test]
fn monthly_takes_dates_and_refuses_one_outside_1_to_31_before_sending() {
    let mut app = app_with_company("monthly");
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let _ = settle_on(&mut screen, &mut app, "Backup settings");
    screen.set_frequency(BackupFrequency::Monthly);
    let text = frame(&mut screen, &mut app, &[]);
    assert!(text.contains("On these dates"), "{text}");
    assert!(
        text.contains("a date the month does not have is its last day"),
        "{text}"
    );
    screen.set_dates("1, 32");
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let _ = settle_on(
        &mut screen,
        &mut app,
        "Type dates from 1 to 31, separated by commas.",
    );
    assert_eq!(
        on_worker(&app, |api| api.backup_settings().unwrap()).frequency,
        BackupFrequency::Off,
        "nothing was sent"
    );
    screen.set_dates("15, 1");
    let _ = frame(&mut screen, &mut app, &[(Key::A, CTRL)]);
    let _ = settle_on(&mut screen, &mut app, "Backup settings saved.");
    assert_eq!(
        on_worker(&app, |api| api.backup_days().unwrap()).dates,
        vec![1, 15]
    );
}

#[test]
fn stored_days_and_dates_are_shown_when_the_screen_opens() {
    let mut app = app_with_company("shown");
    on_worker(&app, |api| {
        api.set_backup_settings(&BackupSettings {
            folder: None,
            frequency: BackupFrequency::Monthly,
            keep: 7,
        })
        .unwrap();
        api.set_backup_days(&BackupDays {
            weekdays: vec![Weekday::Friday],
            dates: vec![1, 15],
        })
        .unwrap();
    });
    let mut screen = BackupScreen::with_update_check(Tab::Backup, None, UpdateChecker::github());
    let _ = settle_on(&mut screen, &mut app, "On these dates");
    assert_eq!(screen.dates_text(), "1, 15");
    assert_eq!(screen.weekdays(), &[Weekday::Friday]);
}

fn scheduled_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |entries| {
        entries
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("fictional-scheduled-")
            })
            .count()
    })
}

#[test]
fn closing_a_company_whose_backup_is_due_takes_it_before_the_file_is_let_go() {
    let folder = dir("close-due");
    let path = folder.join("fictional.ledgerly");
    let Outcome::Value(mut api) = Api::create_company(&path, &company(), Clock::System).unwrap()
    else {
        panic!("created")
    };
    api.set_backup_settings(&BackupSettings {
        folder: None,
        frequency: BackupFrequency::Daily,
        keep: 7,
    })
    .unwrap();
    let worker = ApiWorker::spawn(api).unwrap();
    assert_eq!(scheduled_in(&folder.join("Backups")), 0);
    ledgerly_app::open_company::close_company(worker);
    assert_eq!(scheduled_in(&folder.join("Backups")), 1, "taken on close");
}

#[test]
fn closing_a_company_with_no_schedule_takes_nothing() {
    let folder = dir("close-off");
    let path = folder.join("fictional.ledgerly");
    let Outcome::Value(api) = Api::create_company(&path, &company(), Clock::System).unwrap() else {
        panic!("created")
    };
    ledgerly_app::open_company::close_company(ApiWorker::spawn(api).unwrap());
    assert_eq!(scheduled_in(&folder.join("Backups")), 0);
}
