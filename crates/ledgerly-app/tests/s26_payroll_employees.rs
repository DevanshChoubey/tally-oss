//! S26 cp3: employees on the payroll screen's Masters tab (mock `payroll.employee-list`,
//! `payroll.employee-create` and `payroll.employee-refused`, design/mock-v2/index.html
//! `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! Ravi Patil (id 1) and Arjun Rao (id 2) in Factory, Meera Shah (id 3) in Office, so the next
//! employee is id 4 and the list by name is Arjun Rao, Meera Shah, Ravi Patil. The fields follow
//! <https://help.tallysolutions.com/payroll-create-employees-tally/> and
//! <https://help.tallysolutions.com/create-employees-with-statutory/> (read 2026-11-30). The PAN
//! refusal's words are the API's (`ledgerly_payroll::check::check_employee`): "'{p}' is not a PAN
//! (five letters, four digits, a letter); use PANAPPLIED, PANINVALID or PANNOTAVBL when there is
//! none", shown as the tab's "Not saved: {what}: {reason}".
//!
//! Test first: see the commit message and `$TMPDIR/cp3-fail-1.log`.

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
    Employee, EmployeeId, EsiDetails, Gender, PanEntry, PfDetails, PreviousEmployment, SalaryBank,
    TaxRegime,
};
use ledgerly_app::screens::payroll::{
    EmpPick, EmployeeDraft, PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome, Paise, StateCode};
use ledgerly_sample::payroll::{ARJUN, FACTORY, OFFICE};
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

/// The screen on the Masters tab, on the employees, with the file `api`.
fn on_employees(api: Api) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let mut painted = settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    while s.masters().kind() != PayMasterKind::Employees {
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

fn draft(s: &mut PayrollScreen) -> &mut EmployeeDraft {
    &mut s.masters_mut().employee_mut().unwrap().draft
}

fn maharashtra() -> StateCode {
    StateCode::new(27).unwrap()
}

/// Fills the create form as the mock's `payroll.employee-create` shows it (Sunita Kale), with
/// the choices that change a figure made.
fn fill_sunita(d: &mut EmployeeDraft) {
    "Sunita Kale".clone_into(&mut d.name);
    "02-11-2026".clone_into(&mut d.joined);
    "E004".clone_into(&mut d.general.number);
    "Assembler".clone_into(&mut d.general.designation);
    "Satara".clone_into(&mut d.general.location);
    d.general.gender = Some(Gender::Female);
    "ZZZZZ0104Z".clone_into(&mut d.statutory.pan);
    d.statutory.eps_member = Some(true);
    d.statutory.esi_disabled = Some(false);
    d.statutory.pt_state = Some(maharashtra());
    d.statutory.tax_regime = Some(TaxRegime::Section202);
    d.statutory.resident = Some(true);
}

#[test]
fn the_employees_are_listed_by_name() {
    let (_s, _app, painted) = on_employees(file("s26_emp_list.ledgerly", true));
    assert_all(
        &painted,
        &[
            "Employees",
            "Arjun Rao",
            "Meera Shah",
            "Ravi Patil",
            "Welder",
            "Accounts Manager",
            "E002",
            "01-04-2026",
        ],
    );
}

#[test]
fn an_employee_created_through_the_form_is_stored() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_create.ledgerly", true));
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().employee().is_some(),
        "Alt+C opened no employee form"
    );
    assert!(has(&painted, "Employee creation"), "{painted:?}");
    fill_sunita(draft(&mut s));
    draft(&mut s).group = Some(FACTORY);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Sunita Kale"));
    assert!(s.masters().employee().is_none(), "the form stayed open");
    let m = masters(&s);
    let made = m.employees.values().find(|e| e.name == "Sunita Kale");
    assert!(made.is_some(), "no employee named Sunita Kale was stored");
    let made = made.unwrap();
    // provenance: derived, by hand: the fields typed and picked above, id 4 from the API.
    let wanted = Employee {
        id: EmployeeId(4),
        name: "Sunita Kale".to_owned(),
        group: Some(FACTORY),
        joined: date!(2026 - 11 - 02),
        number: "E004".to_owned(),
        designation: "Assembler".to_owned(),
        location: "Satara".to_owned(),
        gender: Some(Gender::Female),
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
        pt_state: Some(maharashtra()),
        tax_regime: TaxRegime::Section202,
        resident: true,
        previous_employment: Vec::new(),
        tax_claims: ledgerly_api::payroll::rules::tax_claims::TaxClaims::default(),
        resigned: None,
        leaving_reason: String::new(),
    };
    assert_eq!(made, &wanted);
}

/// Ctrl+Enter on the cursor row, then Ctrl+A with nothing changed: the save happens and every
/// master reads back the same.
fn alter_untouched(s: &mut PayrollScreen, app: &mut AppCtx, saved: &str) {
    let before = masters(s);
    settle(s, app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().employee().is_some(),
        "Ctrl+Enter opened no employee form"
    );
    assert!(s.masters().employee().unwrap().draft.id.is_some());
    settle(s, app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some(saved));
    assert!(s.masters().employee().is_none(), "the form stayed open");
    assert_eq!(masters(s), before);
}

#[test]
fn an_untouched_alter_of_meera_shah_keeps_every_field() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_alter_meera.ledgerly", true));
    // By name: Arjun Rao, then Meera Shah.
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Meera Shah"));
    alter_untouched(&mut s, &mut app, "Saved: Meera Shah");
    assert_eq!(masters(&s).employees[&EmployeeId(3)].group, Some(OFFICE));
}

#[test]
fn an_untouched_alter_of_an_employee_with_every_field_keeps_every_field() {
    let mut api = file("s26_emp_alter_full.ledgerly", true);
    // provenance: derived. Every field away from its empty or default value.
    let full = Employee {
        id: ARJUN,
        name: "Arjun Rao".to_owned(),
        group: Some(FACTORY),
        joined: date!(2026 - 04 - 01),
        number: "E002".to_owned(),
        designation: "Welder".to_owned(),
        location: "Satara".to_owned(),
        gender: Some(Gender::Other),
        date_of_birth: Some(date!(1991 - 03 - 12)),
        blood_group: "B+".to_owned(),
        address: "12 Station Road, Satara".to_owned(),
        bank: Some(SalaryBank {
            account_number: "000123456789".to_owned(),
            ifsc: "ZZZZ0000001".to_owned(),
            bank_name: "Sample Bank".to_owned(),
            branch: "Satara".to_owned(),
            transaction_type: "Inter Bank Transfer".to_owned(),
        }),
        pan: PanEntry::Applied,
        aadhaar: "999999990019".to_owned(),
        pf: PfDetails {
            uan: "100456780002".to_owned(),
            pf_number: "MH/STA/0045678/000/0000002".to_owned(),
            eps_member: false,
            eps_number: "EPS0002".to_owned(),
            joined: Some(date!(2026 - 04 - 01)),
            relieved: Some(date!(2026 - 10 - 31)),
            eps_joined: Some(date!(2026 - 10 - 01)),
            outside_eps_confirmed: true,
        },
        esi: EsiDetails {
            esi_number: "3100456702".to_owned(),
            dispensary: "Satara".to_owned(),
            disabled: true,
        },
        pran: "110000000002".to_owned(),
        pt_state: None,
        tax_regime: TaxRegime::Regular,
        resident: false,
        previous_employment: vec![PreviousEmployment {
            tax_year: 2026,
            salary: Paise::new(12_000_000),
            tax_deducted: Paise::new(450_000),
        }],
        tax_claims: ledgerly_api::payroll::rules::tax_claims::TaxClaims::default(),
        resigned: Some(date!(2026 - 10 - 31)),
        leaving_reason: "Moved away".to_owned(),
    };
    match api.put_employee(&full).unwrap() {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let (mut s, mut app, _) = on_employees(api);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Arjun Rao"));
    alter_untouched(&mut s, &mut app, "Saved: Arjun Rao");
    assert_eq!(masters(&s).employees[&ARJUN], full);
}

#[test]
fn a_pan_that_is_not_one_shows_the_apis_refusal() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_pan.ledgerly", true));
    let before = masters(&s);
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().employee().is_some(),
        "Ctrl+Enter opened no employee form"
    );
    draft(&mut s).statutory.pan = "ZZZZZ01Z".to_owned();
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let refusal = "Not saved: Employee: 'ZZZZZ01Z' is not a PAN (five letters, four digits, a letter); use PANAPPLIED, PANINVALID or PANNOTAVBL when there is none";
    assert_eq!(s.notice(), Some(refusal));
    assert!(has(&painted, refusal), "{painted:?}");
    assert!(s.masters().employee().is_some(), "the form closed");
    assert_eq!(masters(&s), before);
}

#[test]
fn the_pick_lists_choose_the_group_and_the_tax_regime() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_pick.ledgerly", true));
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().employee().is_some(),
        "Alt+C opened no employee form"
    );
    fill_sunita(draft(&mut s));
    draft(&mut s).statutory.tax_regime = None;
    s.open_employee_pick(EmpPick::Under);
    // Primary, then the groups by name; the cursor starts on Primary.
    assert_eq!(
        s.masters().employee().unwrap().pick(),
        Some((EmpPick::Under, 0))
    );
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
    s.open_employee_pick(EmpPick::TaxRegime);
    // Nothing picked yet: the cursor starts on the first line, the section 202 regime.
    assert_eq!(
        s.masters().employee().unwrap().pick(),
        Some((EmpPick::TaxRegime, 0))
    );
    settle(
        &mut s,
        &mut app,
        &[plain(Key::ArrowDown), plain(Key::Enter)],
    );
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Sunita Kale"));
    let m = masters(&s);
    let made = m.employees.values().find(|e| e.name == "Sunita Kale");
    assert!(made.is_some(), "no employee named Sunita Kale was stored");
    let made = made.unwrap();
    assert_eq!(made.group, Some(FACTORY));
    assert_eq!(made.tax_regime, TaxRegime::Regular);
}

#[test]
fn deleting_an_employee_with_posted_salary_shows_the_apis_refusal() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_delete_used.ledgerly", true));
    let before = masters(&s);
    // By name: Arjun Rao, then Meera Shah.
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Meera Shah"));
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    // provenance: derived, by hand from the API's check of an employee's uses
    // (crates/ledgerly-api/src/payroll/masters.rs, employee_uses): the sample posts the Office
    // group's salary for April to October 2026, Meera Shah has no salary details of her own and
    // no attendance, so her only use is those payroll vouchers.
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(
        notice.starts_with("Not deleted: Employee: Meera Shah is in use: payroll vouchers "),
        "{notice:?}"
    );
    assert_eq!(masters(&s), before);
}

#[test]
fn an_employee_nothing_uses_is_deleted() {
    let (mut s, mut app, _) = on_employees(file("s26_emp_delete.ledgerly", true));
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().employee().is_some(),
        "Alt+C opened no employee form"
    );
    fill_sunita(draft(&mut s));
    draft(&mut s).group = Some(FACTORY);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Sunita Kale"));
    // By name: Arjun Rao, Meera Shah, Ravi Patil, Sunita Kale.
    // One row per frame, as the list reads one arrow a frame.
    for _ in 0..3 {
        settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    }
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Sunita Kale"));
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    assert_eq!(s.notice(), Some("Deleted: Sunita Kale"));
    assert!(
        !masters(&s)
            .employees
            .values()
            .any(|e| e.name == "Sunita Kale"),
        "Sunita Kale is still stored"
    );
}

/// Round s110, `derived`: an employee is stored whole. While the form holds Arjun Rao, another
/// program puts him in Office. The form, saved as it opened with Factory in it, would put him back;
/// it is refused, and Office stays.
#[test]
fn an_employee_another_user_altered_meanwhile_is_not_put_back() {
    let name = "s26_emp_altered_meanwhile.ledgerly";
    let (mut s, mut app, _) = on_employees(file(name, true));
    assert_eq!(s.cursor_label(&app).as_deref(), Some("Arjun Rao"));
    assert_eq!(masters(&s).employees[&ARJUN].group, Some(FACTORY));
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(s.masters().employee().is_some());

    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let mut other = Api::open(&path).unwrap();
    let mut hers = other.payroll_masters().unwrap().employees[&ARJUN].clone();
    hers.group = Some(OFFICE);
    assert_eq!(other.put_employee(&hers).unwrap(), Outcome::Value(()));

    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let said = s.notice().unwrap();
    assert!(
        said.contains("Arjun Rao was changed after it was opened here"),
        "{said}"
    );
    other.catch_up().unwrap();
    let stored = other.payroll_masters().unwrap();
    assert_eq!(stored.employees[&ARJUN], hers);
}
