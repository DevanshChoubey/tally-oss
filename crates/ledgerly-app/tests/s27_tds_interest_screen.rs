//! S27: the TDS details form asks whether the company is a bank, co-operative bank or post
//! office, and the role form asks a deductee's age (mock `tds.details` and `tds.role`,
//! design/mock-v2/index.html `SCREENS.tds`), for the limits on interest paid by a bank (1961
//! s.194A(3)(i)(a); 2025 s.393(1) Table Sl. 5(ii)).
//!
//! Seen failing: written before the form fields but first run after them, so checked by
//! breaking the code: with the bank list drawn under another label, the age not passed to the
//! save, and an unreadable date of birth saved as not recorded, each test failed; each passes
//! with the code restored.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_app::screens::tds::{AgeKind, TdsScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use time::macros::{date, datetime};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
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
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// The TDS sample, made on 21 Nov 2026 at 10:00 IST, the date the screen reports on.
fn file(name: &str) -> Api {
    let path = path(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::tds::create_tds(&path, Clock::Fixed(datetime!(2026-11-21 04:30 UTC))).unwrap()
}

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run until
/// the screen is settled again. Returns what the last frame painted.
fn settle(screen: &mut TdsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2000.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn ctrl(k: Key) -> Event {
    key(k, Modifiers::COMMAND)
}

fn down() -> Event {
    key(Key::ArrowDown, Modifiers::NONE)
}

/// Opens the role form on Deccan Civil Contractors, the fourth ledger by name.
fn open_contractor(s: &mut TdsScreen, app: &mut AppCtx) -> Vec<String> {
    settle(s, app, &[]);
    settle(s, app, &[key(Key::Num4, Modifiers::NONE)]);
    settle(
        s,
        app,
        &[down(), down(), down(), key(Key::Enter, Modifiers::NONE)],
    )
}

#[test]
fn the_bank_answer_is_asked_and_saved() {
    let mut app = app(file("s27_bank_asked.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert!(
        has(&painted, "Bank, co-operative bank or post office"),
        "{painted:?}"
    );
    assert!(!s.details().bank);
    s.details_mut().bank = true;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut again, &mut app, &[]);
    settle(&mut again, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert!(again.details().bank);
}

#[test]
fn a_deductees_date_of_birth_is_asked_and_saved() {
    let mut app = app(file("s27_age_saved.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open_contractor(&mut s, &mut app);
    for text in ["Age", "Not recorded", "Date of birth", "Not an individual"] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    assert_eq!(s.role_form().unwrap().age, AgeKind::NotRecorded);
    let f = s.role_form_mut().unwrap();
    f.age = AgeKind::BornOn;
    "15-06-1950".clone_into(&mut f.born);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some("TDS role of Deccan Civil Contractors saved.")
    );
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open_contractor(&mut again, &mut app);
    let f = again.role_form().unwrap();
    assert_eq!((f.age, f.born.as_str()), (AgeKind::BornOn, "15-06-1950"));
}

#[test]
fn a_date_of_birth_that_does_not_read_is_refused_and_the_form_stays() {
    let mut app = app(file("s27_age_bad.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    open_contractor(&mut s, &mut app);
    let f = s.role_form_mut().unwrap();
    f.age = AgeKind::BornOn;
    "sixty".clone_into(&mut f.born);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some("Not saved: enter the date of birth as dd-mm-yyyy.")
    );
    assert!(s.role_form().is_some());
}
