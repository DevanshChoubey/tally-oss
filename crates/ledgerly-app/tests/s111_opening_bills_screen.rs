//! Round s111: a party's opening bills are found by their name. GSTR-1 and GSTR-3B send a user
//! whose old sales bill was entered with no tax to them, and a company that keeps only rupees
//! would not look for them on the Currencies screen, where Alt+B opens the form.
//!
//! provenance: derived. The bill is typed as the form's hint shows it: 11,800.00 of 10 February
//! 2026, before the books of the sample company begin on 1 April 2026.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_app::i18n::Catalog;
use ledgerly_app::palette::{PaletteTarget, rank};
use ledgerly_app::screens::currencies::{CurrenciesScreen, Form};
use ledgerly_app::shell::navigate::{OPENING_BILLS_KEY, screen_entries, screen_for_key};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
use time::OffsetDateTime;

#[test]
fn the_name_finds_the_form_in_both_languages() {
    let entries = screen_entries(None);
    let first = rank("opening bills", &entries, &[]);
    let first = entries.get(*first.first().unwrap()).unwrap();
    let key = PaletteTarget::Report(OPENING_BILLS_KEY.to_owned());
    assert_eq!(first.target, key);
    let hindi = Catalog::builtin().unwrap().tr("hi");
    assert_ne!(hindi.lit(&first.title), first.title);
}

#[test]
fn a_rupee_bill_typed_as_the_hint_says_is_the_partys_opening_balance() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bills.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    assert!(matches!(
        screen_for_key(OPENING_BILLS_KEY, &app),
        Some(Ok(_))
    ));

    let ctx = Context::default();
    let mut screen = CurrenciesScreen::at_opening_bills();
    let frame = |screen: &mut CurrenciesScreen, app: &mut AppCtx, events: Vec<Event>| {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = screen.ui(ui, app);
        })
        .drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(5));
    };
    let start = Instant::now();
    while screen.is_busy() || start.elapsed() < Duration::from_millis(500) {
        frame(&mut screen, &mut app, Vec::new());
    }
    let Some(Form::Bills(form)) = screen.form_mut() else {
        panic!("the form is not open");
    };
    "Mehta Agro Industries".clone_into(&mut form.ledger);
    "SI/118, 10-02-2026, 11800, Dr".clone_into(&mut form.bills);
    let save = Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    frame(&mut screen, &mut app, vec![save]);
    while screen.note().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            screen.form_error()
        );
        frame(&mut screen, &mut app, Vec::new());
    }
    assert_eq!(
        screen.note(),
        Some(
            "Mehta Agro Industries now opens with 1 bills; its opening balance is now 11,800.00 Dr."
        )
    );
}
