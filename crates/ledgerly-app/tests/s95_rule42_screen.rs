//! S95: the Rule 42 screen, opened from GSTR-3B with Alt+R (mock `gst.rule42-month` and
//! `gst.rule42-year`), over the sample company. Not built or run when written.
//!
//! Provenance: `derived`.
//! * The sample books have no exempt or nil-rated sale in November 2026 (its seed,
//!   `crates/ledgerly-sample/assets/godavari.toml`, gives every sales ledger "Taxable"), so E is
//!   nil, E / F x C2 is nil in each head, and the report says there is nothing to reverse
//!   (CGST Rules rule 42(1)(i): D1 = E / F x C2).
//! * The sample's integrated tax credit of the month is 29,520.00 (the two unpaid bills, see
//!   `s23_unpaid_bills_screen.rs`), so 100.00 marked for taxable supplies only is within it.
//! * Rule 42(2): the year of 1 November 2026 is 2026-27; its September return after the year ends
//!   is the one of September 2027, whose last day is 30 September 2027.
//! * The sample's purchase PB/0118 of 28 September 2026 has no HSN/SAC, so September cannot be
//!   worked out and neither can a year that holds it. The tests that show the year start the
//!   registration on 1 November 2026: the seven months before it (April to October) are left
//!   out, and the five from November to March are worked out.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, GstFiling};
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::screens::rule42::{Rule42Feed, Rule42Screen, View};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Gstin, Outcome, Paise, Period, StateCode};
use time::macros::date;
use time::{Date, OffsetDateTime};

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

fn app() -> (tempfile::TempDir, AppCtx) {
    app_on(Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
}

fn app_on(clock: Clock) -> (tempfile::TempDir, AppCtx) {
    app_registered(clock, None)
}

/// The sample company on `clock`, registered from 1 November 2026: every month of its year that
/// the registration covers can be worked out.
fn app_from_november(clock: Clock) -> (tempfile::TempDir, AppCtx) {
    app_registered(clock, Some(date!(2026 - 11 - 01)))
}

fn app_registered(clock: Clock, from: Option<Date>) -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let mut api: Api = ledgerly_sample::create(&dir.path().join("s.ledgerly"), clock).unwrap();
    if let Some(from) = from {
        let mut company = match api.books().unwrap() {
            Outcome::Value(b) => b.company.clone(),
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        for registration in &mut company.registrations {
            registration.effective_from = from;
        }
        assert!(matches!(
            api.alter_company(&company),
            Ok(Outcome::Value(()))
        ));
    }
    assert!(matches!(
        api.set_gst_filing(GstFiling::Monthly),
        Ok(Outcome::Value(()))
    ));
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let ctx = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    };
    (dir, ctx)
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn screen() -> Rule42Screen {
    Rule42Screen::new(gstin(), StateCode::new(27).unwrap(), november())
}

/// One frame with `events`; what it painted.
fn frame(s: &mut Rule42Screen, app: &mut AppCtx, events: Vec<Event>) -> Vec<String> {
    frame_in(&egui::Context::default(), s, app, events)
}

/// As [`frame`], in `ctx`: the keyboard stays where it was from one frame to the next.
fn frame_in(
    ctx: &egui::Context,
    s: &mut Rule42Screen,
    app: &mut AppCtx,
    events: Vec<Event>,
) -> Vec<String> {
    let input = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, app);
    });
    let painted = texts(&out.shapes);
    out.drop_without_applying_deltas();
    painted
}

/// Frames until the screen has an answer and no call is out.
fn settle(s: &mut Rule42Screen, app: &mut AppCtx) -> Vec<String> {
    let mut painted = Vec::new();
    for _ in 0..1000 {
        painted = frame(s, app, Vec::new());
        if !s.is_busy() && !matches!(s.feed(), Rule42Feed::Loading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn press(k: Key) -> Event {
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
fn the_month_with_no_exempt_sale_says_there_is_nothing_to_reverse() {
    let (_dir, mut ctx) = app();
    let mut s = screen();
    let painted = settle(&mut s, &mut ctx);
    for text in [
        "Reversal for the period",
        "T: all input credit",
        "D1: exempt share, E / F of C2",
        "To reverse: T1 + T2 + D1 + D2",
        "There is no exempt supply in this period, so nothing is reversed for exempt supplies.",
        "There is nothing to reverse.",
        "No credit is marked as used for one purpose only",
    ] {
        assert!(has(&painted, text), "{text:?} not in {painted:?}");
    }
    match s.feed() {
        Rule42Feed::Month(m) => {
            assert_eq!(m.exempt_turnover, Paise::ZERO);
            assert_eq!(m.steps.reversal, ledgerly_api::Gstr3bTaxAmounts::default());
        }
        other @ (Rule42Feed::Loading
        | Rule42Feed::Year(_)
        | Rule42Feed::Unsupported(_)
        | Rule42Feed::Failed(_)) => panic!("{other:?}"),
    }
}

#[test]
fn marks_typed_in_the_form_are_kept_and_change_the_working() {
    let (_dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    assert!(!s.form_open());
    frame(&mut s, &mut ctx, vec![press(Key::E)]);
    assert!(s.form_open());
    // Row 2 is T4 (taxable supplies only), head 0 the integrated tax.
    s.type_in(2, 0, "100.00");
    s.save_form();
    assert!(!s.form_open());
    let painted = settle(&mut s, &mut ctx);
    match s.feed() {
        Rule42Feed::Month(m) => {
            assert_eq!(m.marks.taxable_only.integrated, Paise::new(10_000));
            assert!(!m.notes.contains(&ledgerly_api::Rule42Note::NothingMarked));
        }
        other @ (Rule42Feed::Loading
        | Rule42Feed::Year(_)
        | Rule42Feed::Unsupported(_)
        | Rule42Feed::Failed(_)) => panic!("{other:?} {painted:?}"),
    }
    assert!(!has(
        &painted,
        "No credit is marked as used for one purpose only"
    ));
}

#[test]
fn a_mark_that_is_not_an_amount_keeps_the_form_open_and_says_so() {
    let (_dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    s.open_form();
    s.type_in(0, 1, "abc");
    s.save_form();
    assert!(s.form_open());
    let painted = frame(&mut s, &mut ctx, Vec::new());
    assert!(
        has(&painted, "An amount is not a number. Type it as 1,000.00."),
        "{painted:?}"
    );
}

#[test]
fn y_shows_the_year_with_each_return_period_and_the_last_day() {
    let (_dir, mut ctx) = app_from_november(Clock::Fixed(OffsetDateTime::UNIX_EPOCH));
    let mut s = screen();
    settle(&mut s, &mut ctx);
    frame(&mut s, &mut ctx, vec![press(Key::Y)]);
    assert_eq!(s.view(), View::Year);
    let painted = settle(&mut s, &mut ctx);
    match s.feed() {
        Rule42Feed::Year(y) => {
            assert_eq!(y.rows.len(), 5);
            assert_eq!(y.left_out.len(), 7);
            assert_eq!(y.annual.last_return_period.to(), date!(2027 - 09 - 30));
            // The sample's clock is at the start of 1970: the year has not ended.
            assert!(y.in_progress);
        }
        other @ (Rule42Feed::Loading
        | Rule42Feed::Month(_)
        | Rule42Feed::Unsupported(_)
        | Rule42Feed::Failed(_)) => panic!("{other:?} {painted:?}"),
    }
    assert!(has(&painted, "The year's credit worked out again"));
    assert!(has(&painted, "Each return period of the year"));
    assert!(has(&painted, "The year has not ended."));
    assert!(!has(&painted, "Nothing more to do."));
    // Back to the month with Y again.
    frame(&mut s, &mut ctx, vec![press(Key::Y)]);
    assert_eq!(s.view(), View::Month);
}

#[test]
fn alt_r_on_gstr3b_opens_the_rule_42_screen_once_a_return_is_loaded() {
    let tr = ledgerly_app::i18n::Tr::default();
    let alt_r = Event::Key {
        key: Key::R,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    let mut gst = GstScreen::new("November 2026", Some(gstin()));
    gst.switch_tab(GstTab::Gstr3b);
    // No return asked for yet: the key does nothing, and is not offered.
    assert!(!gst.keys(&tr).iter().any(|k| k.keys == "Alt+R"));
    assert!(matches!(
        gst_frame(&mut gst, vec![alt_r.clone()]),
        ScreenAction::Stay
    ));
    gst.request_load(gstin(), november());
    assert!(gst.keys(&tr).iter().any(|k| k.keys == "Alt+R"));
    match gst_frame(&mut gst, vec![alt_r]) {
        ScreenAction::Push(screen) => {
            assert_eq!(screen.title(&tr), "Rule 42");
            assert_eq!(
                screen.page_title(&tr),
                "Credit for exempt and shared inputs"
            );
        }
        ScreenAction::Stay => panic!("Stay"),
        ScreenAction::Replace(_) => panic!("Replace"),
        ScreenAction::Pop => panic!("Pop"),
    }
}

fn gst_frame(gst: &mut GstScreen, events: Vec<Event>) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: None,
        api: None,
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    };
    let mut action = ScreenAction::Stay;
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
fn a_year_that_has_ended_shows_the_advice() {
    // On 5 Oct 2027 the year 2026-27 is over. The sample has no exempt supply, so the months'
    // reversals (none) match the year's figure (nil).
    let (_dir, mut ctx) =
        app_from_november(Clock::Fixed(date!(2027 - 10 - 05).midnight().assume_utc()));
    let mut s = screen();
    settle(&mut s, &mut ctx);
    frame(&mut s, &mut ctx, vec![press(Key::Y)]);
    let painted = settle(&mut s, &mut ctx);
    assert!(!has(&painted, "The year has not ended."), "{painted:?}");
    assert!(has(&painted, "Nothing more to do."), "{painted:?}");
}

#[test]
fn a_year_with_a_month_that_cannot_be_worked_out_names_the_voucher() {
    // SI/0350 of 28 August 2026, an opening bill, is a taxable sale posted with no tax line, which
    // refuses its month since round s111 (Rule 46(l) and (m): a tax invoice states the tax). It is
    // before PB/0118 of 28 September, which has no HSN/SAC and was the first one until then. August
    // is refused, so the year is too.
    let (_dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    frame(&mut s, &mut ctx, vec![press(Key::Y)]);
    let painted = settle(&mut s, &mut ctx);
    assert!(matches!(s.feed(), Rule42Feed::Unsupported(_)));
    assert!(has(&painted, "SI/0350"), "{painted:?}");
}

fn text(t: &str) -> Event {
    Event::Text(t.to_owned())
}

fn key_with(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn the_marks_form_takes_the_keyboard_and_walks_with_enter() {
    // The first field (T1, integrated tax) has the keyboard when the form opens: "5.00" goes
    // there. Enter moves one field on: central, State and cess of T1, then the integrated tax of
    // T2, which takes "7.00" (the month's only credit is integrated tax). Ctrl+A keeps both.
    let (_dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    let egui_ctx = egui::Context::default();
    for events in [
        vec![press(Key::E)],
        Vec::new(),
        Vec::new(),
        vec![text("5.00")],
        vec![press(Key::Enter)],
        Vec::new(),
        vec![press(Key::Enter)],
        Vec::new(),
        vec![press(Key::Enter)],
        Vec::new(),
        vec![press(Key::Enter)],
        Vec::new(),
        vec![text("7.00")],
        vec![key_with(Key::A, Modifiers::COMMAND)],
    ] {
        frame_in(&egui_ctx, &mut s, &mut ctx, events);
    }
    assert!(!s.form_open());
    settle(&mut s, &mut ctx);
    match s.feed() {
        Rule42Feed::Month(m) => {
            assert_eq!(m.marks.non_business.integrated, Paise::new(500));
            assert_eq!(m.marks.non_business.central, Paise::ZERO);
            assert_eq!(m.marks.exempt_only.integrated, Paise::new(700));
        }
        other @ (Rule42Feed::Loading
        | Rule42Feed::Year(_)
        | Rule42Feed::Unsupported(_)
        | Rule42Feed::Failed(_)) => panic!("{other:?}"),
    }
}

#[test]
fn ctrl_e_asks_where_to_save_and_writes_the_text() {
    let (dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    let target = dir.path().join("rule42.txt");
    ledgerly_app::ui::dialogs::script_save_file(target.clone());
    let painted = {
        frame(&mut s, &mut ctx, vec![key_with(Key::E, Modifiers::COMMAND)]);
        frame(&mut s, &mut ctx, Vec::new())
    };
    assert!(has(&painted, "Saved "), "{painted:?}");
    let written = std::fs::read_to_string(&target).unwrap();
    assert!(
        written.contains("E exempt supplies\tvalue\t0.00"),
        "{written}"
    );
    assert!(
        written.contains("to reverse T1+T2+D1+D2\tcentral tax\t0.00"),
        "{written}"
    );
}

#[test]
fn the_form_opens_with_the_kept_marks_when_they_make_the_working_refuse() {
    // T4 of 10,00,000.00 is above the sample's credit of the month, so the working refuses. The
    // form then holds what was kept: typing 100.00 over that one amount leaves T1 as it was.
    let (_dir, mut ctx) = app();
    let mut s = screen();
    settle(&mut s, &mut ctx);
    s.open_form();
    s.type_in(0, 0, "5.00");
    s.type_in(2, 0, "1000000.00");
    s.save_form();
    settle(&mut s, &mut ctx);
    assert!(matches!(s.feed(), Rule42Feed::Unsupported(_)));
    s.open_form();
    assert!(s.form_open());
    s.type_in(2, 0, "100.00");
    s.save_form();
    settle(&mut s, &mut ctx);
    match s.feed() {
        Rule42Feed::Month(m) => {
            assert_eq!(m.marks.non_business.integrated, Paise::new(500));
            assert_eq!(m.marks.taxable_only.integrated, Paise::new(10_000));
        }
        other @ (Rule42Feed::Loading
        | Rule42Feed::Year(_)
        | Rule42Feed::Unsupported(_)
        | Rule42Feed::Failed(_)) => panic!("{other:?}"),
    }
}
