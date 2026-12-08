//! S27: the deductee role form asks the three answers for a party outside India (mock
//! `tds.role`, design/mock-v2/index.html `SCREENS.tds`): the kind of income (s.195; 2025
//! s.393(2) Sl. 17), whether a treaty rate is claimed, and whether the year's sums stay within
//! the first surcharge threshold. They are saved with the role and read only when the party's
//! address is outside India.
//!
//! Seen failing: the test failed with no "Kind of income, party outside India (s.195)" painted
//! before the lists were drawn. Break-checked: with the save passing empty answers, the reopened
//! form's assertion failed.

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

// Round s54: the hint names the surcharge bands now worked out (was: "A treaty rate, or sums
// past ₹50 lakh (₹1 crore for a firm or company), are deducted by hand.").
// Round s58: the hint names the rates of the kinds of income now worked out (the sentence from
// "Interest in foreign currency" to "deducted by hand." is new; the rest is as before).
// Round s59: a non-resident Indian's investment income is worked out (was: "...and 20%
// otherwise; capital gains, winnings and investment income are deducted by hand.").
const HINT: &str = "Read only when the party's address is outside India: its entries are then \
                    deducted under s.195 (s.393(2) from 1-4-2026) and refused until these are \
                    answered. A treaty rate is deducted by hand. Interest in foreign currency, \
                    royalty and fees for technical services are 20% (50% for a foreign company \
                    under an agreement made before 1-4-1976), a dividend 10% under the proviso \
                    and 20% otherwise, a non-resident Indian's investment income 20%; capital \
                    gains and winnings are deducted by hand. Past the first threshold the \
                    band gives the surcharge: 10% or 15% for an individual or HUF up to ₹2 \
                    crore, 12% for a firm past ₹1 crore, 2% or 5% for a company; an individual \
                    past ₹2 crore, and any other payee past the threshold, are deducted by hand.";

#[test]
fn a_deductees_answers_for_a_party_outside_india_are_asked_and_saved() {
    use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
    let mut app = app(file("s27_non_resident_deductee.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, false, "Deccan Civil Contractors");
    for text in [
        "Kind of income, party outside India (s.195)",
        "Other income",
        "Tax treaty rate claimed",
        "Year's sums within the first surcharge threshold",
        HINT,
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let answered = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    };
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.non_resident, NonResidentAnswers::default());
    f.pick.non_resident = answered;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some("TDS role of Deccan Civil Contractors saved.")
    );
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, false, "Deccan Civil Contractors");
    assert_eq!(again.role_form().unwrap().pick.non_resident, answered);
    // "Not answered" clears them again.
    again.role_form_mut().unwrap().pick.non_resident = NonResidentAnswers::default();
    settle(&mut again, &mut app, &[ctrl(Key::A)]);
    let mut third = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut third, &mut app, false, "Deccan Civil Contractors");
    assert_eq!(
        third.role_form().unwrap().pick.non_resident,
        NonResidentAnswers::default()
    );
}

/// Round s54: the band past the first surcharge threshold is asked on the same form and kept
/// (rates in `ledgerly-tds/tests/s54_surcharge_band.rs`).
#[test]
fn the_band_past_the_first_threshold_is_asked_and_saved() {
    use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome, SurchargeBand};
    let mut app = app(file("s54_surcharge_band.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, false, "Deccan Civil Contractors");
    for text in ["Year's sums past the first threshold", "Not answered"] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let answered = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(false),
        past_threshold: Some(SurchargeBand::Over1CroreTo2Crore),
    };
    s.role_form_mut().unwrap().pick.non_resident = answered;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut again, &mut app, false, "Deccan Civil Contractors");
    assert_eq!(again.role_form().unwrap().pick.non_resident, answered);
    assert!(
        has(&painted, "Over ₹1 crore, up to ₹2 crore"),
        "{painted:?}"
    );
}

// Round s58: the Part II lines for interest in foreign currency, royalty, fees for technical
// services and dividends (Finance Acts 2024 (No. 2), 2025 and 2026, First Schedule Part II, read
// 2026-12-08) are offered as kinds of income, mock `tds.role`.
#[test]
fn the_kinds_of_income_worked_out_are_offered_and_a_royalty_answer_is_saved() {
    use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
    let mut app = app(file("s58_non_resident_kinds.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, false, "Deccan Civil Contractors");
    for text in [
        "Interest in foreign currency",
        "Royalty (approved agreement, book or software)",
        "Royalty, agreement before 1-4-1976",
        "Fees for technical services",
        "Fees for technical services, agreement before 1-4-1976",
        "Dividend under the s.115A(1)(a)(A) proviso",
        "Other dividend",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let answered = NonResidentAnswers {
        income: Some(NonResidentIncome::Royalty),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    };
    s.role_form_mut().unwrap().pick.non_resident = answered;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, false, "Deccan Civil Contractors");
    assert_eq!(again.role_form().unwrap().pick.non_resident, answered);
}

/// Round s59: a non-resident Indian's investment income (Part II item 1(b)(i)(A), 20%) is offered
/// in the kind of income list, as the mock's `tds.role` has it, and the answer is saved.
#[test]
fn a_non_resident_indians_investment_income_is_offered_and_saved() {
    use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
    let mut app = app(file("s59_non_resident_investment_income.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open(&mut s, &mut app, false, "Deccan Civil Contractors");
    let text = "Investment income of a non-resident Indian";
    assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    let answered = NonResidentAnswers {
        income: Some(NonResidentIncome::InvestmentIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
        past_threshold: None,
    };
    s.role_form_mut().unwrap().pick.non_resident = answered;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let mut again = TdsScreen::new(date!(2026 - 11 - 21));
    open(&mut again, &mut app, false, "Deccan Civil Contractors");
    assert_eq!(again.role_form().unwrap().pick.non_resident, answered);
}
