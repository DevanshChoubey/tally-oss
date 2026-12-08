//! S60: the TDS role form also asks whether a deductee was a specified person (s.206AB) in
//! 2023-24 (mock `tds.role`, design/mock-v2/index.html `SCREENS.tds`): not answered, no or yes.
//! TDS on payments to residents is built from 1-4-2023, and a 2023-24 entry with such a party is
//! refused until that year is answered. Round s61 built TCS for 2023-24, so the buyer form asks
//! the same under s.206CCA. The 2024-25 answer is kept as it was.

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

const HINT_2023_24: &str = "For entries from 1-4-2023 to 31-3-2024. Its 2023-24 entries are \
                            refused until this is answered.";

const LABEL_2023_24: &str = "Specified person in 2023-24 (s.206AB)";

#[test]
fn a_deductees_2023_24_answer_is_asked_and_saved_apart_from_2024_25() {
    let mut app = app(file("s60_non_filer_2023_24.ledgerly"));
    let ledger = "Deccan Civil Contractors";
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, false, ledger);
    for text in [LABEL_2023_24, HINT_2023_24] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.non_filer_2023_24, None);
    f.pick.non_filer_2023_24 = Some(true);
    f.pick.non_filer = Some(false);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some("TDS role of Deccan Civil Contractors saved.")
    );
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, false, ledger);
    let pick = &again.role_form().unwrap().pick;
    assert_eq!(pick.non_filer_2023_24, Some(true));
    assert_eq!(pick.non_filer, Some(false));
    // "Not answered" clears the 2023-24 answer and leaves 2024-25's.
    again.role_form_mut().unwrap().pick.non_filer_2023_24 = None;
    settle(&mut again, &mut app, &[ctrl(Key::A)]);
    let mut third = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut third, &mut app, false, ledger);
    let pick = &third.role_form().unwrap().pick;
    assert_eq!(pick.non_filer_2023_24, None);
    assert_eq!(pick.non_filer, Some(false));
}

#[test]
fn a_buyers_2023_24_answer_is_asked_and_saved_apart_from_2024_25() {
    // Round s61 built TCS for 2023-24, so the buyer form asks s.206CCA for that year too.
    let mut app = app(file("s60_non_filer_2023_24_buyer.ledgerly"));
    let ledger = "Mula Scrap Traders";
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, true, ledger);
    for text in [
        "Specified person in 2024-25 (s.206CCA)",
        "Specified person in 2023-24 (s.206CCA)",
        HINT_2023_24,
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    assert!(!has(&painted, LABEL_2023_24), "{painted:?}");
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.non_filer_2023_24, None);
    f.pick.non_filer_2023_24 = Some(true);
    f.pick.non_filer = Some(false);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, true, ledger);
    let pick = &again.role_form().unwrap().pick;
    assert_eq!(pick.non_filer_2023_24, Some(true));
    assert_eq!(pick.non_filer, Some(false));
}
