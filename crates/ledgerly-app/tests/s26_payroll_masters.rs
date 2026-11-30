//! S26 cp1: the payroll screen's Masters tab (mock `payroll.masters`, `payroll.unit-create`,
//! `payroll.group-create`, `payroll.type-create` and `payroll.master-in-use`,
//! design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! the unit of work Pcs (Pieces, no decimal places); the employee groups Factory and Office, both
//! under Primary; the attendance types Present (Attendance / Leave with Pay) and Absent (Leave
//! without Pay); Ravi Patil and Arjun Rao in Factory; salary details for the Factory group. The
//! fields and their values follow the help pages read 2026-11-30
//! (<https://help.tallysolutions.com/create-payroll-units-tally/>,
//! <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>,
//! <https://help.tallysolutions.com/create-attendance-or-production-types-payroll/>). The in-use
//! refusal's words are the API's (`Api::remove_payroll_master`, whose own test,
//! crates/ledgerly-api/tests/s26_payroll_master_rules.rs, derives them).
//!
//! Test first: with the tab, its strings and its keys in place but `masters_tab::rows` stubbed
//! to list nothing and the save and the delete stubbed to do nothing, the run of
//! `cargo nextest run -p ledgerly-app --test s26_payroll_masters` compiled and failed all 7
//! tests on assertions (`$TMPDIR/cp1-fail-3.log`):
//! - the list: no "Pcs" among the painted texts;
//! - create: `s.notice()` was `None`, not `Some("Saved: Assembly")`;
//! - the three untouched alters: "Ctrl+Enter opened no form" (no cursor row);
//! - in use: `s.masters().asking()` was `None`, not `Some("Factory")`;
//! - the pick list: `s.notice()` was `None` after the pick and Ctrl+A.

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
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_app::screens::payroll::{
    PayMasterDraft, PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab, PickField,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use ledgerly_sample::payroll::FACTORY;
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

/// The screen on the Masters tab, on `kind`.
fn on_kind(name: &str, kind: PayMasterKind) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = app(file(name, true));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let mut painted = settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    while s.masters().kind() != kind {
        let before = s.masters().kind();
        painted = settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
        assert_ne!(
            s.masters().kind(),
            before,
            "Alt+Right did not change the kind"
        );
    }
    (s, app, painted)
}

#[test]
fn the_masters_tab_lists_the_samples_units_groups_and_types() {
    let (mut s, mut app, painted) = on_kind("s26_masters_list.ledgerly", PayMasterKind::Units);
    assert_all(
        &painted,
        &["Masters", "Units (Work)", "Pcs", "Pieces", "Simple"],
    );
    let painted = settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    assert_eq!(s.masters().kind(), PayMasterKind::Groups);
    assert_all(&painted, &["Factory", "Office", "Primary"]);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Factory"));
    let painted = settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    assert_eq!(s.masters().kind(), PayMasterKind::Types);
    assert_all(
        &painted,
        &[
            "Present",
            "Absent",
            "Attendance / Leave with Pay",
            "Leave without Pay",
        ],
    );
    let painted = settle(&mut s, &mut app, &[key(Key::ArrowLeft, Modifiers::ALT)]);
    assert_eq!(s.masters().kind(), PayMasterKind::Groups);
    assert!(has(&painted, "Office"));
}

#[test]
fn an_employee_group_created_through_the_form_is_stored() {
    let (mut s, mut app, _) = on_kind("s26_masters_create.ledgerly", PayMasterKind::Groups);
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(has(&painted, "Employee group creation"), "{painted:?}");
    match &mut s.masters_mut().form_mut().unwrap().draft {
        PayMasterDraft::Group(d) => d.name = "Assembly".to_owned(),
        other @ (PayMasterDraft::Unit(_) | PayMasterDraft::Type(_)) => panic!("{other:?}"),
    }
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Assembly"));
    assert!(s.masters().form().is_none(), "the form stayed open");
    let m = masters(&s);
    let made = m.groups.values().find(|g| g.name == "Assembly").unwrap();
    // provenance: derived. The sample's groups are 1 (Factory) and 2 (Office); the next id is 3.
    assert_eq!(made.id.0, 3);
    assert_eq!(made.under, None);
    assert!(has(&painted, "Assembly"), "{painted:?}");
}

/// Ctrl+Enter on the cursor row of `kind`, then Ctrl+A with nothing changed: the save happens
/// (the form closes and the notice says so) and every master reads back the same.
fn alter_untouched(name: &str, kind: PayMasterKind, saved: &str) {
    let (mut s, mut app, _) = on_kind(name, kind);
    let before = masters(&s);
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(s.masters().form().is_some(), "Ctrl+Enter opened no form");
    assert!(s.masters().form().unwrap().draft.alters());
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some(saved));
    assert!(s.masters().form().is_none(), "the form stayed open");
    assert_eq!(masters(&s), before);
}

#[test]
fn an_untouched_unit_alter_keeps_the_unit() {
    alter_untouched(
        "s26_masters_alter_unit.ledgerly",
        PayMasterKind::Units,
        "Saved: Pcs",
    );
}

#[test]
fn an_untouched_group_alter_keeps_the_group() {
    alter_untouched(
        "s26_masters_alter_group.ledgerly",
        PayMasterKind::Groups,
        "Saved: Factory",
    );
}

#[test]
fn an_untouched_type_alter_keeps_the_type() {
    // The types are listed by name: Absent comes first.
    alter_untouched(
        "s26_masters_alter_type.ledgerly",
        PayMasterKind::Types,
        "Saved: Absent",
    );
}

#[test]
fn deleting_a_group_in_use_shows_the_refusal() {
    let (mut s, mut app, _) = on_kind("s26_masters_in_use.ledgerly", PayMasterKind::Groups);
    let before = masters(&s);
    let painted = settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    assert_eq!(s.masters().asking(), Some("Factory"));
    assert!(
        has(
            &painted,
            "Delete 'Factory'? Press Y to delete, N to keep it."
        ),
        "{painted:?}"
    );
    let painted = settle(&mut s, &mut app, &[plain(Key::Y)]);
    let refusal = "Not deleted: Employee group: Factory is in use: employees Ravi Patil, Arjun Rao; salary details";
    assert_eq!(s.notice(), Some(refusal));
    assert!(has(&painted, refusal), "{painted:?}");
    assert_eq!(masters(&s), before);
}

#[test]
fn the_under_pick_list_chooses_the_parent_group() {
    let (mut s, mut app, _) = on_kind("s26_masters_pick.ledgerly", PayMasterKind::Groups);
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    match &mut s.masters_mut().form_mut().unwrap().draft {
        PayMasterDraft::Group(d) => d.name = "Assembly".to_owned(),
        other @ (PayMasterDraft::Unit(_) | PayMasterDraft::Type(_)) => panic!("{other:?}"),
    }
    s.open_pick(PickField::GroupUnder);
    // The list is Primary, then the groups by name; its cursor starts on Primary.
    assert_eq!(s.masters().pick(), Some((PickField::GroupUnder, 0)));
    // Two frames: egui sizes a floating list unseen on the first frame it is shown.
    let painted = settle(
        &mut s,
        &mut app,
        &[Event::PointerMoved(egui::pos2(1.0, 1.0))],
    );
    assert_all(&painted, &["Under", "Primary", "Factory", "Office"]);
    settle(
        &mut s,
        &mut app,
        &[plain(Key::ArrowDown), plain(Key::Enter)],
    );
    assert_eq!(s.masters().pick(), None);
    match &s.masters().form().unwrap().draft {
        PayMasterDraft::Group(d) => assert_eq!(d.under, Some(FACTORY)),
        other @ (PayMasterDraft::Unit(_) | PayMasterDraft::Type(_)) => panic!("{other:?}"),
    }
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Assembly"));
    let m = masters(&s);
    let made = m.groups.values().find(|g| g.name == "Assembly").unwrap();
    assert_eq!(made.under, Some(FACTORY));
}
