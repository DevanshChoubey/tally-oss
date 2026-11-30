//! S27: the TDS details form asks whether the company is a buyer for purchase of goods
//! (s.194Q; 2025 s.393(1) Table Sl. 8(ii)) in the current financial year (mock `tds.details`,
//! design/mock-v2/index.html `SCREENS.tds`).
//!
//! Seen failing: written after the form field, so checked by breaking it. With the draw code
//! not showing the list, `the_buyer_question_is_asked_unanswered` failed (no "Buyer for purchase
//! of goods this financial year"); with `save_details` storing "no" for every answer,
//! `the_buyer_answer_is_saved_for_this_year_and_other_years_are_kept` failed (2026-27 read back
//! `Some(false)`, not `Some(true)`).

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
use ledgerly_app::screens::tds::TdsScreen;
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

#[test]
fn the_buyer_question_is_asked_unanswered() {
    let mut app = app(file("s27_buyer_asked.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    for text in [
        "Buyer for purchase of goods this financial year",
        "Not answered",
        "Yes",
        "No",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    assert_eq!(s.details().buyer, None);
}

#[test]
fn the_buyer_answer_is_saved_for_this_year_and_other_years_are_kept() {
    let mut app = app(file("s27_buyer_saved.ledgerly"));
    // 2025-26: answered no.
    let mut last_year = TdsScreen::new(date!(2025 - 11 - 21));
    settle(&mut last_year, &mut app, &[]);
    settle(&mut last_year, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    last_year.details_mut().buyer = Some(false);
    settle(&mut last_year, &mut app, &[ctrl(Key::A)]);
    assert_eq!(last_year.notice(), Some("Details saved."));
    // 2026-27: answered yes.
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert_eq!(s.details().buyer, None);
    s.details_mut().buyer = Some(true);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    for (today, answer) in [
        (date!(2026 - 11 - 21), Some(true)),
        (date!(2025 - 11 - 21), Some(false)),
        (date!(2027 - 11 - 21), None),
    ] {
        let mut again = TdsScreen::new(today);
        settle(&mut again, &mut app, &[]);
        settle(&mut again, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
        assert_eq!(again.details().buyer, answer, "{today}");
    }
}
