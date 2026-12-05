//! S26 cp2: the payroll settings (mock `payroll.not-set`, `payroll.settings-new`,
//! `payroll.settings-view` and `payroll.settings`, design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! PF rate 12%, PF company code MHSTA0045678000, ESI company code 31000456780001001, professional
//! tax registration 27987654321P, no other registration and no TDS details. The sections and
//! fields follow <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/> (read
//! 2026-11-30). The PF rate refusal's words are the API's (`Api::set_payroll_config`), pinned
//! with their source by crates/ledgerly-api/tests/s26_payroll_settings.rs.
//!
//! Test first: with the form, its strings and its keys in place but the not-set screen's
//! Ctrl+Enter doing nothing and the settings save stubbed to do nothing, the run of
//! `cargo nextest run -p ledgerly-app --test s26_payroll_settings` compiled and failed all 3
//! tests on assertions (`$TMPDIR/cp2-fail-2.log`):
//! - not set: "Ctrl+Enter opened no settings form";
//! - the untouched alter: `s.notice()` was `None`, not `Some("Saved: Payroll settings")`;
//! - 11%: `s.notice()` was `None`, not the API's refusal.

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
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollMasters, PayrollRegistrations};
use ledgerly_app::screens::payroll::{PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, Outcome, Rate};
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

fn assert_all(painted: &[String], wanted: &[&str]) {
    for text in wanted {
        assert!(has(painted, text), "no \"{text}\" in {painted:?}");
    }
}

fn masters(s: &PayrollScreen) -> PayrollMasters {
    match s.feed() {
        PayrollFeed::Ready(d) => d.masters.clone(),
        other @ (PayrollFeed::Loading
        | PayrollFeed::NotSet { .. }
        | PayrollFeed::NotMaintained { .. }
        | PayrollFeed::Failed(_)) => {
            panic!("{other:?}")
        }
    }
}

fn contains(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p.contains(text))
}

/// Every field filled: the sample's numbers and a value for each registration.
fn filled(rate: u8) -> PayrollConfig {
    PayrollConfig {
        pf_rate: Rate(Decimal::from(rate)),
        pf_establishment: "MHSTA0045678000".to_owned(),
        esi_employer_code: "31000456780001001".to_owned(),
        pt_registration: "27987654321P".to_owned(),
        registrations: PayrollRegistrations {
            pf_account_group_code: "MHSTA".to_owned(),
            pf_security_code: "0045678".to_owned(),
            esi_branch_office: "Satara".to_owned(),
            nps_registration: "4000123".to_owned(),
            nps_branch_office: "4000123001".to_owned(),
        },
    }
}

#[test]
fn ctrl_enter_on_a_company_without_settings_opens_the_form_and_saving_stores_them() {
    let mut app = app(file("s26_settings_new.ledgerly", false));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::NotSet { .. }));
    assert!(
        // UX review F-21 (round s29): the empty state's action names the key.
        has(&painted, "Payroll settings") && has(&painted, "Ctrl+Enter"),
        "{painted:?}"
    );
    assert!(!contains(&painted, "ledgerly payroll"), "{painted:?}");
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().settings().is_some(),
        "Ctrl+Enter opened no settings form"
    );
    assert!(!s.masters().settings().unwrap().draft.alters);
    assert_all(
        &painted,
        &[
            "Payroll settings",
            "Provident Fund",
            "Employee State Insurance",
            "National Pension Scheme",
            "Company account group code",
            "Name of ESI branch office",
            "Corporate branch office number",
            "Not recorded: the TAN, deductor type and person responsible are the company's TDS details, recorded on the TDS and TCS screen (Company and ledgers).",
        ],
    );
    {
        let d = &mut s.masters_mut().settings_mut().unwrap().draft;
        d.pf_rate = "12".to_owned();
        d.pf_code = "MHSTA0045678000".to_owned();
        d.pf_account_group = "MHSTA".to_owned();
        d.pf_security = "0045678".to_owned();
        d.esi_code = "31000456780001001".to_owned();
        d.esi_branch = "Satara".to_owned();
        d.nps_registration = "4000123".to_owned();
        d.nps_branch = "4000123001".to_owned();
        d.pt_registration = "27987654321P".to_owned();
    }
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Payroll settings"));
    assert!(s.masters().settings().is_none(), "the form stayed open");
    assert_eq!(masters(&s).config, Some(filled(12)));
}

/// The screen on the Masters tab of a payroll company whose settings are `config`.
fn on_settings(name: &str, config: Option<&PayrollConfig>) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut api = file(name, true);
    if let Some(c) = config {
        assert_eq!(api.set_payroll_config(c).unwrap(), Outcome::Value(()));
    }
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    assert_eq!(s.masters().kind(), PayMasterKind::Settings);
    (s, app, painted)
}

#[test]
fn an_untouched_settings_alter_keeps_every_field() {
    // The sample's settings (no registration), then every field filled.
    for (name, config) in [
        ("s26_settings_alter_sample.ledgerly", None),
        ("s26_settings_alter_filled.ledgerly", Some(filled(10))),
    ] {
        let (mut s, mut app, painted) = on_settings(name, config.as_ref());
        assert_all(
            &painted,
            &["Payroll settings", "PF company code", "MHSTA0045678000"],
        );
        let before = masters(&s);
        let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
        assert!(
            s.masters().settings().is_some(),
            "Ctrl+Enter opened no form"
        );
        assert!(s.masters().settings().unwrap().draft.alters);
        assert!(has(&painted, "Payroll settings alteration"), "{painted:?}");
        settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
        assert_eq!(s.notice(), Some("Saved: Payroll settings"));
        assert!(s.masters().settings().is_none(), "the form stayed open");
        assert_eq!(masters(&s), before);
    }
}

#[test]
fn a_pf_rate_of_eleven_percent_shows_the_apis_refusal() {
    let (mut s, mut app, _) = on_settings("s26_settings_eleven.ledgerly", None);
    let before = masters(&s);
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    s.masters_mut().settings_mut().unwrap().draft.pf_rate = "11".to_owned();
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let refusal = "Not saved: PF rate: the Code on Social Security 2020 s.16(1)(a) sets 10%, or 12% for notified establishments";
    assert_eq!(s.notice(), Some(refusal));
    assert!(has(&painted, refusal), "{painted:?}");
    assert!(
        s.masters().settings().is_some(),
        "the form closed on a refusal"
    );
    assert_eq!(masters(&s), before);
}
