//! S26 cp8: the company features of payroll on the payroll screen (mock
//! `payroll.not-maintained`, `payroll.features`, `payroll.features-refused` and
//! `payroll.statutory-off`, design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived from <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>
//! (read 2026-11-30): F11 (Company Features) has "Maintain Payroll" and "Enable Payroll
//! Statutory", each Yes or No; the statutory features are PF, ESI, NPS, professional tax and
//! income tax. The payroll sample (crates/ledgerly-sample/src/payroll.rs) has nine pay heads of a
//! statutory pay type, named below by hand from that file; the masters-only sample has none.
//! The refusals' words are the API's, pinned with their source by
//! crates/ledgerly-api/tests/s26_payroll_features.rs.
//!
//! Test first: with the screen reading every company as maintaining payroll, F11's Ctrl+A doing
//! nothing, the statutory pick offering every statutory type and no note on the settings kind,
//! `cargo nextest run -p ledgerly-app --test s26_payroll_features_screen` failed all 3 tests on
//! their assertions, `$TMPDIR/cp8-fail-7.log`.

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
use ledgerly_api::payroll::masters::PayrollFeatures;
use ledgerly_app::screens::payroll::{
    FeatureField, HeadPick, PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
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

/// The payroll sample (`full`) or its masters-only start, with the switches `features`.
fn file(name: &str, full: bool, features: PayrollFeatures) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = if full {
        ledgerly_sample::payroll::create_payroll(&path, clock).unwrap()
    } else {
        ledgerly_sample::payroll::create_payroll_masters(&path, clock).unwrap()
    };
    assert_eq!(
        api.set_payroll_features(&features).unwrap(),
        Outcome::Value(())
    );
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
/// the screen is settled again. Returns what the last frame painted.
fn settle(screen: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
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
            let _action: ScreenAction = screen.ui(ui, app);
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

fn assert_all(painted: &[String], wanted: &[&str]) {
    for text in wanted {
        assert!(has(painted, text), "no \"{text}\" in {painted:?}");
    }
}

const ON: PayrollFeatures = PayrollFeatures {
    maintain: true,
    statutory: true,
};

#[test]
fn a_company_without_payroll_says_so_and_f11_turns_it_on() {
    let mut app = app(file(
        "s26_features_off.ledgerly",
        true,
        PayrollFeatures {
            maintain: false,
            statutory: true,
        },
    ));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(
        matches!(s.feed(), PayrollFeed::NotMaintained { .. }),
        "{:?}",
        s.feed()
    );
    assert_all(
        &painted,
        &[
            "Not shown: payroll is not maintained for the company (F11: Maintain Payroll is No). \
             Every payroll master and voucher is kept.",
            "Turning payroll on",
        ],
    );
    // Only Esc and F11 act: the tab keys do nothing.
    settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert!(matches!(s.feed(), PayrollFeed::NotMaintained { .. }));

    let painted = settle(&mut s, &mut app, &[plain(Key::F11)]);
    let form = s.features_form().cloned();
    assert!(form.is_some(), "F11 opened no form");
    let form = form.unwrap();
    assert_eq!(form.field, FeatureField::Maintain);
    assert!(!form.draft.maintain);
    assert_all(
        &painted,
        &[
            "Company features: payroll",
            "Maintain Payroll",
            "Enable Payroll Statutory",
            "No",
            "Yes",
        ],
    );
    settle(&mut s, &mut app, &[plain(Key::Space)]);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: company features"));
    assert!(s.features_form().is_none(), "the form stayed open");
    settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::Ready(_)), "{:?}", s.feed());
}

#[test]
fn statutory_is_not_turned_off_while_the_samples_statutory_heads_are_kept() {
    let mut app = app(file("s26_features_refused.ledgerly", true, ON));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::F11)]);
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    settle(&mut s, &mut app, &[plain(Key::Space)]);
    assert_eq!(
        s.features_form().map(|f| f.draft),
        Some(PayrollFeatures {
            maintain: true,
            statutory: false,
        })
    );
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(
        s.notice(),
        Some(
            "Not saved: Enable Payroll Statutory: these pay heads have a statutory pay type: \
             EDLI Contribution, Employee ESI @ 0.75%, Employee PF @ 12%, Employer EPF, \
             Employer EPS @ 8.33%, Employer ESI @ 3.25%, PF Admin Charges, Professional Tax, \
             TDS on Salary; alter or delete them first"
        )
    );
    assert!(s.features_form().is_some(), "a refused form was closed");
}

#[test]
fn with_statutory_off_the_settings_and_statutory_types_are_not_offered() {
    let mut app = app(file(
        "s26_features_statutory_off.ledgerly",
        false,
        PayrollFeatures {
            maintain: true,
            statutory: false,
        },
    ));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::Ready(_)), "{:?}", s.feed());
    let mut painted = settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    for _ in 0..PayMasterKind::ALL.len() {
        if s.masters().kind() == PayMasterKind::Settings {
            break;
        }
        painted = settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    }
    assert_eq!(s.masters().kind(), PayMasterKind::Settings);
    assert!(
        has(
            &painted,
            "Not offered: payroll statutory is off for the company (F11: Enable Payroll \
             Statutory is No), so the PF, ESI, NPS, professional tax and income tax settings \
             are not offered. Any recorded before are kept."
        ),
        "{painted:?}"
    );
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(s.masters().settings().is_none(), "a settings form opened");

    for _ in 0..PayMasterKind::ALL.len() {
        if s.masters().kind() == PayMasterKind::PayHeads {
            break;
        }
        settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    }
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(s.masters().pay_head().is_some(), "Alt+C opened no form");
    s.open_head_pick(HeadPick::Statutory);
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "Not Applicable"), "{painted:?}");
    for stat in [
        "PF Account (A/c No. 1)",
        "EPS Account (A/c No. 10)",
        "EDLI Contribution (A/c No. 21)",
        "Admin Charges (A/c No. 2)",
        "Employee State Insurance",
        "National Pension Scheme (Tier I)",
        "National Pension Scheme (Tier II)",
    ] {
        assert!(!has(&painted, stat), "{stat} offered: {painted:?}");
    }
}
