//! Round s110: the keys of payment, receipt, sales and Other vouchers open a voucher from every
//! screen that does not use them itself, as contra, journal and purchase always did.
//!
//! Provenance: behaviour `derived` from the product's keyboard page
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05): F5
//! Payment, F6 Receipt, F8 Sales and F10 Other vouchers. A report's own F6 (Monthly, the
//! Accounting FAQ) and F10 (Budget Variance, the budgets page) stay the report's.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_api::{Api, Command, ReportKind};
use ledgerly_app::shell::navigate::report_screen;
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_core::{Clock, LedgerId};
use ledgerly_model::ReservedGroup;
use s23_fixture::{company, ok, plain};
use time::OffsetDateTime;

const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
const TILL: LedgerId = LedgerId(41);
const BACKUPS: &str = "Backups and updates";

/// What happened when a company was opened waits in one place for the whole program until a Home
/// shows it, so the tests that open one go one at a time.
static OPENING: Mutex<()> = Mutex::new(());

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    ctx.run_ui(input, |ui| shell.show(ui))
        .drop_without_applying_deltas();
}

fn press(ctx: &egui::Context, shell: &mut Shell, key: Key) {
    let event = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(ctx, shell, vec![event]);
    for _ in 0..3 {
        frame(ctx, shell, Vec::new());
    }
}

fn until(ctx: &egui::Context, shell: &mut Shell, what: &str, done: impl Fn(&mut Shell) -> bool) {
    let start = Instant::now();
    while !done(shell) {
        frame(ctx, shell, Vec::new());
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{what}: {:?}, {:?}",
            top(shell),
            shell.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The title of the screen on top.
fn top(shell: &Shell) -> String {
    let stack = shell.tabs().active_stack().unwrap();
    stack.top_title(shell.tr())
}

/// A company file with a till, made as an older version made one: without the predefined ledgers.
fn file(stem: &str) -> PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s110_voucher_keys");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let mut api = Api::create(&path, &company(), CLOCK).unwrap();
    let till = plain(TILL, "Till", ReservedGroup::CashInHand);
    ok(api.execute(Command::CreateLedger(till)));
    path
}

/// The company opened for the first time by this version: upgraded, on Backups and updates.
fn upgraded(stem: &str) -> (egui::Context, Shell) {
    let _alone = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut welcome = WelcomeScreen::with_clock(CLOCK);
    welcome.set_open_path(file(stem).to_string_lossy());
    welcome.start_open();
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(welcome));
    until(&ctx, &mut shell, "the upgraded company opens", |s| {
        s.app_ctx_mut().books.is_some() && top(s) == BACKUPS
    });
    (ctx, shell)
}

/// The company with the report `kind` open.
fn report(stem: &str, kind: ReportKind) -> (egui::Context, Shell) {
    let api = Api::open(&file(stem)).unwrap();
    let screen = report_screen(kind, &ok(api.books())).unwrap();
    let mut shell = Shell::new(Box::new(screen));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    let ctx = egui::Context::default();
    shell.sync_books();
    until(&ctx, &mut shell, "the books load", |s| {
        s.app_ctx_mut().books.is_some()
    });
    for _ in 0..20 {
        frame(&ctx, &mut shell, Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    (ctx, shell)
}

fn enters_vouchers(shell: &Shell) -> bool {
    let stack = shell.tabs().active_stack().unwrap();
    stack.top_enters_vouchers()
}

#[test]
fn an_upgraded_company_opens_a_voucher_from_backups_and_updates() {
    for key in [Key::F5, Key::F6, Key::F8, Key::F10] {
        let (ctx, mut shell) = upgraded(&format!("upgraded_{}", key.name()));
        press(&ctx, &mut shell, key);
        assert!(enters_vouchers(&shell), "{key:?}: {:?}", top(&shell));
    }
}

#[test]
fn a_key_pressed_in_a_text_field_opens_nothing_there() {
    let (ctx, mut shell) = upgraded("text_field");
    // Tab goes round the screen until a text field has the keyboard.
    for _ in 0..60 {
        if ctx.text_edit_focused() {
            break;
        }
        press(&ctx, &mut shell, Key::Tab);
    }
    assert!(ctx.text_edit_focused(), "no text field on the screen");
    for key in [Key::F5, Key::F6, Key::F8, Key::F10] {
        press(&ctx, &mut shell, key);
        assert_eq!(top(&shell), BACKUPS, "{key:?}");
    }
}

#[test]
fn a_reports_own_key_stays_the_reports_and_its_other_keys_open_a_voucher() {
    // F6 on a ledger's vouchers is Monthly, F10 on the trial balance Budget Variance.
    let (ctx, mut shell) = report("own_f6", ReportKind::LedgerVouchers(TILL));
    press(&ctx, &mut shell, Key::F6);
    until(&ctx, &mut shell, "F6 opens the monthly summary", |s| {
        top(s) == "Ledger Monthly Summary: Till"
    });
    let (ctx, mut shell) = report("own_f10", ReportKind::TrialBalance);
    press(&ctx, &mut shell, Key::F10);
    assert_eq!(top(&shell), "List of Budgets");

    let (ctx, mut shell) = report("free_f8", ReportKind::TrialBalance);
    press(&ctx, &mut shell, Key::F8);
    assert!(enters_vouchers(&shell), "F8: {:?}", top(&shell));
}
