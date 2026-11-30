//! S26 cp6: attendance vouchers entered, altered and deleted on the payroll screen's attendance
//! tab (mock `payroll.attendance-list`, `payroll.attendance-voucher`,
//! `payroll.attendance-autofill` and `payroll.attendance-refused`, design/mock-v2/index.html
//! `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! Ravi Patil (E001) and Arjun Rao (E002) are in Factory, Meera Shah (E003) in Office; the types
//! are Present and Absent; attendance voucher 1 (31-10-2026) has Ravi and Arjun 31 days Present,
//! voucher 2 (30-11-2026) Ravi 30 Present and Arjun 27 Present and 3 Absent. The journal type is
//! numbered from 1 each financial year, and the sample posts the Office's salary for April to
//! October (1 to 7), then the Factory's salary for October (8) and November (9), the PF
//! contribution for November (10) and the Factory's ESI contribution for November (11). The
//! fields follow <https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/>
//! (read 2026-11-30): employee, Attendance/Production Type and Value per line, then Narration;
//! Ctrl+F opens Autofill (Type of transaction, Voucher Date, Employee/Group,
//! Attendance/Production Type, Default Value to Fill, Sort by by Employee Name or Employee
//! Number); Autofill is not available in alteration. The refusals' words are the API's
//! (`Api::delete_attendance_voucher`), shown as the tab's "Not deleted: {what}: {reason}".
//!
//! Test first: see the commit message and `$TMPDIR/cp6-fail-2.log`.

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
use ledgerly_api::payroll::rules::masters::{AttendanceTypeId, EmployeeId};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher};
use ledgerly_app::screens::payroll::{AttPick, PayrollFeed, PayrollScreen, PayrollTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, Outcome};
use ledgerly_sample::payroll::{ABSENT, ARJUN, MEERA, PRESENT, RAVI};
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

fn file(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    ledgerly_sample::payroll::create_payroll(&path, clock).unwrap()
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
            let _: ScreenAction = screen.ui(ui, app);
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

/// The attendance vouchers the screen read last.
fn vouchers(s: &PayrollScreen) -> Vec<AttendanceVoucher> {
    match s.feed() {
        PayrollFeed::Ready(d) => d.attendance_vouchers.clone(),
        other @ (PayrollFeed::Loading
        | PayrollFeed::NotSet { .. }
        | PayrollFeed::NotMaintained { .. }
        | PayrollFeed::Failed(_)) => {
            panic!("{other:?}")
        }
    }
}

/// The screen on the attendance tab (November 2026), with the file `api`.
fn on_attendance(api: Api) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num3)]);
    assert_eq!(s.tab(), PayrollTab::Attendance);
    (s, app, painted)
}

/// Alt+C, checking that the form opened.
fn create(s: &mut PayrollScreen, app: &mut AppCtx) -> Vec<String> {
    let painted = settle(s, app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.attendance().form().is_some(),
        "Alt+C opened no attendance voucher form"
    );
    painted
}

/// Opens the pick list of `field` and chooses its line `line` with the arrows and Enter, from
/// its first line.
fn pick(s: &mut PayrollScreen, app: &mut AppCtx, field: AttPick, line: usize) {
    s.open_attendance_pick(field);
    assert!(
        s.attendance().form().is_some_and(|f| f.pick().is_some()),
        "{field:?} opened no pick list"
    );
    for _ in 0..8 {
        settle(s, app, &[plain(Key::ArrowUp)]);
    }
    for _ in 0..line {
        settle(s, app, &[plain(Key::ArrowDown)]);
    }
    settle(s, app, &[plain(Key::Enter)]);
}

fn entry(
    employee: EmployeeId,
    attendance_type: AttendanceTypeId,
    value: Decimal,
) -> AttendanceEntry {
    AttendanceEntry {
        employee,
        attendance_type,
        value,
    }
}

/// The lines of the open form, as (employee, type, value as shown).
fn lines(s: &PayrollScreen) -> Vec<(Option<EmployeeId>, Option<AttendanceTypeId>, String)> {
    s.attendance().form().map_or_else(Vec::new, |f| {
        f.draft
            .lines
            .iter()
            .map(|l| (l.employee, l.attendance_type, l.value.clone()))
            .collect()
    })
}

#[test]
fn the_pick_lists_choose_the_employee_and_the_type() {
    let (mut s, mut app, _) = on_attendance(file("s26_att_pick.ledgerly"));
    create(&mut s, &mut app);
    // provenance: derived: the employees by name are Arjun Rao, Meera Shah, Ravi Patil.
    s.open_attendance_pick(AttPick::Employee(0));
    // The list is laid out on its first frame and painted on the next: Up (already on the first
    // line) runs both.
    let painted = settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    for name in ["Arjun Rao", "Meera Shah", "Ravi Patil"] {
        assert!(has(&painted, name), "no \"{name}\" in {painted:?}");
    }
    s.open_attendance_pick(AttPick::Employee(0));
    pick(&mut s, &mut app, AttPick::Employee(0), 1);
    // provenance: derived: the types by name are Absent, Present.
    pick(&mut s, &mut app, AttPick::Type(0), 0);
    assert_eq!(lines(&s), vec![(Some(MEERA), Some(ABSENT), String::new())]);
    let painted = settle(&mut s, &mut app, &[]);
    for text in ["Meera Shah", "Absent", "days"] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn a_voucher_created_through_the_form_is_stored() {
    let (mut s, mut app, _) = on_attendance(file("s26_att_create.ledgerly"));
    let painted = create(&mut s, &mut app);
    assert!(has(&painted, "Attendance voucher creation"), "{painted:?}");
    "31-12-2026".clone_into(&mut s.attendance_mut().form_mut().unwrap().draft.date);
    // Ravi Patil (third by name) and Arjun Rao (first), both Present (second by name).
    pick(&mut s, &mut app, AttPick::Employee(0), 2);
    pick(&mut s, &mut app, AttPick::Type(0), 1);
    pick(&mut s, &mut app, AttPick::Employee(1), 0);
    pick(&mut s, &mut app, AttPick::Type(1), 1);
    let form = s.attendance_mut().form_mut().unwrap();
    "31".clone_into(&mut form.draft.lines[0].value);
    "29.5".clone_into(&mut form.draft.lines[1].value);
    "Factory, December".clone_into(&mut form.draft.narration);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived: the sample has vouchers 1 and 2, so the next is 3.
    assert_eq!(s.notice(), Some("Saved: Attendance voucher 3"));
    assert!(s.attendance().form().is_none(), "the form stayed open");
    // provenance: derived, by hand: the date, lines and narration entered above.
    let wanted = AttendanceVoucher {
        number: 3,
        date: date!(2026 - 12 - 31),
        narration: "Factory, December".to_owned(),
        entries: vec![
            entry(RAVI, PRESENT, Decimal::from(31)),
            entry(ARJUN, PRESENT, Decimal::new(295, 1)),
        ],
    };
    let stored: Vec<AttendanceVoucher> =
        vouchers(&s).into_iter().filter(|v| v.number == 3).collect();
    assert_eq!(stored, vec![wanted]);
}

#[test]
fn autofill_fills_one_line_per_employee_of_the_group_sorted_as_chosen() {
    let (mut s, mut app, _) = on_attendance(file("s26_att_fill.ledgerly"));
    create(&mut s, &mut app);
    let painted = settle(&mut s, &mut app, &[key(Key::F, Modifiers::COMMAND)]);
    assert!(
        s.attendance().form().is_some_and(|f| f.fill.is_some()),
        "Ctrl+F opened no Autofill"
    );
    for text in [
        "Attendance autofill",
        "Attendance Autofill",
        "Employee Name",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // Employee/Group: All employees, Factory, Office; the types: Absent, Present; Sort by:
    // Employee Name, Employee Number.
    pick(&mut s, &mut app, AttPick::FillGroup, 1);
    pick(&mut s, &mut app, AttPick::FillType, 1);
    pick(&mut s, &mut app, AttPick::FillOrder, 1);
    "26".clone_into(
        &mut s
            .attendance_mut()
            .form_mut()
            .unwrap()
            .fill
            .as_mut()
            .unwrap()
            .value,
    );
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert!(
        s.attendance().form().is_some_and(|f| f.fill.is_none()),
        "the Autofill stayed open"
    );
    // provenance: derived: Factory is Ravi Patil (E001) and Arjun Rao (E002), by number.
    let by_number = vec![
        (Some(RAVI), Some(PRESENT), "26".to_owned()),
        (Some(ARJUN), Some(PRESENT), "26".to_owned()),
    ];
    assert_eq!(lines(&s), by_number);
    // Again, sorted by name: Arjun Rao, then Ravi Patil, in place of the lines.
    settle(&mut s, &mut app, &[key(Key::F, Modifiers::COMMAND)]);
    pick(&mut s, &mut app, AttPick::FillGroup, 1);
    pick(&mut s, &mut app, AttPick::FillType, 1);
    "26".clone_into(
        &mut s
            .attendance_mut()
            .form_mut()
            .unwrap()
            .fill
            .as_mut()
            .unwrap()
            .value,
    );
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let by_name = vec![
        (Some(ARJUN), Some(PRESENT), "26".to_owned()),
        (Some(RAVI), Some(PRESENT), "26".to_owned()),
    ];
    assert_eq!(lines(&s), by_name);
}

#[test]
fn an_untouched_alter_keeps_every_sample_attendance_voucher() {
    let mut api = file("s26_att_alter.ledgerly");
    // One voucher no posted voucher covers (Arjun Rao's September: only the Office's salary is
    // posted for September, and it pays only Meera Shah), with a fractional value, a narration
    // and one employee on two types.
    let extra = AttendanceVoucher {
        number: 3,
        date: date!(2026 - 09 - 15),
        narration: "Half day on 14-09-2026".to_owned(),
        entries: vec![
            entry(ARJUN, PRESENT, Decimal::new(145, 1)),
            entry(ARJUN, ABSENT, Decimal::new(5, 1)),
        ],
    };
    assert_eq!(
        api.put_attendance_voucher(&extra).unwrap(),
        Outcome::Value(())
    );
    let (mut s, mut app, _) = on_attendance(api);
    let before = vouchers(&s);
    assert_eq!(before.len(), 3);
    // November lists voucher 2; Alt+F2 lists the months (cp7), newest first with the cursor on
    // November: Down and Enter go to October, which lists voucher 1, and again to September,
    // which lists voucher 3.
    for (number, back) in [(2, false), (1, true), (3, true)] {
        if back {
            settle(&mut s, &mut app, &[key(Key::F2, Modifiers::ALT)]);
            settle(&mut s, &mut app, &[key(Key::ArrowDown, Modifiers::NONE)]);
            settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::NONE)]);
        }
        settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
        assert_eq!(
            s.attendance().form().and_then(|f| f.draft.alters),
            Some(number),
            "Ctrl+Enter did not open voucher {number}"
        );
        settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
        assert_eq!(
            s.notice(),
            Some(format!("Saved: Attendance voucher {number}").as_str())
        );
        assert!(s.attendance().form().is_none(), "the form stayed open");
        assert_eq!(vouchers(&s), before, "the alter of {number} changed them");
    }
}

#[test]
fn there_is_no_autofill_in_alteration() {
    let (mut s, mut app, _) = on_attendance(file("s26_att_nofill.ledgerly"));
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.attendance().form().is_some(),
        "Ctrl+Enter opened no attendance voucher form"
    );
    assert!(
        has(&painted, "Attendance voucher alteration"),
        "{painted:?}"
    );
    let painted = settle(&mut s, &mut app, &[key(Key::F, Modifiers::COMMAND)]);
    assert!(
        s.attendance().form().is_some_and(|f| f.fill.is_none()),
        "Ctrl+F opened the Autofill in alteration"
    );
    assert!(!has(&painted, "Attendance autofill"), "{painted:?}");
    let keys: Vec<String> = s.keys(&app.tr).into_iter().map(|k| k.keys).collect();
    assert!(!keys.iter().any(|k| k == "Ctrl+F"), "{keys:?}");
}

#[test]
fn deleting_a_voucher_the_posted_salary_covers_shows_the_refusal() {
    let (mut s, mut app, _) = on_attendance(file("s26_att_delete.ledgerly"));
    let before = vouchers(&s);
    let painted = settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    assert_eq!(s.attendance().asking(), Some(2));
    assert!(
        has(
            &painted,
            "Delete 'Attendance voucher 2'? Press Y to delete, N to keep it."
        ),
        "{painted:?}"
    );
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    // provenance: derived: voucher 2 is dated 30-11-2026; the Factory's November salary (9),
    // the November PF contribution (10) and the Factory's November ESI contribution (11) pay
    // Ravi Patil and Arjun Rao, who are on it.
    assert_eq!(
        s.notice(),
        Some(
            "Not deleted: Attendance voucher: voucher 2 of 2026-11-30 is used by the posted payroll vouchers 9 (Salary), 10 (PF Contribution), 11 (ESI Contribution); cancel them first, or the pay they hold would no longer agree with the attendance"
        )
    );
    assert_eq!(vouchers(&s), before);
}
