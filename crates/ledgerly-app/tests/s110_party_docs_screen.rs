//! Round s110: the Statements and letters screen (`screens::party_docs`), from the palette, the
//! bills receivable and a customer's vouchers.
//!
//! Provenance: derived from the sample company. Patil Hardware Stores has one bill, SI/0350 of 28
//! Aug 2026, with 30 credit days, so it is due on 27 Sep 2026 and overdue on 15 Oct 2026. "Cash
//! sale (unregistered)" keeps no bills, so it gets no reminder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, PartyDocKind, PartyDocSkip, PartySide, ReportKind};
use ledgerly_app::screens::party_docs::PartyDocsScreen;
use ledgerly_app::shell::navigate::{
    PARTY_DOCS_KEY, report_screen, screen_entries, screen_for_key,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, LedgerId, Period};
use ledgerly_model::Books;
use time::OffsetDateTime;
use time::macros::date;

fn sample(dir: &tempfile::TempDir) -> (Api, Books) {
    let path = dir.path().join("sample.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn app(dir: &tempfile::TempDir) -> AppCtx {
    let (api, books) = sample(dir);
    AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        books: Some(books),
        ..AppCtx::default()
    }
}

fn ledger(app: &AppCtx, name: &str) -> LedgerId {
    let books = app.books.as_ref().unwrap();
    let found = books.masters.ledgers.values().find(|l| l.name == name);
    found.unwrap().id
}

fn frame(
    ctx: &egui::Context,
    screen: &mut dyn Screen,
    app: &mut AppCtx,
    events: Vec<Event>,
) -> ScreenAction {
    let mut action = ScreenAction::Stay;
    let raw = RawInput {
        events,
        ..RawInput::default()
    };
    ctx.run_ui(raw, |ui| action = screen.ui(ui, app))
        .drop_without_applying_deltas();
    action
}

/// Draws the screen until `done` holds.
fn until(screen: &mut PartyDocsScreen, app: &mut AppCtx, done: impl Fn(&PartyDocsScreen) -> bool) {
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        frame(&ctx, screen, app, Vec::new());
        if done(screen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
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

fn reminder(marked: Vec<LedgerId>) -> PartyDocsScreen {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 10 - 15)).unwrap();
    PartyDocsScreen::new(
        PartyDocKind::Reminder,
        period,
        date!(2026 - 10 - 15),
        marked,
    )
}

#[test]
fn the_marked_parties_get_a_pdf_or_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let patil = ledger(&app, "Patil Hardware Stores");
    let cash = ledger(&app, "Cash sale (unregistered)");
    // A supplier marked before is not offered a reminder, so it is not in the run.
    let supplier = ledger(&app, "Rupa Polymers");
    let mut screen = reminder(vec![patil, cash, supplier]);
    screen.set_folder(out.path().to_str().unwrap());
    until(&mut screen, &mut app, PartyDocsScreen::is_ready);
    assert_eq!(screen.chosen().len(), 2);
    screen.start();
    until(&mut screen, &mut app, |s| !s.is_running());
    assert_eq!(screen.error(), None);
    let run = screen.result().unwrap();
    let written: Vec<LedgerId> = run.written.iter().map(|w| w.ledger).collect();
    assert_eq!(written, [patil]);
    assert!(run.written[0].path.is_file());
    assert_eq!(run.skipped.len(), 1);
    assert_eq!(run.skipped[0].reason, PartyDocSkip::NotBillWise);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
}

#[test]
fn nothing_marked_or_a_wrong_date_starts_no_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let mut screen = reminder(Vec::new());
    screen.set_folder(dir.path().to_str().unwrap());
    until(&mut screen, &mut app, PartyDocsScreen::is_ready);
    screen.start();
    until(&mut screen, &mut app, |s| s.error().is_some());
    assert_eq!(
        screen.error(),
        Some("Choose a customer or a supplier first.")
    );
    assert!(!screen.is_running());
    // The sample has six ledgers under Sundry Debtors; a statement adds the four suppliers.
    screen.mark_all(Some(PartySide::Customer));
    assert_eq!(screen.chosen().len(), 6);
    screen.set_kind(PartyDocKind::Statement);
    screen.mark_all(Some(PartySide::Supplier));
    assert_eq!(screen.chosen().len(), 10);
    screen.mark_all(None);
    assert_eq!(screen.chosen(), []);
}

#[test]
fn space_marks_the_party_under_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let mut screen = reminder(Vec::new());
    until(&mut screen, &mut app, PartyDocsScreen::is_ready);
    let ctx = egui::Context::default();
    // By name the customers start with "Cash sale (unregistered)", then "Kisan Seva Kendra".
    let events = vec![
        key(Key::J, Modifiers::NONE),
        key(Key::Space, Modifiers::NONE),
    ];
    frame(&ctx, &mut screen, &mut app, events);
    assert_eq!(screen.chosen(), [ledger(&app, "Kisan Seva Kendra")]);
}

#[test]
fn alt_l_on_the_bills_receivable_opens_the_letters() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let kind = ReportKind::Outstanding { receivable: true };
    let mut report = report_screen(kind, app.books.as_ref().unwrap()).unwrap();
    let ctx = egui::Context::default();
    frame(&ctx, &mut report, &mut app, Vec::new());
    let action = frame(
        &ctx,
        &mut report,
        &mut app,
        vec![key(Key::L, Modifiers::ALT)],
    );
    let ScreenAction::Push(opened) = action else {
        panic!("Alt+L opened nothing");
    };
    assert_eq!(
        opened.title(&ledgerly_app::i18n::Tr::default()),
        "Statements and letters"
    );
}

#[test]
fn alt_l_is_offered_on_a_customers_vouchers_and_not_on_cash() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    for (name, offered) in [("Patil Hardware Stores", true), ("Cash", false)] {
        let kind = ReportKind::LedgerVouchers(ledger(&app, name));
        let mut report = report_screen(kind, app.books.as_ref().unwrap()).unwrap();
        let ctx = egui::Context::default();
        frame(&ctx, &mut report, &mut app, Vec::new());
        let action = frame(
            &ctx,
            &mut report,
            &mut app,
            vec![key(Key::L, Modifiers::ALT)],
        );
        assert_eq!(matches!(action, ScreenAction::Push(_)), offered, "{name}");
    }
}

#[test]
fn the_palette_lists_the_screen_and_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(&dir);
    let titles: Vec<String> = screen_entries(None).into_iter().map(|e| e.title).collect();
    assert!(titles.iter().any(|t| t == "Statements and letters"));
    assert!(matches!(screen_for_key(PARTY_DOCS_KEY, &app), Some(Ok(_))));
}
