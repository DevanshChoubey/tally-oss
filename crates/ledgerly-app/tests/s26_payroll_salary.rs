//! S26 cp5: salary details on the payroll screen's Masters tab (mock `payroll.salary-list`,
//! `payroll.salary-edit`, `payroll.salary-copy` and `payroll.salary-refused`,
//! design/mock-v2/index.html `SCREENS.payroll`), and "Define salary details" on the employee
//! group and employee forms.
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! the Factory group's salary details from 01-04-2026 are Basic Pay at 12,000 a month on
//! attendance, House Rent Allowance at a flat 4,000, then Employee PF @ 12%, Employee ESI @ 0.75%,
//! Professional Tax, Employer EPF, Employer EPS @ 8.33%, EDLI Contribution, PF Admin Charges and
//! Employer ESI @ 3.25%; the Office's are Staff Salary at 1,56,250 and TDS on Salary. The salary
//! of the Factory is posted for October and November 2026, of the Office for April to October.
//! The fields follow <https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/>
//! (read 2026-11-30). The refusals' words are the API's (`Api::put_salary_details`,
//! `Api::delete_salary_details`), shown as the tab's "Not saved: {what}: {reason}" and "Not
//! deleted: {what}: {reason}".
//!
//! Test first: see the commit message and `$TMPDIR/cp5-fail-2.log`.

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
    EmployeeGroupId, SalaryDetails, SalaryLine, SalaryOwner,
};
use ledgerly_app::screens::payroll::{
    EmpPick, PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab, PickField, SalPick,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise};
use ledgerly_sample::payroll::{
    ADMIN_ER, ARJUN, BASIC, EDLI_ER, EPF_ER, EPS_ER, ESI_EE, ESI_ER, FACTORY, HRA, MEERA, OFFICE,
    PF_EE, PT, RAVI,
};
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

/// The screen on the Masters tab, on the kind `kind`, with the file `api`.
fn on_kind(api: Api, kind: PayMasterKind) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = app(api);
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
            "Alt+Right did not reach {kind:?}"
        );
    }
    (s, app, painted)
}

fn on_salary(api: Api) -> (PayrollScreen, AppCtx, Vec<String>) {
    on_kind(api, PayMasterKind::Salary)
}

/// Rupees as paise.
fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

/// The Factory group's lines in the sample, in order.
fn factory_lines() -> Vec<SalaryLine> {
    [
        (BASIC, Some(rs(12_000))),
        (HRA, Some(rs(4_000))),
        (PF_EE, None),
        (ESI_EE, None),
        (PT, None),
        (EPF_ER, None),
        (EPS_ER, None),
        (EDLI_ER, None),
        (ADMIN_ER, None),
        (ESI_ER, None),
    ]
    .into_iter()
    .map(|(pay_head, rate)| SalaryLine { pay_head, rate })
    .collect()
}

/// Chooses the line `line` of the open pick list with the arrows and Enter, from its first line.
fn choose_line(s: &mut PayrollScreen, app: &mut AppCtx, line: usize) {
    for _ in 0..12 {
        settle(s, app, &[plain(Key::ArrowUp)]);
    }
    for _ in 0..line {
        settle(s, app, &[plain(Key::ArrowDown)]);
    }
    settle(s, app, &[plain(Key::Enter)]);
}

#[test]
fn the_salary_details_are_listed_per_revision() {
    let (_s, _app, painted) = on_salary(file("s26_sal_list.ledgerly", true));
    // provenance: derived from the sample: Factory (10 pay heads) and Office (2), both groups,
    // both from 01-04-2026.
    for text in [
        "Salary details",
        "Factory",
        "Office",
        "Group",
        "01-04-2026",
        "10",
        "2",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn a_revision_for_an_employee_created_through_the_form_is_stored() {
    let (mut s, mut app, _) = on_salary(file("s26_sal_create.ledgerly", true));
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().salary().is_some(),
        "Alt+C opened no salary form"
    );
    assert!(has(&painted, "Salary details creation"), "{painted:?}");
    // The owners: the groups by name (Factory, Office), then the employees by name (Arjun Rao,
    // Meera Shah, Ravi Patil).
    s.open_salary_pick(SalPick::Owner);
    choose_line(&mut s, &mut app, 4);
    "01-12-2026".clone_into(&mut s.masters_mut().salary_mut().unwrap().draft.from);
    // The pay heads by name: Basic Pay first.
    s.open_salary_pick(SalPick::PayHead(0));
    choose_line(&mut s, &mut app, 0);
    let d = &mut s.masters_mut().salary_mut().unwrap().draft;
    assert_eq!(d.lines.len(), 1);
    "13,000".clone_into(&mut d.lines[0].rate);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Ravi Patil from 01-12-2026"));
    assert!(s.masters().salary().is_none(), "the form stayed open");
    // provenance: derived, by hand: the owner, date, pay head and rate entered above.
    let wanted = SalaryDetails {
        owner: SalaryOwner::Employee(RAVI),
        from: date!(2026 - 12 - 01),
        lines: vec![SalaryLine {
            pay_head: BASIC,
            rate: Some(rs(13_000)),
        }],
    };
    let stored: Vec<SalaryDetails> = masters(&s)
        .salary
        .into_iter()
        .filter(|d| d.owner == SalaryOwner::Employee(RAVI))
        .collect();
    assert_eq!(stored, vec![wanted]);
}

#[test]
fn an_untouched_alter_keeps_every_owner_and_revision() {
    let mut api = file("s26_sal_alter.ledgerly", true);
    // A second revision of the Factory and one of Meera Shah's own, so that every kind of owner
    // and an owner with two revisions are altered.
    let mut later = factory_lines();
    later[0].rate = Some(rs(12_500));
    for details in [
        SalaryDetails {
            owner: SalaryOwner::Group(FACTORY),
            from: date!(2026 - 12 - 01),
            lines: later,
        },
        SalaryDetails {
            owner: SalaryOwner::Employee(MEERA),
            from: date!(2026 - 12 - 01),
            lines: vec![SalaryLine {
                pay_head: ledgerly_sample::payroll::STAFF_SALARY,
                rate: Some(Paise::new(16_250_050)),
            }],
        },
    ] {
        assert_eq!(
            api.put_salary_details(&details).unwrap(),
            Outcome::Value(())
        );
    }
    let (mut s, mut app, _) = on_salary(api);
    let before = masters(&s);
    // provenance: derived: the list is the groups by name, each by date, then the employees.
    let rows = [
        "Factory from 01-04-2026",
        "Factory from 01-12-2026",
        "Office from 01-04-2026",
        "Meera Shah from 01-12-2026",
    ];
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
        }
        assert_eq!(s.cursor_label(&app).as_deref(), Some(row));
        settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
        assert!(
            s.masters().salary().is_some(),
            "Ctrl+Enter opened no salary form on {row}"
        );
        settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
        assert_eq!(s.notice(), Some(format!("Saved: {row}").as_str()));
        assert!(s.masters().salary().is_none(), "the form stayed open");
        assert_eq!(
            masters(&s),
            before,
            "the alter of {row} changed the masters"
        );
    }
}

#[test]
fn copying_from_a_group_gives_its_lines() {
    let (mut s, mut app, _) = on_salary(file("s26_sal_copy.ledgerly", true));
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().salary().is_some(),
        "Alt+C opened no salary form"
    );
    s.open_salary_pick(SalPick::Owner);
    choose_line(&mut s, &mut app, 4);
    "01-12-2026".clone_into(&mut s.masters_mut().salary_mut().unwrap().draft.from);
    // Copy from: Start afresh, then the owners with salary details: Factory, Office.
    s.open_salary_pick(SalPick::CopyFrom);
    choose_line(&mut s, &mut app, 1);
    let painted = settle(&mut s, &mut app, &[]);
    for text in ["Basic Pay", "12,000.00", "4,000.00", "Month", "On PF Gross"] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Ravi Patil from 01-12-2026"));
    let stored: Vec<SalaryDetails> = masters(&s)
        .salary
        .into_iter()
        .filter(|d| d.owner == SalaryOwner::Employee(RAVI))
        .collect();
    // provenance: derived: the Factory's lines from the sample, copied as they are.
    assert_eq!(
        stored,
        vec![SalaryDetails {
            owner: SalaryOwner::Employee(RAVI),
            from: date!(2026 - 12 - 01),
            lines: factory_lines(),
        }]
    );
}

#[test]
fn the_apis_order_refusal_is_shown_and_the_form_stays_open() {
    let (mut s, mut app, _) = on_salary(file("s26_sal_order.ledgerly", true));
    let before = masters(&s);
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().salary().is_some(),
        "Ctrl+Enter opened no salary form"
    );
    // Employer ESI @ 3.25% is the tenth line; Alt+Up five times puts it before Professional Tax.
    s.masters_mut().salary_mut().unwrap().line = 9;
    for _ in 0..5 {
        settle(&mut s, &mut app, &[key(Key::ArrowUp, Modifiers::ALT)]);
    }
    let order: Vec<LedgerId> = s
        .masters()
        .salary()
        .unwrap()
        .draft
        .lines
        .iter()
        .map(|l| l.pay_head)
        .collect();
    assert_eq!(
        order,
        vec![
            BASIC, HRA, PF_EE, ESI_EE, ESI_ER, PT, EPF_ER, EPS_ER, EDLI_ER, ADMIN_ER
        ]
    );
    assert_eq!(s.masters().salary().unwrap().line, 4);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived from the help's prerequisite 6 (the ESI contribution comes after the
    // earnings and the employee deductions), in the API's words.
    assert_eq!(
        s.notice(),
        Some(
            "Not saved: Salary details: Employer ESI @ 3.25% is an ESI contribution and must come after every earning and employee deduction; move it below Professional Tax"
        )
    );
    assert!(s.masters().salary().is_some(), "the form closed");
    assert_eq!(masters(&s), before);
}

#[test]
fn define_salary_details_on_the_group_form_opens_the_salary_form_after_saving() {
    let (mut s, mut app, _) = on_kind(
        file("s26_sal_define_group.ledgerly", true),
        PayMasterKind::Groups,
    );
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(s.masters().form().is_some(), "Alt+C opened no group form");
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "Define salary details"), "{painted:?}");
    if let Some(form) = s.masters_mut().form_mut()
        && let ledgerly_app::screens::payroll::PayMasterDraft::Group(d) = &mut form.draft
    {
        "Assembly".clone_into(&mut d.name);
    }
    // Yes, then No.
    s.open_pick(PickField::DefineSalary);
    choose_line(&mut s, &mut app, 0);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Assembly"));
    // provenance: derived: the sample has the groups 1 and 2, so the API gives Assembly id 3.
    let form = s.masters().salary();
    assert!(form.is_some(), "no salary form opened after the save");
    let d = &form.unwrap().draft;
    assert_eq!(d.owner, Some(SalaryOwner::Group(EmployeeGroupId(3))));
    assert_eq!(d.alters, None);
    assert!(d.lines.is_empty(), "{:?}", d.lines);
}

#[test]
fn define_salary_details_on_the_employee_form_opens_the_latest_revision_after_saving() {
    let mut api = file("s26_sal_define_employee.ledgerly", true);
    let own = SalaryDetails {
        owner: SalaryOwner::Employee(ARJUN),
        from: date!(2026 - 12 - 01),
        lines: vec![SalaryLine {
            pay_head: BASIC,
            rate: Some(rs(11_000)),
        }],
    };
    assert_eq!(api.put_salary_details(&own).unwrap(), Outcome::Value(()));
    let (mut s, mut app, _) = on_kind(api, PayMasterKind::Employees);
    // By name: Arjun Rao first.
    settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().employee().is_some(),
        "Ctrl+Enter opened no employee form"
    );
    s.open_employee_pick(EmpPick::DefineSalary);
    choose_line(&mut s, &mut app, 0);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Arjun Rao"));
    let form = s.masters().salary();
    assert!(form.is_some(), "no salary form opened after the save");
    let d = &form.unwrap().draft;
    assert_eq!(d.owner, Some(SalaryOwner::Employee(ARJUN)));
    assert_eq!(
        d.alters,
        Some((SalaryOwner::Employee(ARJUN), date!(2026 - 12 - 01)))
    );
    assert_eq!(d.from, "01-12-2026");
    assert_eq!(d.lines.len(), 1);
    assert_eq!(d.lines[0].pay_head, BASIC);
    assert_eq!(d.lines[0].rate, "11,000.00");
}

#[test]
fn deleting_a_revision_a_posted_voucher_used_is_refused_and_an_unused_one_is_deleted() {
    let mut api = file("s26_sal_delete.ledgerly", true);
    let own = SalaryDetails {
        owner: SalaryOwner::Employee(MEERA),
        from: date!(2026 - 12 - 01),
        lines: vec![SalaryLine {
            pay_head: ledgerly_sample::payroll::STAFF_SALARY,
            rate: Some(rs(160_000)),
        }],
    };
    assert_eq!(api.put_salary_details(&own).unwrap(), Outcome::Value(()));
    let (mut s, mut app, _) = on_salary(api);
    let before = masters(&s);
    assert_eq!(
        s.cursor_label(&app).as_deref(),
        Some("Factory from 01-04-2026")
    );
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    // provenance: derived: the sample posts the Factory's salary for October and November 2026,
    // months that end after 01-04-2026.
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(
        notice.starts_with(
            "Not deleted: Salary details: Factory from 2026-04-01 is in use: payroll vouchers "
        ),
        "{notice:?}"
    );
    assert_eq!(masters(&s), before);
    // Factory, Office, then Meera Shah's own: no posted month ends on or after 01-12-2026.
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    assert_eq!(
        s.cursor_label(&app).as_deref(),
        Some("Meera Shah from 01-12-2026")
    );
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    assert_eq!(s.notice(), Some("Deleted: Meera Shah from 01-12-2026"));
    let left: Vec<SalaryOwner> = masters(&s).salary.iter().map(|d| d.owner).collect();
    assert_eq!(
        left,
        vec![SalaryOwner::Group(FACTORY), SalaryOwner::Group(OFFICE)]
    );
}
