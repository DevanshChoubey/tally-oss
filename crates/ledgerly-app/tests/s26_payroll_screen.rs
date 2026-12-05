//! S26: the payroll screen (mock `payroll.pay-sheet`, `payroll.pay-slip`, `payroll.attendance`,
//! `payroll.process`, `payroll.statutory`, `payroll.income-tax` and `payroll.not-set`,
//! design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, in the mock's PAYCO comment (design/mock-v2/index.html, above
//! `const PAYCO`), from the EPF Scheme para 29 and the EPS 8.33% (S.O. 5109(E)), ESI rule 51
//! (0.75% and 3.25%, rounded up to the rupee), the Maharashtra professional tax schedule (Rs 200
//! a month above Rs 10,000) and the Income-tax Act 2025 s.202 slabs, all read 2026-11-30, on the
//! payroll sample (crates/ledgerly-sample/src/payroll.rs). November 2026 has 30 days.
//! * Factory, November: Ravi Patil present 30 of 30: Basic 12,000.00, HRA 4,000.00, earnings
//!   16,000.00; PF 12% x 12,000 = 1,440.00; ESI 0.75% x 16,000 = 120.00; PT 200.00; deductions
//!   1,760.00; net 14,240.00. Arjun Rao present 27, absent 3: Basic 12,000 x 27/30 = 10,800.00,
//!   HRA 4,000.00, earnings 14,800.00; PF 12% x 10,800 = 1,296.00; ESI 0.75% x 14,800 = 111.00;
//!   PT 200.00; deductions 1,607.00; net 13,193.00. Net 14,240 + 13,193 = 27,433.00; earnings
//!   16,000 + 14,800 = 30,800.00; deductions 1,760 + 1,607 = 3,367.00.
//! * PF: EPS 8.33% x 12,000 = 999.60, 1,000.00 and 8.33% x 10,800 = 899.64, 900.00; EPF
//!   1,440 - 1,000 = 440.00 and 1,296 - 900 = 396.00. Totals: employee 1,440 + 1,296 = 2,736.00;
//!   EPS 1,000 + 900 = 1,900.00; EPF 440 + 396 = 836.00.
//! * ESI employer 3.25% x 16,000 = 520.00 and 3.25% x 14,800 = 481.00 (total 1,001.00);
//!   employee total 120 + 111 = 231.00. PT 200 + 200 = 400.00.
//! * Ravi's slip, October and November (year to date): Basic 24,000.00, earnings 32,000.00, PF
//!   2,880.00, ESI 240.00, PT 400.00, deductions 2,880 + 240 + 400 = 3,520.00, net 28,480.00;
//!   present 31 + 30 = 61 days.
//! * Meera Shah (Office): 1,56,250.00 a month; the year's tax 1,66,400.00 (18,75,000 less 75,000
//!   standard deduction = 18,00,000; slabs 1,60,000; cess 4% 6,400); April to October 13,867.00
//!   each (97,069.00); November (1,66,400 - 97,069) / 5 = 13,866.20, rounded up 13,867.00; net
//!   1,56,250 - 13,867 = 1,42,383.00.
//! * Form 24Q quarter 2 (July to September): three rows of 1,56,250.00 paid and 13,867.00
//!   deducted; tax total 3 x 13,867 = 41,601.00. Form 16 is refused until March 2027 is posted
//!   (`Api::form_16`'s documented refusal: the tax year is not complete for the employee).
//!
//! Test first: with the screen, its palette row and its strings in place but `fetch` stubbed to
//! answer `PayrollFeed::Failed("stub")`, the run of
//! `cargo test -p ledgerly-app --test s26_payroll_screen` compiled and failed 7 of 9 tests:
//! - the pay sheet: `matches!(s.feed(), PayrollFeed::Ready(_))` was false (the feed was
//!   `Failed("stub")`);
//! - Enter on a row: `assert_eq!(s.tab(), PayrollTab::PaySlip)` saw `PaySheet` (no row to open);
//! - attendance: no "Present" among the painted texts, which were only the head, the six tabs and
//!   "stub";
//! - statutory: no "MH/STA/0045678/000/0000001" painted;
//! - income tax: no "Form 24Q, quarter 2 (July to September 2026)" painted;
//! - process: `s.selection()` was `None` after F4 (the `unwrap` in the test failed: no selection
//!   was resolved);
//! - not set: `matches!(s.feed(), PayrollFeed::NotSet { .. })` was false.
//!
//! The palette row and Esc passed, as they need no figure.
//!
//! The cursor rows of the attendance and statutory tabs (the capture flows wait on them) came
//! after: against the screen without them, both tests failed on
//! `assert_eq!(s.cursor_label(&app), Some("Ravi Patil"))`, which saw `Some("Payroll")`.
//!
//! The wage totals (PF wages 12,000 + 10,800 = 22,800.00; ESI and PT wages 30,800.00; 24Q amount
//! paid 3 x 1,56,250 = 4,68,750.00) came with the engine's statement totals
//! (`ledgerly_api::payroll::reports::pf_totals` and the others): before the screen used them,
//! the statutory test failed on no "22,800.00" painted and the income tax test on no
//! "4,68,750.00".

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
use ledgerly_app::shell::navigate::{self, PAYROLL_KEY};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use ledgerly_sample::payroll::{FACTORY, OFFICE, RAVI};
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

fn file(name: &str, set: bool) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    if set {
        ledgerly_sample::payroll::create_payroll(&path, clock).unwrap()
    } else {
        ledgerly_sample::payroll::create_payroll_masters(&path, clock).unwrap()
    }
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

fn assert_all(painted: &[String], wanted: &[&str]) {
    for text in wanted {
        assert!(has(painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn the_palette_opens_the_payroll_screen() {
    let api = file("s26_payroll_palette.ledgerly", true);
    let app = app(api);
    let rows = navigate::screen_entries(app.books.as_ref());
    assert!(rows.iter().any(|e| e.title == "Payroll"));
    let screen = navigate::screen_for_key(PAYROLL_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(screen.title(&app.tr), "Payroll");
}

#[test]
fn the_pay_sheet_opens_on_the_factory_for_november() {
    let mut app = app(file("s26_payroll_sheet.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::Ready(_)), "{:?}", s.feed());
    assert_eq!(s.tab(), PayrollTab::PaySheet);
    let sel = s.selection().unwrap();
    assert_eq!(sel.period, (date!(2026 - 11 - 01), date!(2026 - 11 - 30)));
    assert_eq!(sel.group, Some(FACTORY));
    assert_eq!(sel.employee, Some(RAVI));
    assert_eq!(sel.quarter, 2);
    assert_all(
        &painted,
        &[
            "1 Nov 2026 to 30 Nov 2026 · Factory",
            "Basic Pay",
            "House Rent Allowance",
            "Employee PF @ 12%",
            "Ravi Patil",
            "12,000.00",
            "4,000.00",
            "1,440.00",
            "120.00",
            "200.00",
            "14,240.00",
            "Arjun Rao",
            "10,800.00",
            "1,296.00",
            "111.00",
            "13,193.00",
            "27,433.00",
            "Earnings 30,800.00 · deductions 3,367.00 · from the posted salary vouchers.",
        ],
    );
    assert_eq!(
        s.subtitle(&app.tr).as_deref(),
        Some("Krishna Valley Pump Assembly · PF MHSTA0045678000 · ESI 31000456780001001")
    );
}

#[test]
fn enter_on_a_pay_sheet_row_opens_that_employees_slip() {
    let mut app = app(file("s26_payroll_slip.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(s.tab(), PayrollTab::PaySlip);
    assert_all(
        &painted,
        &[
            "Pay slip, November 2026",
            "Basic Pay",
            "12,000.00",
            "24,000.00",
            "16,000.00",
            "32,000.00",
            "1,440.00",
            "2,880.00",
            "240.00",
            "400.00",
            "1,760.00",
            "3,520.00",
            "14,240.00",
            "28,480.00",
            "Present",
            "30",
            "61",
        ],
    );
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Ravi Patil"));
    // Back on the sheet, J moves to Arjun Rao and Enter opens his slip.
    settle(&mut s, &mut app, &[plain(Key::Num1)]);
    settle(&mut s, &mut app, &[plain(Key::J)]);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Arjun Rao"));
    let painted = settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(s.tab(), PayrollTab::PaySlip);
    assert!(has(&painted, "13,193.00"), "{painted:?}");
    assert!(has(&painted, "27"), "{painted:?}");
}

#[test]
fn the_attendance_tab_lists_days_present_and_absent() {
    let mut app = app(file("s26_payroll_attendance.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num3)]);
    assert_eq!(s.tab(), PayrollTab::Attendance);
    // The highlighted first row, as the capture flow seeks it.
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Ravi Patil"));
    assert_all(
        &painted,
        &[
            "Present",
            "Absent",
            "Ravi Patil",
            "30",
            "Arjun Rao",
            "27",
            "3",
            // 30 + 27 present.
            "57",
        ],
    );
}

#[test]
fn the_statutory_tab_shows_pf_esi_and_professional_tax() {
    let mut app = app(file("s26_payroll_statutory.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num5)]);
    assert_eq!(s.tab(), PayrollTab::Statutory);
    // The highlighted first row, as the capture flow seeks it.
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Ravi Patil"));
    assert_all(
        &painted,
        &[
            "MH/STA/0045678/000/0000001",
            "3100456701",
            "1,440.00",
            "1,296.00",
            "1,000.00",
            "900.00",
            "440.00",
            "396.00",
            "2,736.00",
            "1,900.00",
            "836.00",
            "120.00",
            "111.00",
            "520.00",
            "481.00",
            "231.00",
            "1,001.00",
            "200.00",
            "400.00",
            "22,800.00",
        ],
    );
    // ESI wages and PT gross wages: 16,000 + 14,800 = 30,800.00 each.
    let wages = painted.iter().filter(|p| *p == "30,800.00").count();
    assert_eq!(wages, 2, "{painted:?}");
}

#[test]
fn the_income_tax_tab_lists_24q_and_gives_the_form_16_reason() {
    let mut app = app(file("s26_payroll_income_tax.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num6)]);
    assert_eq!(s.tab(), PayrollTab::IncomeTax);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Meera Shah"));
    assert_all(
        &painted,
        &[
            "Form 24Q, quarter 2 (July to September 2026)",
            "Meera Shah",
            "ZZZZZ0103Z",
            "31 Jul 2026",
            "31 Aug 2026",
            "30 Sep 2026",
            "1,56,250.00",
            "13,867.00",
            "41,601.00",
            "4,68,750.00",
        ],
    );
    let rows = painted.iter().filter(|p| *p == "13,867.00").count();
    assert_eq!(rows, 3, "{painted:?}");
    assert!(
        contains(&painted, "the tax year is not complete for this employee"),
        "{painted:?}"
    );
    // Part B is not shown: the year's tax of 1,66,400.00 is nowhere on screen.
    assert!(!has(&painted, "1,66,400.00"), "{painted:?}");
    // Q steps to quarter 3: October so far.
    let painted = settle(&mut s, &mut app, &[plain(Key::Q)]);
    assert!(
        has(&painted, "Form 24Q, quarter 3 (October to December 2026)"),
        "{painted:?}"
    );
    assert!(has(&painted, "31 Oct 2026"), "{painted:?}");
    assert!(!has(&painted, "31 Jul 2026"), "{painted:?}");
}

#[test]
fn process_fills_the_office_november_salary_and_posting_puts_it_on_the_pay_sheet() {
    let mut app = app(file("s26_payroll_process.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    // Before posting, the Office has no November pay sheet. F4 lists the groups (cp7): Down
    // goes from Factory to Office and Enter chooses it.
    settle(&mut s, &mut app, &[key(Key::F4, Modifiers::NONE)]);
    settle(&mut s, &mut app, &[key(Key::ArrowDown, Modifiers::NONE)]);
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(s.selection().unwrap().group, Some(OFFICE));
    assert!(!has(&painted, "Meera Shah"), "{painted:?}");
    // Ctrl+F4 goes to Process.
    let painted = settle(&mut s, &mut app, &[key(Key::F4, Modifiers::COMMAND)]);
    assert_eq!(s.tab(), PayrollTab::Process);
    assert_all(
        &painted,
        &[
            "Salary, Office, November 2026",
            "Salary",
            "Office",
            "Salary Payable",
            "30-11-2026",
            "Meera Shah",
            "Staff Salary",
            "TDS on Salary",
            "1,56,250.00",
            "13,867.00",
            "1,42,383.00",
        ],
    );
    assert!(contains(&painted, "over 5 months"), "{painted:?}");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(notice.contains("posted"), "{notice}");
    let painted = settle(&mut s, &mut app, &[plain(Key::Num1)]);
    assert_eq!(s.tab(), PayrollTab::PaySheet);
    assert!(has(&painted, "Meera Shah"), "{painted:?}");
    assert!(has(&painted, "1,42,383.00"), "{painted:?}");
}

#[test]
fn a_company_without_payroll_settings_says_so_and_shows_no_figure() {
    let mut app = app(file("s26_payroll_not_set.ledgerly", false));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(
        matches!(s.feed(), PayrollFeed::NotSet { .. }),
        "{:?}",
        s.feed()
    );
    assert!(
        // UX review F-21 (round s29): an empty state with the one action, not an error note.
        contains(&painted, "Payroll is not set up yet"),
        "{painted:?}"
    );
    assert!(has(&painted, "What payroll needs"), "{painted:?}");
    assert!(has(&painted, "Payroll settings"), "{painted:?}");
    assert!(!painted.iter().any(|p| p.contains(".00")), "{painted:?}");
}

#[test]
fn escape_goes_back() {
    let mut app = app(file("s26_payroll_back.ledgerly", true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let (_, popped) = settle_with(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(popped);
}
