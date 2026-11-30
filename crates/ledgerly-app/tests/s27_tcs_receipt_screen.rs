//! S27: the TCS details form asks whether the company is a seller for TCS on the sale of goods
//! in the financial year, and the role form asks whether a buyer's receipts collect it (mock
//! `tds.tcs-details` and `tds.tcs-role`, design/mock-v2/index.html `SCREENS.tds`), for TCS at
//! receipt (1961 s.206C(1H), to 31-3-2025).
//!
//! Seen failing: written before the form fields; each test failed to compile until
//! `DetailsForm::seller` and `RolePick::sale_of_goods` existed, then failed on the missing list
//! labels until they were drawn. The saves were written before the labels, so they were also
//! checked by breaking them (the TCS details saving no seller answer, the role form not passing
//! the buyer's answer): each test failed, and passes with the code restored.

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
use ledgerly_api::tds::masters::ReceiptCollection;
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

fn tcs_details(s: &mut TdsScreen, app: &mut AppCtx) -> Vec<String> {
    settle(s, app, &[]);
    settle(s, app, &[key(Key::T, Modifiers::NONE)]);
    settle(s, app, &[key(Key::Num4, Modifiers::NONE)])
}

/// Opens the TCS role form on Mula Scrap Traders.
fn open_buyer(s: &mut TdsScreen, app: &mut AppCtx) -> Vec<String> {
    tcs_details(s, app);
    let TdsFeed::Ready(data) = s.feed() else {
        panic!("not ready")
    };
    let at = data
        .roles
        .iter()
        .position(|r| r.ledger == "Mula Scrap Traders")
        .unwrap();
    let mut events = vec![down(); at];
    events.push(key(Key::Enter, Modifiers::NONE));
    settle(s, app, &events)
}

#[test]
fn the_seller_answer_is_asked_and_saved() {
    let mut app = app(file("s27_seller_asked.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = tcs_details(&mut s, &mut app);
    for text in [
        "Seller for TCS on sale of goods this financial year",
        "Not answered",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // The TDS answers are not asked for TCS.
    assert!(!has(&painted, "Bank, co-operative bank or post office"));
    assert_eq!(s.details().seller, None);
    s.details_mut().seller = Some(true);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    tcs_details(&mut again, &mut app);
    assert_eq!(again.details().seller, Some(true));
}

#[test]
fn a_buyers_receipt_collection_is_asked_and_saved() {
    let mut app = app(file("s27_receipt_collection.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open_buyer(&mut s, &mut app);
    for text in [
        "Sale of goods, TCS at receipt",
        "Not applicable",
        "Collect at receipt",
        "Buyer deducts TDS",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.sale_of_goods, ReceiptCollection::NotApplicable);
    f.pick.sale_of_goods = ReceiptCollection::Collect;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("TCS role of Mula Scrap Traders saved."));
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open_buyer(&mut again, &mut app);
    assert_eq!(
        again.role_form().unwrap().pick.sale_of_goods,
        ReceiptCollection::Collect
    );
}
