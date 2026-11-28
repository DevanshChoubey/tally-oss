//! S23: the GST returns screen of a composition company shows CMP-08 (mock `gst.cmp08` and
//! `gst.cmp08-no-category`, design/mock-v2/index.html `cmp08Screen`).
//!
//! Provenance: `derived` by hand in each test from:
//! * Rule 62(1)(i), CGST Rules: CMP-08 "for each quarter ... till the 18th day of the month
//!   succeeding such quarter" (taxinformation.cbic.gov.in, read 2026-11-28); quarters of the
//!   financial year start in April, July, October and January.
//! * CGST Rules rule 7 sl.1 and Maharashtra GST Rules rule 7 sl.1: half per cent central and half
//!   per cent State tax on a manufacturer's turnover in the State; CGST Act s.170: rounded off to
//!   the nearest rupee. The composition sample's quarter: 1,18,400.00 + 86,950.00 + 42,200.00 -
//!   3,200.00 = 2,44,350.00; 0.5% = 1,221.75, rounded to 1,222.00 for each.
//! * FORM GST CMP-02 (Notification 05/2026-Central Tax para 25): the category is the taxpayer's
//!   declaration, so with none recorded the screen asks for it and shows no figure.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, CompositionCategory};
use ledgerly_app::screens::cmp08::{
    Cmp08Feed, Cmp08Screen, cmp08_screen, last_ended_quarter, quarter_back,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;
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

/// The composition sample in a new file, with or without its category recorded.
fn sample(dir: &std::path::Path, category: bool) -> Api {
    let path = dir.join("sahyadri.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    if category {
        ledgerly_sample::composition::create_composition(&path, clock).unwrap()
    } else {
        ledgerly_sample::composition::create_composition_without_category(&path, clock).unwrap()
    }
}

/// Runs frames until the screen has an answer. `events` go in the first frame after that, and
/// frames run on until the screen has answered again. Returns what the last frame painted.
fn settle(screen: &mut Cmp08Screen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..1000 {
        let send = !delivered && !matches!(screen.feed(), Cmp08Feed::Loading);
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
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
        if delivered && !matches!(screen.feed(), Cmp08Feed::Loading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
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
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    }
}

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn the_screen_opens_on_the_last_quarter_that_has_ended() {
    // 21 Nov 2026 is in the October quarter, so the last ended is July to September.
    assert_eq!(
        last_ended_quarter(date!(2026 - 11 - 21)).unwrap(),
        date!(2026 - 07 - 01)
    );
    // 15 Jan 2027 is in the January quarter: the last ended is October to December 2026.
    assert_eq!(
        last_ended_quarter(date!(2027 - 01 - 15)).unwrap(),
        date!(2026 - 10 - 01)
    );
    // 1 Apr 2026 starts a quarter; the last ended is January to March 2026.
    assert_eq!(
        last_ended_quarter(date!(2026 - 04 - 01)).unwrap(),
        date!(2026 - 01 - 01)
    );
    assert_eq!(
        quarter_back(date!(2026 - 01 - 01), 1).unwrap(),
        date!(2025 - 10 - 01)
    );
}

#[test]
fn a_regular_company_gets_no_cmp08_screen() {
    // CMP-08 is furnished by a person paying tax under s.10 only.
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), true);
    let mut books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert!(
        cmp08_screen(&books, date!(2026 - 11 - 21))
            .unwrap()
            .is_some()
    );
    for r in &mut books.company.registrations {
        r.composition = false;
    }
    assert!(
        cmp08_screen(&books, date!(2026 - 11 - 21))
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_working_shows_the_engines_rounded_tax_and_the_due_date() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), true));
    let books = app.books.clone().unwrap();
    let mut screen = cmp08_screen(&books, date!(2026 - 11 - 21))
        .unwrap()
        .unwrap();
    let painted = settle(&mut screen, &mut app, &[]);
    assert!(
        matches!(screen.feed(), Cmp08Feed::Working(_)),
        "{:?}",
        screen.feed()
    );
    for want in [
        "2,44,350.00",
        "1,222.00",
        "3 Tax payable (1+2)",
        "Manufacturer",
        "Jul to Sep 2026",
    ] {
        assert!(
            painted.iter().any(|t| t == want),
            "{want} not in {painted:?}"
        );
    }
    // The figure 1,222.00 is painted for central and State tax on rows 1 and 3.
    assert_eq!(painted.iter().filter(|t| *t == "1,222.00").count(), 4);
    assert!(
        painted.iter().any(|t| t.contains("Due by 18 Oct 2026")),
        "{painted:?}"
    );
}

#[test]
fn with_no_category_the_screen_asks_for_it_and_records_the_one_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), false));
    let books = app.books.clone().unwrap();
    let mut screen = cmp08_screen(&books, date!(2026 - 11 - 21))
        .unwrap()
        .unwrap();
    let painted = settle(&mut screen, &mut app, &[]);
    assert_eq!(screen.feed(), &Cmp08Feed::NoCategory);
    assert!(
        painted
            .iter()
            .any(|t| t == "Which composition category did you declare?"),
        "{painted:?}"
    );
    assert!(!painted.iter().any(|t| t == "1,222.00"), "{painted:?}");
    // 3 chooses Other supplier, Enter records it: half per cent each on the taxable turnover,
    // the same 2,44,350.00 here, so 1,222.00 each again, under the Other supplier card.
    let painted = settle(&mut screen, &mut app, &[key(Key::Num3), key(Key::Enter)]);
    assert!(
        matches!(screen.feed(), Cmp08Feed::Working(_)),
        "{:?}",
        screen.feed()
    );
    assert!(painted.iter().any(|t| t == "Other supplier"), "{painted:?}");
    assert_eq!(painted.iter().filter(|t| *t == "1,222.00").count(), 4);
    // The worker's thread ends when the context is dropped; the file then reopens.
    drop(app);
    let api = Api::open(&dir.path().join("sahyadri.ledgerly")).unwrap();
    assert_eq!(
        api.composition_category().unwrap(),
        Outcome::Value(Some(CompositionCategory::OtherSupplier))
    );
}
