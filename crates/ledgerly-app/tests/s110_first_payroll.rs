//! Round s110: a company's first payroll on the payroll screen: the payroll ledger is chosen on the
//! process tab, and the amounts of pay heads As User Defined Value are typed there.
//!
//! provenance: derived, by hand. The Autofill's "Payroll/Bank/Cash Ledger : Select the Salary
//! Payable ledger" (<https://help.tallysolutions.com/salary-process-tally/>), the payable ledgers
//! "Under : Select Current Liabilities"
//! (<https://help.tallysolutions.com/payroll-create-payable-ledgers-tally/>) and "Enter the value
//! against the pay heads created as user-defined"
//! (<https://help.tallysolutions.com/salary-payment-tally/>), read 2026-12-21. The company is the
//! API tests' fixture: Ravi Patil, HRA 12,000 a month, and a salary advance of 5,000 owed when the
//! books begin; nothing is posted. Not run when written: the owner runs the round's tests together.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s26_payroll_fixture/mod.rs"]
mod s26_payroll_fixture;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollRegistrations};
use ledgerly_api::payroll::rules::masters::{Calculation, EmployeeGroup, PayHeadType, SalaryOwner};
use ledgerly_api::payroll::vouchers::PostedPayroll;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::payroll::{ListKind, PayrollFeed, PayrollScreen, PayrollTab};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{Books, ReservedGroup};
use s26_payroll_fixture::*;
use time::macros::date;

const ADVANCE: LedgerId = LedgerId(160);

/// The fixture's ledgers, Ravi and his salary details, with no payroll voucher.
fn new_company() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = bare_file();
    ok(api
        .set_payroll_config(&PayrollConfig {
            pf_rate: twelve(),
            pf_establishment: String::new(),
            esi_employer_code: String::new(),
            pt_registration: String::new(),
            registrations: PayrollRegistrations::default(),
        })
        .unwrap());
    ok(api
        .put_employee_group(&EmployeeGroup {
            id: FACTORY,
            name: "Factory".to_owned(),
            under: None,
        })
        .unwrap());
    let mut advance = books(&api).masters.ledgers[&CANTEEN].clone();
    advance.id = ADVANCE;
    "Salary Advance".clone_into(&mut advance.name);
    advance.group = Some(group_id(ReservedGroup::LoansAndAdvancesAsset));
    advance.opening = SignedAmount::dr(rs(5_000));
    let made = api.execute(Command::CreateLedger(advance)).unwrap();
    assert!(!made.is_unsupported(), "{made:?}");
    for h in [
        head(HRA, PayHeadType::Earnings, Calculation::FlatRate),
        head(
            ADVANCE,
            PayHeadType::LoansAndAdvances,
            Calculation::UserDefined,
        ),
    ] {
        ok(api.put_pay_head(&h).unwrap());
    }
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[(HRA, Some(12_000)), (ADVANCE, None)],
        ))
        .unwrap());
    (dir, api)
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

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

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Sends `events` in one frame once the screen is settled, and runs frames until it is again.
/// Returns what the last frame painted.
fn settle(s: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    // Frames still to run once settled: a choice asks for the new voucher in the next frame.
    let mut more = 2;
    for _ in 0..2000 {
        let send = !delivered && !s.busy();
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 1400.0),
                )),
                events: if send { events.to_vec() } else { Vec::new() },
                ..RawInput::default()
            },
            |ui| {
                let _action = s.ui(ui, app);
            },
        );
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
        } else if delivered && !s.busy() {
            if more == 0 {
                return painted;
            }
            more -= 1;
        } else {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    panic!("the screen did not settle: {painted:?}");
}

/// The screen on the process tab, for November 2026.
fn on_process(api: Api) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books(&api)),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    assert!(matches!(s.feed(), PayrollFeed::Ready(_)), "{:?}", s.feed());
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert_eq!(s.tab(), PayrollTab::Process);
    (s, app, painted)
}

fn posted(app: &AppCtx) -> Vec<PostedPayroll> {
    let mut ticket =
        app.api
            .as_ref()
            .unwrap()
            .run(|api: &mut Api| match api.payroll_vouchers().unwrap() {
                Outcome::Value(p) => p,
                Outcome::Unsupported(u) => panic!("{u:?}"),
            });
    for _ in 0..4000 {
        if let Poll::Ready(p) = ticket.poll() {
            return p;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the engine did not answer");
}

fn says(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p.contains(text))
}

/// Chooses Salary Payable from the list Alt+L opens, by typing part of its name.
fn choose_salary_payable(s: &mut PayrollScreen, app: &mut AppCtx) -> Vec<String> {
    settle(s, app, &[key(Key::L, Modifiers::ALT)]);
    assert_eq!(s.pick_list().map(|p| p.kind), Some(ListKind::Ledger));
    settle(s, app, &[Event::Text("salary pay".to_owned())]);
    assert_eq!(s.pick_lines(), vec!["Salary Payable"]);
    settle(s, app, &[key(Key::Enter, Modifiers::NONE)])
}

#[test]
fn a_new_company_posts_its_first_salary_with_an_advance_recovered() {
    let (_dir, api) = new_company();
    let (mut s, mut app, painted) = on_process(api);
    assert!(says(&painted, "Choose the payroll ledger"), "{painted:?}");
    // The list holds the payable, bank and cash ledgers and no expense or advance.
    settle(&mut s, &mut app, &[key(Key::L, Modifiers::ALT)]);
    let lines = s.pick_lines();
    for (name, listed) in [
        ("Salary Payable", true),
        ("State Bank", true),
        ("House Rent Allowance", false),
        ("Salary Advance", false),
    ] {
        assert_eq!(lines.iter().any(|l| l == name), listed, "{name}: {lines:?}");
    }
    settle(&mut s, &mut app, &[key(Key::Escape, Modifiers::NONE)]);
    // With nothing typed the advance is nil, and that is said.
    let painted = choose_salary_payable(&mut s, &mut app);
    assert!(
        says(&painted, "Taken as nil: Salary Advance, Ravi Patil."),
        "{painted:?}"
    );
    // 5,001 is more than the 5,000 owed: the engine's words, and nothing to post.
    "5,001".clone_into(s.typed_mut().text_mut(RAVI, ADVANCE));
    assert!(s.fill_typed());
    let painted = settle(&mut s, &mut app, &[]);
    assert!(says(&painted, "only 5000"), "{painted:?}");
    // 3,000 recovered of 12,000: 9,000 to Salary Payable.
    "3,000".clone_into(s.typed_mut().text_mut(RAVI, ADVANCE));
    assert!(s.fill_typed());
    let painted = settle(&mut s, &mut app, &[]);
    assert!(says(&painted, "9,000.00"), "{painted:?}");
    assert!(!says(&painted, "Taken as nil"), "{painted:?}");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let all = posted(&app);
    assert_eq!(all.len(), 1, "{:?}", s.notice());
    assert_eq!(all[0].record.ledger, SALARY_PAYABLE);
    let w = &all[0].record.workings[0];
    assert_eq!(w.amount_of(ADVANCE), Some(rs(3_000)));
    assert_eq!(w.net, rs(9_000));
    // The amount belonged to that voucher.
    assert_eq!(s.typed_mut().text_mut(RAVI, ADVANCE), "");
    // December fills the ledger in from the voucher posted.
    "01-12-2026".clone_into(&mut s.process_dates_mut().from);
    "31-12-2026".clone_into(&mut s.process_dates_mut().to);
    s.fill_process_dates();
    settle(&mut s, &mut app, &[]);
    let PayrollFeed::Ready(data) = s.feed() else {
        panic!("{:?}", s.feed())
    };
    assert_eq!(data.ledger, Some(SALARY_PAYABLE));
}

#[test]
fn an_amount_not_yet_filled_in_is_not_posted_unseen() {
    let (_dir, api) = new_company();
    let (mut s, mut app, _) = on_process(api);
    choose_salary_payable(&mut s, &mut app);
    // Not an amount: named by its pay head and employee, and nothing is posted.
    "abc".clone_into(s.typed_mut().text_mut(RAVI, ADVANCE));
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(
        s.notice(),
        Some("Not filled: Salary Advance, Ravi Patil: 'abc' is not an amount in rupees")
    );
    assert_eq!(posted(&app).len(), 0);
    // Typed and posted at once: the voucher on show had no recovery, so it is filled first.
    "1,000".clone_into(s.typed_mut().text_mut(RAVI, ADVANCE));
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert!(s.notice().is_some_and(|n| n.starts_with("Not posted")));
    assert_eq!(posted(&app).len(), 0);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let all = posted(&app);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].record.workings[0].net, rs(11_000));
}

#[test]
fn the_voucher_of_a_first_salary_debits_the_pay_and_credits_the_ledger_chosen() {
    // HRA 12,000 Dr; Salary Payable 12,000 Cr, with nothing typed for the advance.
    let (_dir, api) = new_company();
    let (mut s, mut app, _) = on_process(api);
    choose_salary_payable(&mut s, &mut app);
    let PayrollFeed::Ready(data) = s.feed() else {
        panic!("{:?}", s.feed())
    };
    let Some(Outcome::Value(draft)) = &data.draft else {
        panic!("{:?}", data.draft)
    };
    let lines: Vec<(LedgerId, DrCr, Paise)> = draft
        .voucher
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount))
        .collect();
    assert_eq!(
        lines,
        vec![
            (HRA, DrCr::Dr, rs(12_000)),
            (SALARY_PAYABLE, DrCr::Cr, rs(12_000))
        ]
    );
}
