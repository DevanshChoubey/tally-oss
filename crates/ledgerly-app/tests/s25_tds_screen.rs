//! S25: the TDS and TCS screen (mock `tds.outstandings`, `tds.payment`, `tds.return`,
//! `tds.details` and `tds.not-enabled`, design/mock-v2/index.html `SCREENS.tds`).
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 s.393(1) Table Sl. 6(i) and
//! Sl. 6(iii), s.397 and the Income-tax Rules 2026 r.218 (incometaxindia.gov.in, read
//! 2026-11-29), on the TDS sample (crates/ledgerly-sample/src/tds.rs):
//! * pending on 21 Nov 2026: JV/0002 12,000.00 (20%, no PAN, on 60,000; due 7 Oct 2026, 45 days
//!   late) and JV/0004 1,300.00 (2% of 40,000 plus 2% of the 25,000 caught up; due 7 Dec 2026):
//!   13,300.00;
//! * the September deduction paid on 21 Nov 2026 is JV/0002's 12,000.00, which leaves JV/0004's
//!   1,300.00 pending;
//! * the July to September 2026 return is Form 140 (the form for the 2025 Act; the product's
//!   Form 26Q page, help.tallysolutions.com/tally/form-26q/, read 2026-11-29); the consultant has
//!   no PAN, so PANNOTAVBL.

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
use ledgerly_app::screens::tds::{TdsFeed, TdsScreen, TdsTab};
use ledgerly_app::shell::navigate::{self, TDS_KEY};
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

fn file(name: &str, enabled: bool) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    if enabled {
        ledgerly_sample::tds::create_tds(&path, clock).unwrap()
    } else {
        ledgerly_sample::tds::create_tds_not_enabled(&path, clock).unwrap()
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

#[test]
fn the_palette_opens_the_tds_screen() {
    let api = file("s25_tds_palette.ledgerly", true);
    let app = app(api);
    let rows = navigate::screen_entries(app.books.as_ref());
    assert!(rows.iter().any(|e| e.title == "TDS and TCS"));
    let screen = navigate::screen_for_key(TDS_KEY, &app).unwrap().unwrap();
    assert_eq!(screen.title(&app.tr), "TDS and TCS");
}

#[test]
fn outstandings_show_each_pending_deduction_and_the_total() {
    let mut app = app(file("s25_tds_outstandings.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), TdsFeed::Ready(_)), "{:?}", s.feed());
    assert_eq!(s.tab(), TdsTab::Outstandings);
    for text in [
        "JV/0002",
        "Sahil Joshi & Associates",
        "393(1) Sl. 6(iii)",
        "12,000.00",
        "45",
        "JV/0004",
        "1,300.00",
        "Not yet due",
        "13,300.00",
        "Total pending on 21 Nov 2026",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    assert_eq!(
        s.subtitle(&app.tr).as_deref(),
        Some("Indrayani Steel Fabricators \u{b7} TAN PNEI04521K \u{b7} Income-tax Act 2025")
    );
}

#[test]
fn the_return_tab_lists_deductees_challans_and_what_needs_correcting() {
    let mut app = app(file("s25_tds_return.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num3, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Return);
    for text in [
        "Form 140, July to September 2026",
        "ZZZZZ0011Z",
        "PANNOTAVBL",
        "45,000.00",
        "900.00",
        "PY/0001",
        "0510308",
        "00042",
        "Voucher JV/0002: TDS deducted but not paid.",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn the_details_tab_shows_the_deductor_and_the_ledger_roles() {
    let mut app = app(file("s25_tds_details.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Details);
    for text in [
        "PNEI04521K",
        "Meera Patwardhan",
        "Director",
        "Company, firm or other (not individual/HUF)",
        "Deccan Civil Contractors",
        "Deductee",
        "Payments to contractors",
        "TDS duty ledger",
        "Any nature",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn a_company_without_tds_says_so_and_shows_no_figure() {
    let mut app = app(file("s25_tds_not_enabled.ledgerly", false));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(
        matches!(s.feed(), TdsFeed::NotEnabled { .. }),
        "{:?}",
        s.feed()
    );
    assert!(
        painted.iter().any(|p| p.contains("TDS is not set up yet")),
        "{painted:?}"
    );
    // UX review F-21 (round s29): an empty state with the one action, not an error note.
    assert!(painted.iter().any(|p| p == "Record details"), "{painted:?}");
    assert!(painted.iter().any(|p| p == "Ctrl+Enter"), "{painted:?}");
    assert!(!painted.iter().any(|p| p.contains(".00")), "{painted:?}");
}

#[test]
fn the_stat_payment_posts_the_september_deduction_with_its_challan() {
    let mut app = app(file("s25_tds_pay.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Payment);
    // The period defaults to the month of the oldest pending deduction: September 2026.
    assert_eq!(s.form().from, "01-09-2026");
    assert_eq!(s.form().to, "30-09-2026");
    assert!(has(&painted, "Bhima Co-op Bank A/c"), "{painted:?}");
    // Round s32: the payment from the bank names its transaction type before the engine drafts
    // it (mock `tds.payment`).
    "NEFT".clone_into(&mut s.form_mut().mode);
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "12,000.00"), "{painted:?}");
    "0510308".clone_into(&mut s.form_mut().bsr);
    "00057".clone_into(&mut s.form_mut().number);
    "21-11-2026".clone_into(&mut s.form_mut().challan_date);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Stat payment PY/0002 posted: 12,000.00."));
    let painted = settle(&mut s, &mut app, &[key(Key::Num1, Modifiers::NONE)]);
    assert!(has(&painted, "1,300.00"), "{painted:?}");
    assert!(!has(&painted, "13,300.00"), "{painted:?}");
}

/// The bank allocation of the payment's bank line, read on the worker.
fn bank_allocation(app: &AppCtx, number: &'static str) -> Option<ledgerly_model::BankAllocation> {
    let mut ticket = app.api.as_ref().unwrap().run(move |api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books")
        };
        let v = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(number))
            .unwrap()
            .clone();
        v.ledger_lines
            .iter()
            .find_map(|l| l.bank.as_deref().cloned())
    });
    loop {
        match ticket.poll() {
            ledgerly_app::worker::Poll::Ready(r) => return r,
            ledgerly_app::worker::Poll::Pending => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            ledgerly_app::worker::Poll::Taken | ledgerly_app::worker::Poll::Lost => {
                panic!("no answer")
            }
        }
    }
}

/// Round s32 (mocks `tds.payment-no-mode`, `tds.payment`): a stat payment from a bank ledger
/// records its transaction type, Inst No. and Inst date in the bank line's allocation
/// (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06). No fetched page names
/// a default, so the form opens with none, drafts nothing and refuses Ctrl+A until one is typed.
/// Seen failing: the form had no transaction type field (compile error).
#[test]
fn the_stat_payment_asks_the_transaction_type_and_records_it() {
    let mut app = app(file("s32_tds_pay_mode.ledgerly", true));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num2, Modifiers::NONE)]);
    assert_eq!(s.form().mode, "");
    let ask = "Type the transaction type of the payment from the bank: Cheque, NEFT, RTGS, IMPS, \
               UPI, Card or Other.";
    assert!(has(&painted, ask), "{painted:?}");
    assert!(!has(&painted, "12,000.00"), "{painted:?}");
    "0510308".clone_into(&mut s.form_mut().bsr);
    "00057".clone_into(&mut s.form_mut().number);
    "21-11-2026".clone_into(&mut s.form_mut().challan_date);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some(ask));
    "cheque".clone_into(&mut s.form_mut().mode);
    "000117".clone_into(&mut s.form_mut().inst_no);
    "20-11-2026".clone_into(&mut s.form_mut().inst_date);
    let painted = settle(&mut s, &mut app, &[]);
    let painted = if has(&painted, "12,000.00") {
        painted
    } else {
        settle(&mut s, &mut app, &[])
    };
    assert!(has(&painted, "12,000.00"), "{painted:?}");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Stat payment PY/0002 posted: 12,000.00."));
    let bank = bank_allocation(&app, "PY/0002").unwrap();
    assert_eq!(bank.instrument, ledgerly_model::InstrumentKind::Cheque);
    assert_eq!(bank.instrument_number.as_deref(), Some("000117"));
    assert_eq!(bank.instrument_date, Some(date!(2026 - 11 - 20)));
    assert_eq!(bank.bank_date, None);
}
