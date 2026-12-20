//! Round s104: several vouchers from marked statement lines on the bank screen (mock states
//! `bank.marked-lines`, `bank.multi-voucher` and `bank.multi-refused`, `bankMultiDialog()` in
//! `design/mock-v2/index.html`), driven by keys.
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/auto-create-vouchers/ (the transactions are
//! selected; each gets a ledger, or all share a Common Ledger; one save makes the vouchers). The
//! page names no keys for marking and no words for a refusal: Space marks (the app's own), the
//! dialog's words are the mock's.
//!
//! The company is written here: the bank ledger opens at Rs 1,000.00 and no voucher is posted. The
//! MT940 statement (rows are the file's line numbers): row 4, a credit of 10,00 on 5 Apr; row 5, a
//! credit of 20,00 on 20 Apr; row 6, a debit of 5,00 on 28 Apr; closing 1025,00 on 30 Apr.
//!
//! The reconciliation difference as of 30 Apr, worked by hand. After the two credits (rows 4 and
//! 5) are vouchers cleared on their dates: books and bank 100,000 + 1,000 + 2,000 = 103,000 paise;
//! the statement says 102,500; difference 102,500 - 103,000 = -500, the third line (a debit of
//! 500) still to come. After the debit too: books and bank 102,500, difference nil.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_app::screens::bank::{BankScreen, LineStatus};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BankDetails, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const INTEREST: LedgerId = LedgerId(11);
const CASH: LedgerId = LedgerId(13);

const STATEMENT: &str = ":20:S1\r\n:25:0123456789\r\n:60F:C260401INR1000,00\r\n:61:260405C10,00NTRFNONREF//A\r\n:61:260420C20,00NTRFNONREF//B\r\n:61:260428D5,00NTRFNONREF//C\r\n:62F:C260430INR1025,00\r\n";

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId, name: &str, kind: ReservedGroup, bank: Option<BankDetails>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::new(if bank.is_some() { 100_000 } else { 0 })),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn ok(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn company_file(dir: &Path) -> Api {
    let path = dir.join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    for l in [
        ledger(
            BANK,
            "Bank Current Account",
            ReservedGroup::BankAccounts,
            Some(details),
        ),
        ledger(
            INTEREST,
            "Interest received",
            ReservedGroup::IndirectIncomes,
            None,
        ),
        ledger(CASH, "Cash", ReservedGroup::CashInHand, None),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    match api
        .import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    {
        Outcome::Value(_) => {}
        other @ Outcome::Unsupported(_) => panic!("statement not imported: {other:?}"),
    }
    api
}

fn difference(screen: &BankScreen) -> Option<Paise> {
    match screen.brs() {
        Outcome::Value(view) => view
            .rows
            .iter()
            .find(|r| r.label == "Difference")
            .map(|r| r.amount),
        Outcome::Unsupported(_) => None,
    }
}

/// A settled screen with the focus on row 5, the bank charge.
fn difference(screen: &BankScreen) -> Option<Paise> {
    match screen.brs() {
        Outcome::Value(view) => view
            .rows
            .iter()
            .find(|r| r.label == "Difference")
            .map(|r| r.amount),
        Outcome::Unsupported(_) => None,
    }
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

/// Runs one frame of the screen with `events`; returns what it asked of the shell, and whether
/// Esc was left for the shell.
fn frame(
    ctx: &egui::Context,
    screen: &mut BankScreen,
    app: &mut AppCtx,
    events: Vec<Event>,
) -> (ScreenAction, bool) {
    let mut action = ScreenAction::Stay;
    let mut esc_left = false;
    let out = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            ..RawInput::default()
        },
        |ui| {
            action = screen.ui(ui, app);
            esc_left = ui.input(|i| i.key_pressed(Key::Escape));
        },
    );
    out.drop_without_applying_deltas();
    (action, esc_left)
}

/// A screen on the statement with its lines loaded, the app it draws in and a context.
fn open(dir: &Path) -> (BankScreen, AppCtx, egui::Context) {
    let worker = ApiWorker::spawn(company_file(dir)).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    idle(&ctx, &mut screen, &mut app);
    (screen, app, ctx)
}

/// Draws frames until the screen has nothing waiting on the worker.
fn idle(ctx: &egui::Context, screen: &mut BankScreen, app: &mut AppCtx) {
    for _ in 0..2000 {
        let _ = frame(ctx, screen, app, Vec::new());
        if !screen.is_loading() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the bank screen did not settle within the bound");
}

/// One key pressed, then the screen settles.
fn press(
    ctx: &egui::Context,
    screen: &mut BankScreen,
    app: &mut AppCtx,
    pressed: (Key, Modifiers),
) {
    let _ = frame(ctx, screen, app, vec![key(pressed.0, pressed.1)]);
    idle(ctx, screen, app);
}

const SPACE: (Key, Modifiers) = (Key::Space, Modifiers::NONE);
const DOWN: (Key, Modifiers) = (Key::J, Modifiers::NONE);
const MAKE: (Key, Modifiers) = (Key::C, Modifiers::ALT);
const SAVE: (Key, Modifiers) = (Key::A, Modifiers::COMMAND);
const BACK: (Key, Modifiers) = (Key::Escape, Modifiers::NONE);

#[test]
fn space_marks_lines_and_alt_c_saves_a_voucher_for_each_with_one_common_ledger() {
    // derived: marking rows 4, 5 and 6 and taking row 6's mark off leaves 4 and 5; Alt+C opens
    // the dialog for them, the common ledger covers both, and Ctrl+A makes a receipt for each
    // (both are deposits), matched to its line. The difference falls from +2,500 paise (the
    // statement's 102,500 against books of 100,000) to -500 (see the header).
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, mut app, ctx) = open(dir.path());
    assert_eq!(screen.focused_line_no(), Some(4));
    assert_eq!(difference(&screen), Some(Paise::new(2_500)));
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, DOWN);
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, DOWN);
    press(&ctx, &mut screen, &mut app, SPACE);
    assert_eq!(screen.marked_lines(), vec![4, 5, 6]);
    press(&ctx, &mut screen, &mut app, SPACE);
    assert_eq!(screen.marked_lines(), vec![4, 5]);
    press(&ctx, &mut screen, &mut app, MAKE);
    assert!(screen.multi_dialog_open(), "Alt+C with lines marked");
    assert!(!screen.voucher_dialog_open());
    screen.set_multi_common("interest RECEIVED");
    press(&ctx, &mut screen, &mut app, SAVE);
    assert_eq!(screen.multi_error(), None);
    assert!(!screen.multi_dialog_open());
    assert_eq!(screen.marked_lines(), Vec::<u32>::new());
    assert_eq!(screen.status(4), Some(LineStatus::Matched));
    assert_eq!(screen.status(5), Some(LineStatus::Matched));
    assert_eq!(screen.status(6), Some(LineStatus::Pending));
    let said = screen.said().unwrap_or_default().to_owned();
    assert!(said.starts_with("Saved 2 vouchers, Receipt"), "{said}");
    assert_eq!(difference(&screen), Some(Paise::new(-500)));
}

#[test]
fn a_ledger_per_line_and_the_last_line_close_the_difference() {
    // derived: rows 4 and 6 are marked; row 4 takes its own ledger and row 6 the common one. Row
    // 6 is a debit of 5,00: a payment. Row 5 is left alone, so after the two vouchers the books
    // hold +1,000 and -500 against the statement's +1,000, +2,000 and -500: books and bank
    // 100,000 + 1,000 - 500 = 100,500; the statement 102,500; difference +2,000 (row 5's credit).
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, mut app, ctx) = open(dir.path());
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, DOWN);
    press(&ctx, &mut screen, &mut app, DOWN);
    press(&ctx, &mut screen, &mut app, SPACE);
    assert_eq!(screen.marked_lines(), vec![4, 6]);
    press(&ctx, &mut screen, &mut app, MAKE);
    screen.set_multi_ledger(4, "Interest received");
    screen.set_multi_common("Interest received");
    press(&ctx, &mut screen, &mut app, SAVE);
    assert_eq!(screen.multi_error(), None);
    let said = screen.said().unwrap_or_default().to_owned();
    assert!(said.starts_with("Saved 2 vouchers, Receipt"), "{said}");
    assert!(said.contains("Payment"), "{said}");
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
    assert_eq!(difference(&screen), Some(Paise::new(2_000)));
}

#[test]
fn a_refused_line_keeps_the_dialog_open_names_the_line_and_saves_nothing() {
    // derived: row 5 is given the cash ledger, refused as a contra; row 4 is fine but nothing is
    // saved: both stay waiting, both stay marked, and the difference is as before (+2,500).
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, mut app, ctx) = open(dir.path());
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, DOWN);
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, MAKE);
    screen.set_multi_common("Interest received");
    screen.set_multi_ledger(5, "Cash");
    press(&ctx, &mut screen, &mut app, SAVE);
    assert!(screen.multi_dialog_open(), "the dialog stays open");
    let error = screen.multi_error().unwrap_or_default().to_owned();
    assert!(error.contains("statement line 5"), "{error}");
    assert!(error.contains("contra"), "{error}");
    assert_eq!(screen.status(4), Some(LineStatus::Pending));
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
    assert_eq!(screen.marked_lines(), vec![4, 5]);
    assert_eq!(difference(&screen), Some(Paise::new(2_500)));
}

#[test]
fn a_line_with_no_ledger_is_named_and_esc_goes_back_with_nothing_saved() {
    // derived: with no common ledger and none of its own, line 4 is refused on screen by name;
    // Esc closes the dialog, the shell does not go back, and the marks stay.
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, mut app, ctx) = open(dir.path());
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, MAKE);
    press(&ctx, &mut screen, &mut app, SAVE);
    let error = screen.multi_error().unwrap_or_default().to_owned();
    assert!(error.contains("Line 4 has no ledger"), "{error}");
    let (action, esc_left) = frame(&ctx, &mut screen, &mut app, vec![key(BACK.0, BACK.1)]);
    assert!(!screen.multi_dialog_open(), "Esc closes the dialog");
    assert!(
        !esc_left,
        "the dialog takes Esc, so the shell does not go back"
    );
    assert!(matches!(action, ScreenAction::Stay));
    assert_eq!(screen.marked_lines(), vec![4]);
    assert_eq!(screen.status(4), Some(LineStatus::Pending));
}

#[test]
fn the_key_bar_offers_marking_and_the_dialog_has_its_own_keys() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, mut app, ctx) = open(dir.path());
    let en = ledgerly_app::i18n::Catalog::builtin().unwrap().tr("en");
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert!(bar.contains(&"Space".to_owned()), "{bar:?}");
    press(&ctx, &mut screen, &mut app, SPACE);
    press(&ctx, &mut screen, &mut app, MAKE);
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert_eq!(bar, vec!["Tab", "Ctrl+A", "Esc"]);
}
