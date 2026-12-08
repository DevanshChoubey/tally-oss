//! Round s62: the TDS details of a Government office ask what its statement file adds (mock
//! `tds.details-government`): its category, the State of a State one, its ministry, PAO and
//! DDO codes and registration numbers, and its AIN (Forms 26Q, 27Q and 27EQ batch header fields
//! 54 to 61 and 68; tinpan.proteantech.in file formats, read 2026-12-08). An office that deposits
//! by book entry enters its transfer voucher's Form 24G receipt number and DDO serial number on
//! the challan form (mock `tds.challan-book-entry`).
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
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_api::tds::rules::statement::GovernmentCategory;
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
                egui::vec2(1280.0, 4000.0),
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
fn a_government_office_enters_its_statement_fields_and_they_are_saved() {
    let mut app = app(file("s62_government_statement.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert!(!has(&painted, "Government category"), "{painted:?}");
    s.details_mut().office = DeductorOffice::Government;
    let painted = settle(&mut s, &mut app, &[]);
    for text in [
        "Government category",
        "Central Government",
        "Local Authority (State Govt.)",
        "Government's State code",
        "Ministry code",
        "PAO code",
        "DDO registration number",
        "AIN of the PAO, TO or CDDO",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let d = s.details_mut();
    d.government_challan = Some(false);
    d.government.category = Some(GovernmentCategory::State);
    d.government.state = "27".to_owned();
    d.government.pao_code = " PAO0012 ".to_owned();
    d.government.ain = "1000234".to_owned();
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut again, &mut app, &[]);
    let painted = settle(&mut again, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    let g = &again.details().government;
    assert_eq!(g.category, Some(GovernmentCategory::State));
    assert_eq!((g.state.as_str(), g.pao_code.as_str()), ("27", "PAO0012"));
    assert_eq!(g.ain, "1000234");
    assert!(has(&painted, "Maharashtra"), "{painted:?}");
    // Book entry: the challan form asks for the transfer voucher.
    assert!(again.book_entry());
}

#[test]
fn a_bad_government_state_code_is_refused() {
    let mut app = app(file("s62_government_bad_state.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    s.details_mut().office = DeductorOffice::Government;
    s.details_mut().government.state = "40".to_owned();
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some(
            "The Government's State code is the two-digit GST state code, such as 27 for \
             Maharashtra."
        )
    );
}

/// The challan form is drawn while the screen lends its feed out to the tabs, so whether the
/// office deposits by book entry is read from the details being drawn. Seen as the bank challan
/// form on the capture of `tds.challan-book-entry` until round s62 read it so.
#[test]
fn the_challan_form_of_a_book_entry_office_asks_for_its_transfer_voucher() {
    let mut app = app(file("s62_government_book_entry_form.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    s.details_mut().office = DeductorOffice::Government;
    s.details_mut().government_challan = Some(false);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Details saved."));
    settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    "NEFT".clone_into(&mut s.form_mut().mode);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Stat payment PY/0002 posted: 12,000.00."));
    settle(&mut s, &mut app, &[key(Key::Num5, Modifiers::NONE)]);
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
    for text in [
        "Book entry of PY/0002",
        "Form 24G receipt number",
        "DDO serial number",
        "Transfer voucher date",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // The pending table keeps its BSR code column, as the mock does; the form's own fields go.
    for text in [
        "Challan of PY/0002",
        "Digits, from the bank's counterfoil",
        "Cheque/DD No.",
    ] {
        assert!(!has(&painted, text), "\"{text}\" in {painted:?}");
    }
}
