//! S26: the budgets screen: a budget and its lines set in the app, and the Budget Variance it
//! opens.
//!
//! Source, read 2026-11-30: `help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/`
//! (a budget is a Name, Under and a Period of Budget, with budgets for groups and ledgers On Nett
//! Transactions or On Closing Balance). The words and keys are the mock's `budgets.*` states
//! (design/mock-v2/index.html, `SCREENS['budgets']`).
//!
//! Provenance: `derived`. The lines asserted are the ones typed into the forms here; the amounts
//! are the typed rupees times 100 paise.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::Api;
use ledgerly_app::screens::budgets::{BudgetsScreen, BudgetsState, Form, parse_rupees};
use ledgerly_app::shell::navigate::{self, BUDGETS_KEY};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount};
use time::OffsetDateTime;

fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

/// The sample company and the screen once it has read the budgets.
fn opened() -> (tempfile::TempDir, BudgetsScreen, AppCtx, egui::Context) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let api: Api =
        ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are not readable");
    };
    let worker = ApiWorker::spawn(api).unwrap();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = BudgetsScreen::new();
    let ctx = egui::Context::default();
    frames_until(&mut screen, &mut app, &ctx, None, "read", settled);
    (dir, screen, app, ctx)
}

fn settled(s: &BudgetsScreen) -> bool {
    !matches!(s.state(), BudgetsState::Loading) && !s.is_busy()
}

/// Runs frames, the first with `input`, until `done`; returns whether a frame pushed a screen.
fn frames_until(
    screen: &mut BudgetsScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&BudgetsScreen) -> bool,
) -> bool {
    let start = Instant::now();
    let mut pushed = false;
    loop {
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            if let ScreenAction::Push(_) = screen.ui(ui, app) {
                pushed = true;
            }
        });
        o.drop_without_applying_deltas();
        if done(screen) {
            return pushed;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out: {what}; state {:?}, note {:?}, form {:?}, error {:?}",
            screen.state(),
            screen.note(),
            screen.form(),
            screen.form_error()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_form(screen: &mut BudgetsScreen, app: &mut AppCtx, ctx: &egui::Context, key: Key) {
    frames_until(
        screen,
        app,
        ctx,
        Some(press(key, Modifiers::ALT)),
        "form",
        |s| s.form().is_some(),
    );
}

fn save(screen: &mut BudgetsScreen, app: &mut AppCtx, ctx: &egui::Context, what: &str) {
    frames_until(
        screen,
        app,
        ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        what,
        settled,
    );
}

fn with_plan(screen: &mut BudgetsScreen, app: &mut AppCtx, ctx: &egui::Context) {
    open_form(screen, app, ctx, Key::C);
    let Some(Form::Budget(form)) = screen.form_mut() else {
        panic!("no budget form: {:?}", screen.form());
    };
    "Plan 2026-27".clone_into(&mut form.name);
    "01-04-2026".clone_into(&mut form.from);
    "31-03-2027".clone_into(&mut form.to);
    save(screen, app, ctx, "budget saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(screen.note(), Some("Created the budget Plan 2026-27."));
}

#[test]
fn a_budget_and_its_line_set_in_the_app_are_listed() {
    let (_dir, mut screen, mut app, ctx) = opened();
    assert_eq!(screen.budgets(), []);
    with_plan(&mut screen, &mut app, &ctx);
    open_form(&mut screen, &mut app, &ctx, Key::L);
    let Some(Form::Line(form)) = screen.form_mut() else {
        panic!("no line form: {:?}", screen.form());
    };
    // The budget on the cursor is filled in.
    assert_eq!(form.budget, "Plan 2026-27");
    "Rent".clone_into(&mut form.master);
    "Nett transactions".clone_into(&mut form.how);
    "3,00,000".clone_into(&mut form.amount);
    "Dr".clone_into(&mut form.side);
    save(&mut screen, &mut app, &ctx, "line saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Set the budget of Rent in Plan 2026-27.")
    );
    let budgets = screen.budgets();
    assert_eq!(budgets.len(), 1);
    assert_eq!(budgets[0].under, None);
    let lines: Vec<(&str, &str, SignedAmount)> = budgets[0]
        .lines
        .iter()
        .map(|l| (l.master.as_str(), l.how.as_str(), l.amount))
        .collect();
    assert_eq!(
        lines,
        [(
            "Rent",
            "On Nett Transactions",
            SignedAmount::dr(Paise::new(30_000_000))
        )]
    );
}

#[test]
fn a_line_on_a_name_that_is_nothing_is_refused_and_the_form_stays() {
    let (_dir, mut screen, mut app, ctx) = opened();
    with_plan(&mut screen, &mut app, &ctx);
    open_form(&mut screen, &mut app, &ctx, Key::L);
    let Some(Form::Line(form)) = screen.form_mut() else {
        panic!("no line form");
    };
    "No such ledger".clone_into(&mut form.master);
    "Closing balance".clone_into(&mut form.how);
    "10".clone_into(&mut form.amount);
    "Dr".clone_into(&mut form.side);
    save(&mut screen, &mut app, &ctx, "refused");
    assert!(screen.form().is_some());
    assert_eq!(
        screen.form_error(),
        Some("Not saved: there is no group, ledger or cost centre named No such ledger")
    );
    assert_eq!(screen.budgets()[0].lines, []);
}

#[test]
fn enter_opens_the_budget_variance_and_alt_d_removes_the_budget() {
    let (_dir, mut screen, mut app, ctx) = opened();
    with_plan(&mut screen, &mut app, &ctx);
    let pushed = frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::NONE)),
        "variance",
        |_| true,
    );
    assert!(pushed, "Enter did not open the variance");
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::D, Modifiers::ALT)),
        "removed",
        |s| settled(s) && s.budgets().is_empty(),
    );
    assert_eq!(screen.note(), Some("Removed the budget Plan 2026-27."));
}

#[test]
fn amounts_take_rupees_with_at_most_two_places() {
    // provenance: derived. 25,000.50 rupees is 25,00,050 paise.
    assert_eq!(parse_rupees("25,000.50"), Ok(Paise::new(2_500_050)));
    assert!(parse_rupees("10.005").is_err());
    assert!(parse_rupees("-1").is_err());
}

#[test]
fn the_palette_opens_the_screen() {
    let (_dir, _screen, app, _ctx) = opened();
    let opened = navigate::screen_for_key(BUDGETS_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(opened.title(&ledgerly_app::i18n::Tr::default()), "Budgets");
}

/// T opens the Trial Balance with the budget's columns
/// (`help.tallysolutions.com/budgets/`: the Trial Balance shows Budget, Actuals and Budget
/// Variance for a chosen budget; read 2026-11-30).
#[test]
fn t_opens_the_trial_balance_with_the_budgets_columns() {
    let (_dir, mut screen, mut app, ctx) = opened();
    with_plan(&mut screen, &mut app, &ctx);
    let mut pushed = None;
    let o = ctx.run_ui(press(Key::T, Modifiers::NONE), |ui| {
        if let ScreenAction::Push(s) = screen.ui(ui, &mut app) {
            pushed = Some(s);
        }
    });
    o.drop_without_applying_deltas();
    let mut pushed = pushed.expect("T did not open a report");
    // The report loads on the worker; its title is the engine's once it has.
    let tr = ledgerly_app::i18n::Tr::default();
    let start = Instant::now();
    while pushed.title(&tr) == "Report" {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the report did not load"
        );
        let o = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = pushed.ui(ui, &mut app);
        });
        o.drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pushed.title(&tr), "Trial Balance (Plan 2026-27)");
}

/// Runs frames on `screen`, the first with `input`, until `done`; returns the first action that
/// was not `Stay`.
fn drive(
    screen: &mut Box<dyn Screen>,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&dyn Screen, &Option<ScreenAction>) -> bool,
) -> Option<ScreenAction> {
    let start = Instant::now();
    let mut action = None;
    loop {
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let a = screen.ui(ui, app);
            if action.is_none() && !matches!(a, ScreenAction::Stay) {
                action = Some(a);
            }
        });
        o.drop_without_applying_deltas();
        if done(screen.as_ref(), &action) {
            return action;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{what} timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The Trial Balance, once computed.
fn trial_balance(app: &mut AppCtx, ctx: &egui::Context) -> Box<dyn Screen> {
    let target = ledgerly_app::palette::PaletteTarget::Report("trial-balance".to_owned());
    let mut tb = navigate::open_target(&target, app).unwrap();
    let tr = ledgerly_app::i18n::Tr::default();
    drive(&mut tb, app, ctx, None, "trial balance", |s, _| {
        s.title(&tr) == "Trial balance" && s.cursor_label(&AppCtx::default()).is_some()
    });
    tb
}

// Source: help.tallysolutions.com/budgets/ (last updated 2026-11-19, read 2026-11-30): "Open
// Trial Balance > F10 (Budget Variance) and select the budget from the List of Budgets". The
// screenshot keeps the report's own date ("For 1-Apr-23"). Mock: `budget-list.default`,
// `budget-columns.as-at`.
#[test]
fn f10_on_the_trial_balance_lists_the_budgets_and_opens_its_columns_at_its_own_date() {
    let (_dir, mut screen, mut app, ctx) = opened();
    with_plan(&mut screen, &mut app, &ctx);
    let tr = ledgerly_app::i18n::Tr::default();
    let mut tb = trial_balance(&mut app, &ctx);
    let tb_period = tb.subtitle(&tr);
    let pushed = drive(
        &mut tb,
        &mut app,
        &ctx,
        Some(press(Key::F10, Modifiers::NONE)),
        "F10",
        |_, a| a.is_some(),
    );
    let Some(ScreenAction::Push(mut list)) = pushed else {
        panic!("F10 did not open the list of budgets");
    };
    assert_eq!(list.title(&tr), "List of Budgets");
    drive(&mut list, &mut app, &ctx, None, "list", |s, _| {
        s.cursor_label(&AppCtx::default()).is_some()
    });
    assert_eq!(
        list.cursor_label(&AppCtx::default()).as_deref(),
        Some("Plan 2026-27")
    );
    let opened = drive(
        &mut list,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::NONE)),
        "Enter",
        |_, a| a.is_some(),
    );
    let Some(ScreenAction::Replace(mut report)) = opened else {
        panic!("Enter did not open the trial balance with the budget's columns");
    };
    drive(&mut report, &mut app, &ctx, None, "report", |s, _| {
        s.title(&tr) != "Report"
    });
    assert_eq!(report.title(&tr), "Trial Balance (Plan 2026-27)");
    // The Trial Balance's own period, not the budget's 1 April 2026 to 31 March 2027.
    let sub = report.subtitle(&tr).unwrap();
    assert!(
        !sub.contains("2027"),
        "{sub} (the trial balance: {tb_period:?})"
    );
}

#[test]
fn f10_without_a_budget_says_there_is_none() {
    let (_dir, _screen, mut app, ctx) = opened();
    let tr = ledgerly_app::i18n::Tr::default();
    let mut tb = trial_balance(&mut app, &ctx);
    let pushed = drive(
        &mut tb,
        &mut app,
        &ctx,
        Some(press(Key::F10, Modifiers::NONE)),
        "F10",
        |_, a| a.is_some(),
    );
    let Some(ScreenAction::Push(mut list)) = pushed else {
        panic!("F10 did not open the list of budgets");
    };
    // Give the list time to read the (empty) budgets, then Enter opens nothing.
    let start = Instant::now();
    let action = drive(&mut list, &mut app, &ctx, None, "list", |_, _| {
        start.elapsed() > Duration::from_millis(500)
    });
    assert!(action.is_none());
    let action = drive(
        &mut list,
        &mut app,
        &ctx,
        Some(press(Key::Enter, Modifiers::NONE)),
        "Enter",
        |_, _| true,
    );
    assert!(action.is_none(), "Enter opened a report without a budget");
    assert_eq!(list.cursor_label(&AppCtx::default()), None);
    assert_eq!(list.title(&tr), "List of Budgets");
}

/// Round s110, `derived`: the form for Rent opened when the budget had no line on it. Another
/// program sets Rs 2,00,000 = 2,00,00,000 paise there. Rs 3,00,000 typed here would replace a
/// figure this user never saw, so it is refused and hers stays.
#[test]
fn a_line_another_user_set_meanwhile_is_not_replaced() {
    use ledgerly_api::{BudgetBasis, BudgetLine, BudgetTarget};
    let (dir, mut screen, mut app, ctx) = opened();
    with_plan(&mut screen, &mut app, &ctx);
    open_form(&mut screen, &mut app, &ctx, Key::L);
    let Some(Form::Line(form)) = screen.form_mut() else {
        panic!("no line form");
    };
    "Rent".clone_into(&mut form.master);
    "Nett transactions".clone_into(&mut form.how);
    "3,00,000".clone_into(&mut form.amount);
    "Dr".clone_into(&mut form.side);

    let mut other = Api::open(&dir.path().join("sample.ledgerly")).unwrap();
    let books = app.books.as_ref().unwrap();
    let mut named = books.masters.ledgers.values().filter(|l| l.name == "Rent");
    let line = BudgetLine {
        target: BudgetTarget::Ledger {
            ledger: named.next().unwrap().id,
            basis: BudgetBasis::NettTransactions,
        },
        amount: SignedAmount::dr(Paise::new(20_000_000)),
    };
    let set = other.set_budget_line("Plan 2026-27", line.clone()).unwrap();
    assert_eq!(set, Outcome::Value(()));

    save(&mut screen, &mut app, &ctx, "refused");
    let why = screen.form_error().unwrap();
    assert!(why.contains("changed after it was opened here"), "{why}");
    other.catch_up().unwrap();
    assert_eq!(other.budgets().unwrap()[0].lines, [line]);
}
