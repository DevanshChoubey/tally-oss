//! S27: the role form asks whether a deductee (s.206AB) or a buyer (s.206CCA) was a specified
//! person in 2024-25 (mock `tds.role` and `tds.tcs-role`, design/mock-v2/index.html
//! `SCREENS.tds`): not answered, no or yes. Before 1-4-2025 an entry with such a party is refused
//! until it is answered; 2024-25 is the only year the answer counts for (the pack starts on
//! 1-4-2024 and both sections were omitted w.e.f. 1-4-2025).
//!
//! Seen failing: each test failed to compile until `RolePick::non_filer` existed, then failed on
//! the missing list label until it was drawn and on the reopened form until the save passed the
//! answer.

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
use ledgerly_app::screens::tds::{TdsFeed, TdsScreen};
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

/// The TCS variant of the TDS sample, made on 21 Nov 2026 at 10:00 IST.
fn file(name: &str) -> Api {
    let path = path(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::tds::create_tds_with_tcs(&path, Clock::Fixed(datetime!(2026-11-21 04:30 UTC)))
        .unwrap()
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

/// Opens the role form on `ledger` in the TDS (T not pressed) or TCS (T pressed) details.
fn open(s: &mut TdsScreen, app: &mut AppCtx, tcs: bool, ledger: &str) -> Vec<String> {
    settle(s, app, &[]);
    if tcs {
        settle(s, app, &[key(Key::T, Modifiers::NONE)]);
    }
    settle(s, app, &[key(Key::Num4, Modifiers::NONE)]);
    let TdsFeed::Ready(data) = s.feed() else {
        panic!("not ready")
    };
    let at = data.roles.iter().position(|r| r.ledger == ledger).unwrap();
    let mut events = vec![down(); at];
    events.push(key(Key::Enter, Modifiers::NONE));
    settle(s, app, &events)
}

// Round s63 (coordinator ruling 2026-12-08): the hint also says that a party outside India is a
// specified person only with a permanent establishment in India (1961 s.206AB(3) and
// s.206CCA(3) provisos), which is not recorded, so a Yes for it is refused.
const HINT: &str = "For entries up to 31-3-2025: a party that did not file the preceding year's \
                    return in time, with TDS and TCS of ₹50,000 or more, is taxed at the higher \
                    rate; a party outside India only if it has a permanent establishment in \
                    India, which is not recorded, so a Yes for it is refused. Its 2024-25 \
                    entries are refused until this is answered.";

fn asked_and_saved(name: &str, tcs: bool, ledger: &str, label: &str, saved: &str) {
    let mut app = app(file(name));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, tcs, ledger);
    for text in [label, "Not answered", "No", "Yes", HINT] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.non_filer, None);
    f.pick.non_filer = Some(true);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some(saved));
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, tcs, ledger);
    assert_eq!(again.role_form().unwrap().pick.non_filer, Some(true));
    // "Not answered" clears it again.
    again.role_form_mut().unwrap().pick.non_filer = None;
    settle(&mut again, &mut app, &[ctrl(Key::A)]);
    let mut third = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut third, &mut app, tcs, ledger);
    assert_eq!(third.role_form().unwrap().pick.non_filer, None);
}

#[test]
fn a_deductees_206ab_answer_is_asked_and_saved() {
    asked_and_saved(
        "s27_non_filer_deductee.ledgerly",
        false,
        "Deccan Civil Contractors",
        "Specified person in 2024-25 (s.206AB)",
        "TDS role of Deccan Civil Contractors saved.",
    );
}

#[test]
fn a_buyers_206cca_answer_is_asked_and_saved() {
    asked_and_saved(
        "s27_non_filer_buyer.ledgerly",
        true,
        "Mula Scrap Traders",
        "Specified person in 2024-25 (s.206CCA)",
        "TCS role of Mula Scrap Traders saved.",
    );
}
