//! S23: the unpaid purchase bills screen, opened from GSTR-3B with Alt+U (mock `gst.unpaid-bills`
//! and `gst.unpaid-bills-no-filing`, design/mock-v2/index.html `unpaidScreen`).
//!
//! Provenance: `derived` by hand in each test from:
//! * CGST Act s.16(2) second proviso and CGST Rules Rule 37(1) (CBIC tax information portal,
//!   read 2026-11-27): credit on an invoice not paid within 180 days of its issue is reversed in
//!   GSTR-3B "for the tax period immediately following" the 180 days.
//! * s.16(4) as substituted w.e.f. 1.10.2022: no credit after 30 November following the end of
//!   the financial year, or the annual return if furnished earlier.
//! * The sample's seed (crates/ledgerly-sample/assets/godavari.toml): PB/0141 (supplier's bill
//!   KP/2231) of 8 Nov 2026 from Kaveri Packaging, Karnataka: 64,000.00 + 18% integrated tax
//!   11,520.00 = 75,520.00, nothing paid. 8 Nov 2026 + 180 days = 7 May 2027 (22 days to 30 Nov,
//!   then 31 + 31 + 28 + 31 + 30 = 173 to 30 Apr, 7 more); 6 May on the other count. Both are in
//!   May 2027, so a monthly filer reverses in June 2027. The three opening bills (PB/0118 to
//!   PB/0120) carry no tax line, so they cannot be placed. KP/2205, VL/858 and RP/5398 are paid
//!   in full within days: 3 paid in time. FY 2026-27 ends 31 Mar 2027: limit 30 Nov 2027.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, GstFiling, ReturnCycle};
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::screens::unpaid_bills::{UnpaidBillsScreen, UnpaidFeed};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Gstin, Outcome, StateCode};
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

fn sample(dir: &std::path::Path, filing: Option<GstFiling>) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    if let Some(f) = filing {
        assert!(matches!(api.set_gst_filing(f), Ok(Outcome::Value(()))));
    }
    api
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

fn screen() -> UnpaidBillsScreen {
    // The sample's today.
    screen_on(date!(2026 - 11 - 21))
}

fn screen_on(today: time::Date) -> UnpaidBillsScreen {
    // The sample's GSTIN (godavari.toml [company]) and its state.
    UnpaidBillsScreen::new(
        Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap(),
        StateCode::new(27).unwrap(),
        today,
    )
}

/// Runs frames until the screen has an answer. `events` go in the first frame after that, and
/// frames run on until the screen has answered again. Returns what the last frame painted.
fn settle(screen: &mut UnpaidBillsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..1000 {
        let send = !delivered && !matches!(screen.feed(), UnpaidFeed::Loading);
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
        if delivered && !matches!(screen.feed(), UnpaidFeed::Loading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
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

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|t| t.contains(text))
}

#[test]
fn a_monthly_filer_sees_each_unpaid_bill_and_its_return() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), Some(GstFiling::Monthly)));
    let mut s = screen();
    let painted = settle(&mut s, &mut app, &[]);
    for text in [
        "Unpaid purchase bills",
        "Kaveri Packaging",
        "KP/2231",
        "8 Nov 2026",
        "75,520.00",
        "11,520.00",
        "7 May 2027",
        "June 2027",
        "Not worked out",
        "3 bills with credit were paid in full within 180 days.",
        "until 30 Nov 2027, or the annual return for 2026-27",
    ] {
        assert!(has(&painted, text), "{text:?} not in {painted:?}");
    }
    assert!(!has(
        &painted,
        "Do you file GST returns monthly or quarterly?"
    ));
    assert!(!has(&painted, "Not named"));
}

#[test]
fn with_no_frequency_the_screen_asks_and_m_records_monthly() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), None));
    let mut s = screen();
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(
        &painted,
        "Do you file GST returns monthly or quarterly?"
    ));
    assert!(has(&painted, "Not named"));
    assert!(has(&painted, "75,520.00"));
    assert!(!has(&painted, "June 2027"));
    let painted = settle(&mut s, &mut app, &[key(Key::M)]);
    match s.feed() {
        UnpaidFeed::Working(w) => assert_eq!(w.cycle, Some(ReturnCycle::Monthly)),
        other @ (UnpaidFeed::Loading | UnpaidFeed::Unsupported(_) | UnpaidFeed::Failed(_)) => {
            panic!("{other:?}")
        }
    }
    assert!(has(&painted, "June 2027"), "{painted:?}");
    assert!(!has(
        &painted,
        "Do you file GST returns monthly or quarterly?"
    ));
}

#[test]
fn the_gstr3b_key_bar_offers_alt_u_with_a_registration() {
    // The mock's gstr3b keys: 1 2 3 Tabs, Alt+U Unpaid bills, Esc Back. Derived: with no GSTIN
    // there is no registration to work out, so Alt+U is not offered (w2_gst_look keeps that case).
    let tr = ledgerly_app::i18n::Tr::default();
    let mut s = GstScreen::new(
        "November 2026",
        Some(Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()),
    );
    s.switch_tab(GstTab::Gstr3b);
    let keys: Vec<(String, String)> = s.keys(&tr).into_iter().map(|k| (k.keys, k.label)).collect();
    assert_eq!(
        keys,
        [
            ("1 2 3".to_owned(), "Tabs".to_owned()),
            ("Alt+U".to_owned(), "Unpaid bills".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
}

#[test]
fn after_the_180_days_each_row_shows_its_reversal() {
    // 15 Jun 2027 is after both 180th days (7 May and 19 May 2027). Nothing was paid, so the
    // whole credit is reversed (Rule 37(1): "proportionate to the amount not paid"), in June 2027
    // for a monthly filer. Two bills are due; the mock's gst.unpaid-bills-due.
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), Some(GstFiling::Monthly)));
    let mut s = screen_on(date!(2027 - 06 - 15));
    let painted = settle(&mut s, &mut app, &[]);
    for text in [
        "on 15 Jun 2027",
        "11,520.00 in June 2027",
        "18,000.00 in June 2027",
        "2 bills are due for reversal.",
    ] {
        assert!(has(&painted, text), "{text:?} not in {painted:?}");
    }
    assert!(!has(&painted, "7 May 2027"));
    assert!(!has(&painted, "Nothing is due for reversal yet."));
}

#[test]
fn a_quarterly_filer_reverses_in_the_quarter_after() {
    // Both counts of KP/2231's 180 days (6 and 7 May 2027) fall in the April to June 2027
    // quarter, so the quarter immediately following is July to September 2027. NST/1145 (18 and
    // 19 May) is the same.
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), Some(GstFiling::Quarterly)));
    let mut s = screen();
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "quarterly"), "{painted:?}");
    let quarters = painted
        .iter()
        .filter(|t| t.as_str() == "Jul to Sep 2027")
        .count();
    assert_eq!(quarters, 2, "{painted:?}");
    assert!(!has(&painted, "June 2027"));
}

/// Runs one frame of `gst` with `events` and returns what it asked for.
fn frame(gst: &mut GstScreen, events: Vec<Event>) -> ledgerly_app::ScreenAction {
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: None,
        api: None,
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    };
    let mut action = ledgerly_app::ScreenAction::Stay;
    let input = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        action = gst.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    action
}

#[test]
fn alt_u_on_gstr3b_opens_the_unpaid_bills() {
    // The mock: Alt+U on gstr3b goes to gst.unpaid-bills (index.html key handler). On GSTR-1 the
    // key does nothing.
    let tr = ledgerly_app::i18n::Tr::default();
    let alt_u = Event::Key {
        key: Key::U,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    let gstin = Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap();
    let mut gst = GstScreen::new("November 2026", Some(gstin));
    gst.switch_tab(GstTab::Gstr1);
    assert!(matches!(
        frame(&mut gst, vec![alt_u.clone()]),
        ledgerly_app::ScreenAction::Stay
    ));
    gst.switch_tab(GstTab::Gstr3b);
    match frame(&mut gst, vec![alt_u]) {
        ledgerly_app::ScreenAction::Push(screen) => {
            assert_eq!(screen.title(&tr), "Unpaid bills");
            assert_eq!(screen.page_title(&tr), "Unpaid purchase bills");
        }
        ledgerly_app::ScreenAction::Stay => panic!("Stay"),
        ledgerly_app::ScreenAction::Replace(_) => panic!("Replace"),
        ledgerly_app::ScreenAction::Pop => panic!("Pop"),
    }
}
