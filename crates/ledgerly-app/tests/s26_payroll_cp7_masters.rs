//! S26 cp7: the Masters tab's Alt+C in the employee form's Under list (mock
//! `payroll.employee-under-create`) and Multi Create of employee groups and employees (mock
//! `payroll.group-multi-create`, `payroll.employee-multi-create`, `payroll.multi-create-refused`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! groups Factory (1) and Office (2), so the next group is id 3; employees 1 to 3, so the next is
//! id 4. The help (read 2026-11-30): <https://help.tallysolutions.com/payroll-create-employees-tally/>
//! says a new group can be made "on the fly" while creating an employee; Alt+C in the list is
//! Ledgerly's key for it (the page names none).
//! <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/> gives Multi
//! Create (Alt+H): Under Employee Group (All Items or one group), then Name and Under per row.
//!
//! Test first: see the commit messages and `$TMPDIR/cp7-fail-4.log` onwards.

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
use ledgerly_api::payroll::rules::masters::{
    Employee, EmployeeGroupId, EmployeeId, EsiDetails, PanEntry, PfDetails, TaxRegime,
};
use ledgerly_app::screens::payroll::{
    EmpPick, EmployeeDraft, MultiKind, MultiRow, PayMasterDraft, PayMasterKind, PayrollFeed,
    PayrollScreen, PayrollTab,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use ledgerly_sample::payroll::{FACTORY, OFFICE};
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

/// The screen on the Masters tab, on `kind`, with the file `api`.
fn on_kind(api: Api, kind: PayMasterKind) -> (PayrollScreen, AppCtx) {
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    while s.masters().kind() != kind {
        let before = s.masters().kind();
        settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
        assert_ne!(
            s.masters().kind(),
            before,
            "Alt+Right did not change the kind"
        );
    }
    (s, app)
}

fn draft(s: &mut PayrollScreen) -> &mut EmployeeDraft {
    &mut s.masters_mut().employee_mut().unwrap().draft
}

/// The employee form with its name, joining date and number typed and the Under list open.
fn employee_with_under_open(name: &str) -> (PayrollScreen, AppCtx) {
    let (mut s, mut app) = on_kind(file(name, true), PayMasterKind::Employees);
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().employee().is_some(),
        "Alt+C opened no employee form"
    );
    "Sunita Kale".clone_into(&mut draft(&mut s).name);
    "02-11-2026".clone_into(&mut draft(&mut s).joined);
    "E004".clone_into(&mut draft(&mut s).general.number);
    s.open_employee_pick(EmpPick::Under);
    settle(
        &mut s,
        &mut app,
        &[Event::PointerMoved(egui::pos2(1.0, 1.0))],
    );
    (s, app)
}

// ---- Item 3: Alt+C in the employee form's Under list ----

#[test]
fn alt_c_in_the_under_list_creates_a_group_and_returns_with_it_chosen() {
    let (mut s, mut app) = employee_with_under_open("s26_cp7_under_create.ledgerly");
    let before = s.masters().employee().unwrap().draft.clone();
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().employee().is_none(),
        "Alt+C in the Under list left the employee form on show"
    );
    assert!(
        matches!(
            s.masters().form().map(|f| &f.draft),
            Some(PayMasterDraft::Group(_))
        ),
        "Alt+C in the Under list opened no group creation"
    );
    assert_all(&painted, &["Employee group creation", "Name", "Under"]);
    if let Some(PayMasterDraft::Group(g)) = s.masters_mut().form_mut().map(|f| &mut f.draft) {
        "Assembly".clone_into(&mut g.name);
        g.under = Some(FACTORY);
    }
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Assembly"));
    // Back on the employee form, its typed fields kept and the new group chosen.
    let back = s.masters().employee().map(|f| f.draft.clone());
    assert!(back.is_some(), "the employee form did not come back");
    let back = back.unwrap();
    // provenance: derived: the sample's groups are 1 and 2, so the API gives Assembly id 3.
    assert_eq!(back.group, Some(EmployeeGroupId(3)));
    assert_eq!(
        EmployeeDraft {
            group: before.group,
            ..back
        },
        before,
        "a typed field of the employee form changed"
    );
    assert!(has(&painted, "Employee creation"), "{painted:?}");
    let m = masters(&s);
    assert_eq!(m.groups[&EmployeeGroupId(3)].name, "Assembly");
    assert_eq!(m.groups[&EmployeeGroupId(3)].under, Some(FACTORY));
}

#[test]
fn esc_on_the_group_sub_form_returns_to_the_employee_form_untouched() {
    let (mut s, mut app) = employee_with_under_open("s26_cp7_under_esc.ledgerly");
    let before = s.masters().employee().unwrap().draft.clone();
    let groups = masters(&s).groups;
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().form().is_some(),
        "Alt+C opened no group creation"
    );
    let (_, popped) = settle_with(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(!popped, "Esc left the screen");
    assert_eq!(
        s.masters().employee().map(|f| f.draft.clone()),
        Some(before),
        "the employee form did not come back untouched"
    );
    assert_eq!(masters(&s).groups, groups, "a group was saved");
}

#[test]
fn a_refused_sub_form_stays_open_with_the_apis_reason() {
    let (mut s, mut app) = employee_with_under_open("s26_cp7_under_refused.ledgerly");
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    if let Some(PayMasterDraft::Group(g)) = s.masters_mut().form_mut().map(|f| &mut f.draft) {
        "Office".clone_into(&mut g.name);
    }
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived: put_employee_group's refusal of a name already recorded.
    assert_eq!(
        s.notice(),
        Some("Not saved: Employee group: a group named Office exists")
    );
    assert!(
        s.masters().form().is_some(),
        "the refused group form closed"
    );
    // Esc still goes back to the employee form.
    settle(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(
        s.masters().employee().is_some(),
        "the employee form did not come back"
    );
}

// ---- Item 4: Multi Create (Alt+H) ----

fn row(name: &str, under: Option<EmployeeGroupId>) -> MultiRow {
    MultiRow {
        name: name.to_owned(),
        under,
        ..MultiRow::default()
    }
}

fn worker_row(name: &str, under: EmployeeGroupId, joined: &str, pan: &str) -> MultiRow {
    MultiRow {
        name: name.to_owned(),
        under: Some(under),
        joined: joined.to_owned(),
        pan: pan.to_owned(),
    }
}

/// The Masters tab on `kind` with Multi Create open (Alt+H).
fn multi(name: &str, kind: PayMasterKind) -> (PayrollScreen, AppCtx, Vec<String>) {
    let (mut s, mut app) = on_kind(file(name, true), kind);
    let painted = settle(&mut s, &mut app, &[key(Key::H, Modifiers::ALT)]);
    assert!(s.multi_create().is_some(), "Alt+H opened no Multi Create");
    (s, app, painted)
}

#[test]
fn alt_h_on_the_groups_creates_several_groups_in_one_save() {
    let (mut s, mut app, painted) = multi("s26_cp7_multi_groups.ledgerly", PayMasterKind::Groups);
    assert_eq!(s.multi_create().map(|m| m.kind), Some(MultiKind::Groups));
    // provenance: derived: the help's Multi Create fields (Under Employee Group, Name of
    // Employee Group, Under), All Items to start with.
    assert_all(
        &painted,
        &[
            "Employee group multi creation",
            "Under employee group",
            "All Items",
            "Name of employee group",
            "Under",
        ],
    );
    s.multi_create_mut().unwrap().rows =
        vec![row("Assembly", None), row("Night shift", Some(FACTORY))];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Assembly, Night shift"));
    assert!(s.multi_create().is_none(), "Multi Create stayed open");
    let m = masters(&s);
    // provenance: derived: the sample's groups are 1 and 2, so the rows take 3 and 4.
    assert_eq!(m.groups[&EmployeeGroupId(3)].name, "Assembly");
    assert_eq!(m.groups[&EmployeeGroupId(3)].under, None);
    assert_eq!(m.groups[&EmployeeGroupId(4)].name, "Night shift");
    assert_eq!(m.groups[&EmployeeGroupId(4)].under, Some(FACTORY));
}

#[test]
fn a_refused_group_row_shows_the_apis_reason_and_saves_no_row() {
    let (mut s, mut app, _) = multi("s26_cp7_multi_refused.ledgerly", PayMasterKind::Groups);
    let groups = masters(&s).groups;
    s.multi_create_mut().unwrap().rows = vec![row("Assembly", None), row("Office", None)];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived: Api::create_employee_groups names the row of put_employee_group's
    // refusal of a recorded name.
    assert_eq!(
        s.notice(),
        Some("Not saved: Employee group: row 2: a group named Office exists")
    );
    assert!(
        s.multi_create().is_some(),
        "the refused Multi Create closed"
    );
    assert_eq!(masters(&s).groups, groups, "a row was saved");
}

#[test]
fn under_employee_group_puts_every_row_under_that_group() {
    let (mut s, mut app, _) = multi("s26_cp7_multi_every.ledgerly", PayMasterKind::Groups);
    let mc = s.multi_create_mut().unwrap();
    mc.every = Some(Some(OFFICE));
    mc.rows = vec![row("Accounts", None), row("Stores", Some(FACTORY))];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Accounts, Stores"));
    let m = masters(&s);
    // provenance: derived: the help's "Under Employee Group" set to a group puts each row
    // under it.
    assert_eq!(m.groups[&EmployeeGroupId(3)].under, Some(OFFICE));
    assert_eq!(m.groups[&EmployeeGroupId(4)].under, Some(OFFICE));
}

#[test]
fn esc_closes_multi_create_and_saves_nothing() {
    let (mut s, mut app, _) = multi("s26_cp7_multi_esc.ledgerly", PayMasterKind::Groups);
    let groups = masters(&s).groups;
    s.multi_create_mut().unwrap().rows = vec![row("Assembly", None)];
    let (_, popped) = settle_with(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(!popped, "Esc left the screen");
    assert!(s.multi_create().is_none(), "Esc left Multi Create open");
    assert_eq!(masters(&s).groups, groups, "a row was saved");
}

#[test]
fn employee_multi_create_needs_the_four_choices_then_saves_every_row() {
    let (mut s, mut app, painted) =
        multi("s26_cp7_multi_employees.ledgerly", PayMasterKind::Employees);
    assert_eq!(s.multi_create().map(|m| m.kind), Some(MultiKind::Employees));
    assert_all(
        &painted,
        &[
            "Employee multi creation",
            "Under employee group",
            "Employee name",
            "Date of joining",
            "PAN",
            "Member of EPS",
            "Person with disability (ESI)",
            "Applicable tax regime",
            "Resident in India",
        ],
    );
    let before = masters(&s).employees;
    s.multi_create_mut().unwrap().rows = vec![
        worker_row("Sunita Kale", FACTORY, "02-11-2026", "ZZZZZ0104Z"),
        worker_row("Kiran Joshi", OFFICE, "03-11-2026", "PANNOTAVBL"),
    ];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived: the employee form's own refusal of a choice not made (EmployeeDraft::
    // build asks for Member of EPS first), naming the row.
    assert_eq!(
        s.notice(),
        Some("Not saved: Employee: row 1: choose Member of EPS")
    );
    assert_eq!(masters(&s).employees, before, "a row was saved");
    let choices = &mut s.multi_create_mut().unwrap().choices.statutory;
    choices.eps_member = Some(true);
    choices.esi_disabled = Some(false);
    choices.tax_regime = Some(TaxRegime::Section202);
    choices.resident = Some(true);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Sunita Kale, Kiran Joshi"));
    assert!(s.multi_create().is_none(), "Multi Create stayed open");
    let m = masters(&s);
    // provenance: derived, by hand: the row's fields and the four choices, nothing else
    // filled; the sample's employees are 1 to 3, so the rows take 4 and 5.
    let wanted = Employee {
        id: EmployeeId(4),
        name: "Sunita Kale".to_owned(),
        group: Some(FACTORY),
        joined: date!(2026 - 11 - 02),
        number: String::new(),
        designation: String::new(),
        location: String::new(),
        gender: None,
        date_of_birth: None,
        blood_group: String::new(),
        address: String::new(),
        bank: None,
        pan: PanEntry::Pan("ZZZZZ0104Z".to_owned()),
        aadhaar: String::new(),
        pf: PfDetails {
            eps_member: true,
            ..PfDetails::default()
        },
        esi: EsiDetails::default(),
        pran: String::new(),
        pt_state: None,
        tax_regime: TaxRegime::Section202,
        resident: true,
        previous_employment: Vec::new(),
        tax_claims: ledgerly_api::payroll::rules::tax_claims::TaxClaims::default(),
        resigned: None,
        leaving_reason: String::new(),
    };
    assert_eq!(m.employees.get(&EmployeeId(4)), Some(&wanted));
    let kiran = m.employees.get(&EmployeeId(5));
    assert_eq!(kiran.map(|e| e.name.as_str()), Some("Kiran Joshi"));
    assert_eq!(kiran.map(|e| e.pan.clone()), Some(PanEntry::NotAvailable));
    assert_eq!(kiran.map(|e| e.group), Some(Some(OFFICE)));
}

#[test]
fn a_refused_employee_row_shows_the_apis_reason_and_saves_no_row() {
    let (mut s, mut app, _) = multi(
        "s26_cp7_multi_emp_refused.ledgerly",
        PayMasterKind::Employees,
    );
    let before = masters(&s).employees;
    let mc = s.multi_create_mut().unwrap();
    let choices = &mut mc.choices.statutory;
    choices.eps_member = Some(true);
    choices.esi_disabled = Some(false);
    choices.tax_regime = Some(TaxRegime::Regular);
    choices.resident = Some(true);
    mc.rows = vec![
        worker_row("Sunita Kale", FACTORY, "02-11-2026", "ZZZZZ0104Z"),
        worker_row("Kiran Joshi", OFFICE, "03-11-2026", "ABC"),
    ];
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived: check_employee's refusal of a PAN that is not one, named by row.
    assert_eq!(
        s.notice(),
        Some(
            "Not saved: Employee: row 2: 'ABC' is not a PAN (five letters, four digits, a letter); use PANAPPLIED, PANINVALID or PANNOTAVBL when there is none"
        )
    );
    assert!(
        s.multi_create().is_some(),
        "the refused Multi Create closed"
    );
    assert_eq!(masters(&s).employees, before, "a row was saved");
}
