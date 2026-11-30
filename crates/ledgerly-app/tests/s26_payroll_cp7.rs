//! S26 cp7: the payroll screen's pick lists, its process From and To, an employee group created
//! from the employee form's Under list, and Multi Create (mock `payroll.process-dates`,
//! `payroll.pick-employee`, `payroll.pick-month`, `payroll.employee-under-create`,
//! `payroll.group-multi-create`, `payroll.employee-multi-create` and
//! `payroll.multi-create-refused`, design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! groups Factory (1) and Office (2); employees Ravi Patil (1) and Arjun Rao (2) in Factory and
//! Meera Shah (3) in Office; attendance voucher 1 of 31-10-2026 and 2 of 30-11-2026; salary
//! posted for the Office April to October 2026 and for the Factory October and November 2026.
//! The help pages, read 2026-11-30:
//! * <https://help.tallysolutions.com/salary-process-tally/>: the payroll Autofill takes "From
//!   (blank for beginning)" and "To (blank for end)";
//! * <https://help.tallysolutions.com/payroll-create-employees-tally/>: a group can be created
//!   "on the fly" from the employee's Under; Multi Create (Alt+H) has "Under Employee Group",
//!   then per row Employee Name, Under and Date of joining;
//! * <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>: Multi
//!   Create has "Under Employee Group", then per row Name of Employee Group and Under.
//!
//! Test first: see the commit messages and `$TMPDIR/cp7-fail-<n>.log`.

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
use ledgerly_app::screens::payroll::{PayrollFeed, PayrollScreen, PayrollTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use ledgerly_sample::payroll::OFFICE;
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

fn file(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    ledgerly_sample::payroll::create_payroll(&path, clock).unwrap()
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

fn plain(k: Key) -> Event {
    key(k, Modifiers::NONE)
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run until
/// the screen is settled again. Returns what the last frame painted and whether a frame popped.
fn settle_with(
    screen: &mut PayrollScreen,
    app: &mut AppCtx,
    events: &[Event],
) -> (Vec<String>, bool) {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut popped = false;
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            if matches!(screen.ui(ui, app), ScreenAction::Pop) {
                popped = true;
            }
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
    (painted, popped)
}

fn settle(screen: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    settle_with(screen, app, events).0
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn contains(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p.contains(text))
}

/// The screen with the sample read, on `tab`'s key.
fn on(name: &str, tab: Key) -> (PayrollScreen, AppCtx) {
    let mut app = app(file(name));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::Ready(_)), "{:?}", s.feed());
    settle(&mut s, &mut app, &[plain(tab)]);
    (s, app)
}

// ---- Item 6: the process tab's From and To ----

#[test]
fn the_process_tab_shows_from_and_to_and_takes_a_typed_month() {
    let (mut s, mut app) = on("s26_cp7_process_month.ledgerly", Key::Num4);
    assert_eq!(s.tab(), PayrollTab::Process);
    // provenance: derived: the sample's process opens on the Office for November 2026 (no
    // Office salary is posted for it), so From and To are its first and last day.
    let painted = settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    assert!(has(&painted, "From"), "{painted:?}");
    assert!(has(&painted, "To"), "{painted:?}");
    assert_eq!(s.process_dates_mut().from, "01-11-2026");
    assert_eq!(s.process_dates_mut().to, "30-11-2026");
    // provenance: derived: December 2026 is one calendar month; the voucher is dated its To.
    s.process_dates_mut().from = "01-12-2026".to_owned();
    s.process_dates_mut().to = "31-12-2026".to_owned();
    s.fill_process_dates();
    let painted = settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    let sel = s.selection().unwrap();
    assert_eq!(
        sel.process_period,
        (date!(2026 - 12 - 01), date!(2026 - 12 - 31))
    );
    assert_eq!(sel.process_group, Some(OFFICE));
    assert!(
        has(&painted, "Salary, Office, December 2026"),
        "{painted:?}"
    );
    assert!(has(&painted, "31-12-2026"), "{painted:?}");
}

#[test]
fn a_period_that_is_not_a_month_shows_the_engines_refusal_and_no_figure() {
    let (mut s, mut app) = on("s26_cp7_process_part.ledgerly", Key::Num4);
    s.process_dates_mut().from = "01-11-2026".to_owned();
    s.process_dates_mut().to = "15-11-2026".to_owned();
    s.fill_process_dates();
    let painted = settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    assert_eq!(
        s.selection().unwrap().process_period,
        (date!(2026 - 11 - 01), date!(2026 - 11 - 15))
    );
    // provenance: derived: `Api::payroll_draft` documents its refusal of "a period that is not
    // a calendar month" in these words, shown as the tab's "Not shown: {what}: {reason}".
    assert!(
        has(
            &painted,
            "Not shown: Payroll voucher: Ledgerly processes payroll one calendar month at a time"
        ),
        "{painted:?}"
    );
    // provenance: derived: Meera Shah's November net salary (1,42,383.00) and tax (13,867.00)
    // are the whole month's; neither may show for half of it.
    assert!(!contains(&painted, "1,42,383.00"), "{painted:?}");
    assert!(!contains(&painted, "13,867.00"), "{painted:?}");
    assert!(!has(&painted, "Post the salary"), "{painted:?}");
}

#[test]
fn a_blank_or_unreadable_date_is_not_filled() {
    let (mut s, mut app) = on("s26_cp7_process_blank.ledgerly", Key::Num4);
    s.process_dates_mut().from = String::new();
    s.fill_process_dates();
    settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    // provenance: derived: the help's "From (blank for beginning)" does not say which beginning;
    // a blank date is refused with these words (en.toml `payroll.process.blank_date`).
    assert_eq!(
        s.notice(),
        Some("Not filled: From: enter a date as DD-MM-YYYY")
    );
    s.process_dates_mut().from = "01-11-2026".to_owned();
    s.process_dates_mut().to = "31-11-2026".to_owned();
    s.fill_process_dates();
    settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    // provenance: derived: November has 30 days, so 31-11-2026 is not a date.
    assert_eq!(
        s.notice(),
        Some("Not filled: To: '31-11-2026' is not a date (DD-MM-YYYY)")
    );
    assert_eq!(
        s.selection().unwrap().process_period,
        (date!(2026 - 11 - 01), date!(2026 - 11 - 30))
    );
}
