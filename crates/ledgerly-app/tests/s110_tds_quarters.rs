//! Round s110: the return tab shows any quarter from April 2023 to the running one, not only the
//! last that ended.
//!
//! Provenance: `derived`. s.194C, a firm: 2% of a bill above 30,000. Bills of 40,000 on 1 May 2024
//! (Q1 of 2024-25, tax 800.00) and 50,000 on 1 November 2024 (Q3, tax 1,000.00). On 21 November
//! 2024 the last quarter ended is Q2, the running one Q3. That a period is chosen on the return:
//! help.tallysolutions.com/form-26q-tally/, "Press F2 (Period) and select the required period",
//! read 2026-12-20.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::Outcome;
use s25_tds_fixture::*;
use time::macros::date;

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

/// Books from 1 April 2024.
fn books_2024() -> (tempfile::TempDir, Api) {
    let mut company = company();
    company.books_begin = date!(2024 - 04 - 01);
    tds_file_with(&company, &deductor())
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

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p.contains(text))
}

#[test]
fn the_return_tab_moves_between_quarters_up_to_the_running_one() {
    let (_dir, mut api) = books_2024();
    for (id, on, r) in [
        (1, date!(2024 - 05 - 01), 40_000),
        (2, date!(2024 - 11 - 01), 50_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, r));
        post(&mut api, v);
    }
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = TdsScreen::new(date!(2024 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[press(Key::Num3)]);
    assert_eq!((s.tab(), s.quarter()), (TdsTab::Return, (2024, 2)));
    assert!(!has(&painted, "800.00"), "{painted:?}");

    let painted = settle(&mut s, &mut app, &[press(Key::PageUp)]);
    assert_eq!(s.quarter(), (2024, 1));
    assert!(has(&painted, "800.00"), "{painted:?}");

    settle(&mut s, &mut app, &[press(Key::PageDown)]);
    let painted = settle(&mut s, &mut app, &[press(Key::PageDown)]);
    assert_eq!(s.quarter(), (2024, 3));
    assert!(has(&painted, "1,000.00"), "{painted:?}");
    assert!(has(&painted, "not ended yet"), "{painted:?}");
    // No quarter after the running one.
    settle(&mut s, &mut app, &[press(Key::PageDown)]);
    assert_eq!(s.quarter(), (2024, 3));
}
