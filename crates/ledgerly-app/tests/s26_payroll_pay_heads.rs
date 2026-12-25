//! S26 cp4: pay heads on the payroll screen's Masters tab (mock `payroll.pay-head-list`,
//! `payroll.pay-head-attendance`, `payroll.pay-head-computed`, `payroll.pay-head-pt` and
//! `payroll.pay-head-refused`, design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, from the payroll sample (crates/ledgerly-sample/src/payroll.rs):
//! its twelve pay heads by name are Basic Pay, EDLI Contribution, Employee ESI @ 0.75%, Employee
//! PF @ 12%, Employer EPF, Employer EPS @ 8.33%, Employer ESI @ 3.25%, House Rent Allowance, PF
//! Admin Charges, Professional Tax, Staff Salary and TDS on Salary. The fields follow the pay head
//! help pages, read 2026-11-30:
//! * <https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>
//!   (Basic Pay: Earnings for Employees, Under Indirect Expenses, Affect net salary Yes, On
//!   Attendance of Present, Months, As per Calendar Period; HRA As Computed Value On Specified
//!   Formula with a Percentage slab from an Effective From date);
//! * <https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/> (Professional
//!   Tax: Employees' Statutory Deductions, statutory pay type Professional Tax, Registration
//!   Number, As Computed Value On Current Earnings Total).
//!
//! The refusal's words are the API's (`ledgerly_payroll::check::check_pay_head`): a rule-pack
//! statutory type on Flat Rate is refused with "Professional Tax: the rates, ceilings and rounding
//! come from the law; choose the wages it is worked on, not slabs", shown as the tab's "Not saved:
//! {what}: {reason}".
//!
//! Test first: see the commit message and `$TMPDIR/cp4-fail-2.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_api::payroll::masters::PayrollMasters;
use ledgerly_api::payroll::pay_heads::PayHeadLedger;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn,
    IncomeType, PayHead, PayHeadType, PerDayBasis, Rounding, RoundingMethod, Slab, SlabRevision,
    SlabValue, TaxBasis,
};
use ledgerly_app::screens::payroll::{
    CalcKind, HeadPick, PayHeadDraft, PayMasterKind, PayrollFeed, PayrollScreen, PayrollTab,
    PerDayKind,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, GroupId, LedgerId, Outcome, Paise, Rate};
use ledgerly_model::ReservedGroup;
use ledgerly_sample::payroll::{BASIC, HRA, PRESENT, PT};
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

fn value<T: std::fmt::Debug>(out: Result<Outcome<T>, ledgerly_api::ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// The id of the reserved group `g` in the file.
fn group(api: &Api, g: ReservedGroup) -> GroupId {
    value(api.books())
        .masters
        .groups
        .values()
        .find(|x| x.reserved == Some(g))
        .map(|x| x.id)
        .unwrap()
}

fn app(api: Api) -> AppCtx {
    let books = value(api.books());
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
            if matches!(screen.ui(ui, app), ScreenAction::Pop) {
                panic!("the screen popped");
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

/// The ledger names the screen read.
fn names(s: &PayrollScreen) -> BTreeMap<LedgerId, String> {
    match s.feed() {
        PayrollFeed::Ready(d) => d.names.clone(),
        other @ (PayrollFeed::Loading
        | PayrollFeed::NotSet { .. }
        | PayrollFeed::NotMaintained { .. }
        | PayrollFeed::Failed(_)) => {
            panic!("{other:?}")
        }
    }
}

/// The screen on the Masters tab, on the pay heads, with the file `api`.
fn on_pay_heads(api: Api) -> (PayrollScreen, AppCtx, Vec<String>) {
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let mut painted = settle(&mut s, &mut app, &[plain(Key::Num7)]);
    assert_eq!(s.tab(), PayrollTab::Masters);
    for _ in 0..PayMasterKind::ALL.len() {
        if s.masters().kind() == PayMasterKind::PayHeads {
            break;
        }
        painted = settle(&mut s, &mut app, &[key(Key::ArrowRight, Modifiers::ALT)]);
    }
    assert_eq!(s.masters().kind(), PayMasterKind::PayHeads);
    (s, app, painted)
}

fn draft(s: &mut PayrollScreen) -> &mut PayHeadDraft {
    &mut s.masters_mut().pay_head_mut().unwrap().draft
}

fn rupee() -> Rounding {
    Rounding {
        method: RoundingMethod::Normal,
        limit: Paise::new(100),
    }
}

/// Moves the cursor to the row named `name`, one row a frame.
fn cursor_to(s: &mut PayrollScreen, app: &mut AppCtx, name: &str) {
    for _ in 0..20 {
        if s.cursor_label(app).as_deref() == Some(name) {
            return;
        }
        settle(s, app, &[plain(Key::ArrowDown)]);
    }
    panic!("no row named {name}");
}

#[test]
fn the_pay_heads_are_listed_by_name() {
    let (_s, _app, painted) = on_pay_heads(file("s26_ph_list.ledgerly"));
    assert_all(
        &painted,
        &[
            "Pay heads",
            "Basic Pay",
            "Professional Tax",
            "TDS on Salary",
            "Earnings for Employees",
            "Employees' Statutory Deductions",
            "Indirect Expenses",
            "On Attendance",
            "Flat Rate",
            "As Computed Value",
            "As Per Income Tax Slab",
        ],
    );
}

#[test]
fn basic_pay_on_attendance_is_created_through_the_form_with_its_ledger() {
    let api = file("s26_ph_create.ledgerly");
    let expenses = group(&api, ReservedGroup::IndirectExpenses);
    let (mut s, mut app, _) = on_pay_heads(api);
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert!(
        s.masters().pay_head().is_some(),
        "Alt+C opened no pay head form"
    );
    assert!(has(&painted, "Pay head creation"), "{painted:?}");
    let d = draft(&mut s);
    "Contract Basic Pay".clone_into(&mut d.name);
    d.kind = Some(PayHeadType::Earnings);
    d.income = Some(IncomeType::Fixed);
    d.under = Some(expenses);
    d.affects_net = Some(true);
    d.taxable = Some(true);
    d.calculation = Some(CalcKind::OnAttendance);
    d.attendance = Some(PRESENT);
    d.period = Some(CalcPeriod::Months);
    d.per_day = Some(PerDayKind::CalendarPeriod);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Contract Basic Pay"));
    assert!(s.masters().pay_head().is_none(), "the form stayed open");
    let id = names(&s)
        .into_iter()
        .find(|(_, n)| n == "Contract Basic Pay")
        .map(|(id, _)| id);
    assert!(id.is_some(), "no ledger named Contract Basic Pay");
    let id = id.unwrap();
    // provenance: derived, by hand: the fields picked above; the create form starts with no
    // rounding ("Not Applicable", limit one rupee), no gratuity and no payslip name.
    let wanted = PayHead {
        ledger: id,
        kind: PayHeadType::Earnings,
        income: IncomeType::Fixed,
        affects_net: true,
        gratuity: false,
        statutory: None,
        calculation: Calculation::OnAttendance {
            attendance: PRESENT,
            period: CalcPeriod::Months,
            per_day: PerDayBasis::CalendarPeriod,
        },
        rounding: Rounding {
            method: RoundingMethod::NotApplicable,
            limit: Paise::new(100),
        },
        taxable: true,
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_api::payroll::rules::masters::TaxComponent::default(),
        payslip_name: String::new(),
        registration: String::new(),
    };
    assert_eq!(masters(&s).pay_heads.get(&id), Some(&wanted));
}

/// Ctrl+Enter on the cursor row, then Ctrl+A with nothing changed: the save happens and every
/// master and ledger name reads back the same.
fn alter_untouched(s: &mut PayrollScreen, app: &mut AppCtx, name: &str) {
    cursor_to(s, app, name);
    let before = (masters(s), names(s));
    settle(s, app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().pay_head().is_some(),
        "Ctrl+Enter opened no pay head form on {name}"
    );
    settle(s, app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some(format!("Saved: {name}").as_str()));
    assert!(s.masters().pay_head().is_none(), "the form stayed open");
    assert_eq!((masters(s), names(s)), before, "{name} changed");
}

#[test]
fn an_untouched_alter_of_every_sample_pay_head_keeps_every_field() {
    let (mut s, mut app, _) = on_pay_heads(file("s26_ph_alter_sample.ledgerly"));
    for name in [
        "Basic Pay",
        "EDLI Contribution",
        "Employee ESI @ 0.75%",
        "Employee PF @ 12%",
        "Employer EPF",
        "Employer EPS @ 8.33%",
        "Employer ESI @ 3.25%",
        "House Rent Allowance",
        "PF Admin Charges",
        "Professional Tax",
        "Staff Salary",
        "TDS on Salary",
    ] {
        alter_untouched(&mut s, &mut app, name);
        // Back to the top for the next name.
        for _ in 0..12 {
            settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
        }
    }
}

/// "Special Allowance Pay": a computed earning on a formula.
fn special_allowance() -> PayHead {
    // provenance: derived. A formula that adds and subtracts, with two slab revisions (a
    // percentage, then an amount over a band); every display field and flag away from its
    // default.
    PayHead {
        ledger: LedgerId(0),
        kind: PayHeadType::Earnings,
        income: IncomeType::Variable,
        affects_net: true,
        gratuity: true,
        statutory: None,
        calculation: Calculation::Computed {
            compute: ComputeOn::Formula {
                add: vec![BASIC, HRA],
                subtract: vec![PT],
            },
            revisions: vec![
                SlabRevision {
                    from: date!(2026 - 04 - 01),
                    slabs: vec![Slab {
                        greater_than: Paise::ZERO,
                        up_to: None,
                        value: SlabValue::Percent(Rate(Decimal::from(40))),
                    }],
                },
                SlabRevision {
                    from: date!(2026 - 10 - 01),
                    slabs: vec![
                        Slab {
                            greater_than: Paise::ZERO,
                            up_to: Some(Paise::new(1_500_000)),
                            value: SlabValue::Amount(Paise::new(250_050)),
                        },
                        Slab {
                            greater_than: Paise::new(1_500_000),
                            up_to: None,
                            value: SlabValue::Percent(Rate(Decimal::new(125, 1))),
                        },
                    ],
                },
            ],
        },
        rounding: Rounding {
            method: RoundingMethod::Downward,
            limit: Paise::new(500),
        },
        taxable: false,
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_api::payroll::rules::masters::TaxComponent::default(),
        payslip_name: "Special Allowance".to_owned(),
        registration: String::new(),
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a pay head of each calculation, every field written out"
)]
fn an_untouched_alter_of_each_calculation_variant_keeps_every_field() {
    let mut api = file("s26_ph_alter_variants.ledgerly");
    let expenses = group(&api, ReservedGroup::IndirectExpenses);
    let liabilities = group(&api, ReservedGroup::CurrentLiabilities);
    let calendar = AttendanceTypeId(9);
    match api
        .put_attendance_type(&AttendanceType {
            id: calendar,
            name: "Shop Calendar".to_owned(),
            under: None,
            kind: AttendanceKind::UserDefinedCalendar,
            unit: String::new(),
        })
        .unwrap()
    {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let formula = special_allowance();
    let calendar_days = PayHead {
        ledger: LedgerId(0),
        kind: PayHeadType::Earnings,
        income: IncomeType::Fixed,
        affects_net: true,
        gratuity: false,
        statutory: None,
        calculation: Calculation::OnAttendance {
            attendance: PRESENT,
            period: CalcPeriod::Months,
            per_day: PerDayBasis::UserDefinedCalendar { calendar },
        },
        rounding: rupee(),
        taxable: true,
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_api::payroll::rules::masters::TaxComponent::default(),
        payslip_name: String::new(),
        registration: String::new(),
    };
    let user_defined = PayHead {
        ledger: LedgerId(0),
        kind: PayHeadType::LoansAndAdvances,
        income: IncomeType::Fixed,
        affects_net: true,
        gratuity: false,
        statutory: None,
        calculation: Calculation::UserDefined,
        rounding: rupee(),
        taxable: false,
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_api::payroll::rules::masters::TaxComponent::default(),
        payslip_name: String::new(),
        registration: String::new(),
    };
    let days26 = PayHead {
        calculation: Calculation::OnAttendance {
            attendance: PRESENT,
            period: CalcPeriod::Days,
            per_day: PerDayBasis::UserDefined { days: 26 },
        },
        ..calendar_days.clone()
    };
    for (name, under, head) in [
        ("Special Allowance Pay", expenses, &formula),
        ("Calendar Wages", expenses, &calendar_days),
        ("Salary Advance", liabilities, &user_defined),
        ("Daily Wages", expenses, &days26),
    ] {
        let ledger = PayHeadLedger {
            name: name.to_owned(),
            under,
        };
        value(api.create_pay_head(&ledger, head));
    }
    let (mut s, mut app, _) = on_pay_heads(api);
    for name in [
        "Calendar Wages",
        "Daily Wages",
        "Salary Advance",
        "Special Allowance Pay",
    ] {
        alter_untouched(&mut s, &mut app, name);
    }
}

#[test]
fn a_statutory_head_on_flat_rate_shows_the_apis_refusal() {
    let (mut s, mut app, _) = on_pay_heads(file("s26_ph_refused.ledgerly"));
    cursor_to(&mut s, &mut app, "Professional Tax");
    let before = (masters(&s), names(&s));
    let painted = settle(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    assert!(
        s.masters().pay_head().is_some(),
        "Ctrl+Enter opened no pay head form"
    );
    // provenance: ledgerly_payroll::masters::StatutoryType::rule_pack_statement for PT.
    assert!(
        has(
            &painted,
            "From the rule pack: the slab of the employee's professional tax state for the month's salary (Maharashtra, Gujarat, West Bengal up to September 2026, Karnataka, Telangana, Andhra Pradesh, Nagaland and Assam up to March 2025; other states are refused)."
        ),
        "{painted:?}"
    );
    draft(&mut s).calculation = Some(CalcKind::FlatRate);
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let refusal = "Not saved: Pay head: Professional Tax: the rates, ceilings and rounding come from the law; choose the wages it is worked on, not slabs";
    assert_eq!(s.notice(), Some(refusal));
    assert!(has(&painted, refusal), "{painted:?}");
    assert!(s.masters().pay_head().is_some(), "the form closed");
    assert_eq!((masters(&s), names(&s)), before);
}

#[test]
fn the_pick_lists_choose_the_pay_head_type_and_the_calculation_type() {
    let api = file("s26_ph_pick.ledgerly");
    let expenses = group(&api, ReservedGroup::IndirectExpenses);
    let (mut s, mut app, _) = on_pay_heads(api);
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    let d = draft(&mut s);
    "Washing Allowance".clone_into(&mut d.name);
    d.income = Some(IncomeType::Fixed);
    d.under = Some(expenses);
    d.affects_net = Some(true);
    s.open_head_pick(HeadPick::Kind);
    // Nothing picked yet: the cursor starts on the first line, Earnings for Employees.
    assert_eq!(
        s.masters().pay_head().unwrap().pick(),
        Some((HeadPick::Kind, 0))
    );
    // Two frames: egui sizes a floating list unseen on the first frame it is shown.
    let painted = settle(
        &mut s,
        &mut app,
        &[Event::PointerMoved(egui::pos2(1.0, 1.0))],
    );
    assert_all(
        &painted,
        &[
            "Pay head type",
            "Earnings for Employees",
            "Reimbursements to Employees",
            "Gratuity",
        ],
    );
    // Down to Reimbursements to Employees, the help's second type.
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    s.open_head_pick(HeadPick::Calculation);
    // The help's list: As Computed Value, As Per Income Tax Slab, As User Defined Value, Flat
    // Rate, On Attendance, On Production. Three down is Flat Rate.
    assert_eq!(
        s.masters().pay_head().unwrap().pick(),
        Some((HeadPick::Calculation, 0))
    );
    for _ in 0..3 {
        settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    }
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Washing Allowance"));
    let id = names(&s)
        .into_iter()
        .find(|(_, n)| n == "Washing Allowance")
        .map(|(id, _)| id)
        .unwrap();
    let made = masters(&s).pay_heads[&id].clone();
    assert_eq!(made.kind, PayHeadType::Reimbursements);
    assert_eq!(made.calculation, Calculation::FlatRate);
}

#[test]
fn deleting_a_pay_head_in_use_shows_the_apis_refusal_and_an_unused_one_goes() {
    let api = file("s26_ph_delete.ledgerly");
    let expenses = group(&api, ReservedGroup::IndirectExpenses);
    let (mut s, mut app, _) = on_pay_heads(api);
    let before = (masters(&s), names(&s));
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    // provenance: derived, by hand from Api::delete_pay_head (pay_head_uses): Basic Pay is in
    // the Factory group's salary details and in Employee PF @ 12%'s formula.
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(
        notice.starts_with(
            "Not deleted: Pay head: Basic Pay is in use: salary details of Factory; the formulas of Employee PF @ 12%"
        ),
        "{notice:?}"
    );
    assert_eq!((masters(&s), names(&s)), before);
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    let d = draft(&mut s);
    "Uniform Allowance".clone_into(&mut d.name);
    d.kind = Some(PayHeadType::Reimbursements);
    d.income = Some(IncomeType::Fixed);
    d.under = Some(expenses);
    d.affects_net = Some(true);
    d.calculation = Some(CalcKind::UserDefined);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Saved: Uniform Allowance"));
    cursor_to(&mut s, &mut app, "Uniform Allowance");
    settle(&mut s, &mut app, &[key(Key::D, Modifiers::ALT)]);
    settle(&mut s, &mut app, &[plain(Key::Y)]);
    assert_eq!(s.notice(), Some("Deleted: Uniform Allowance"));
    assert!(
        !names(&s).values().any(|n| n == "Uniform Allowance"),
        "the ledger is still there"
    );
    assert_eq!((masters(&s), names(&s)), before);
}

#[test]
fn the_pay_slip_shows_the_payslip_name() {
    let mut api = file("s26_ph_slip.ledgerly");
    let expenses = group(&api, ReservedGroup::IndirectExpenses);
    let mut hra = value(api.payroll_masters().map(Outcome::Value)).pay_heads[&HRA].clone();
    "HRA".clone_into(&mut hra.payslip_name);
    value(api.alter_pay_head(
        &PayHeadLedger {
            name: "House Rent Allowance".to_owned(),
            under: expenses,
        },
        &hra,
    ));
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(s.tab(), PayrollTab::PaySlip);
    // provenance: derived — "Name to be displayed in payslip" (help, Basic Pay page).
    assert!(has(&painted, "HRA"), "{painted:?}");
    assert!(!has(&painted, "House Rent Allowance"), "{painted:?}");
    assert!(has(&painted, "Basic Pay"), "{painted:?}");
}
