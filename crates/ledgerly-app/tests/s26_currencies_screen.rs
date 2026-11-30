//! S26: the currencies screen: the foreign currencies, their rates of exchange and the ledgers
//! kept in a currency, set in the app.
//!
//! Sources, read 2026-11-30: `help.tallysolutions.com/create-alter-or-delete-currencies/` (a
//! currency is Symbol, Formal name, ISO currency code, Number of decimal places, Show amounts in
//! millions, Suffix symbol to amount, Add space between amount and symbol, Word representing
//! amount after decimal and No. of decimal places for amounts in words; no defaults are given),
//! `help.tallysolutions.com/set-up-forex-rates/` (Std Rate, Selling Rate and Buying Rate for a
//! date) and the currency FAQ
//! (`help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/`: a ledger has a
//! Currency field). The words and keys are the mock's `currencies.*` states
//! (design/mock-v2/index.html, `SCREENS.currencies`).
//!
//! Provenance: `derived` from the forex sample company (crates/ledgerly-sample/src/forex.rs): $
//! USD with 2 decimal places and a Standard Rate of 84 on 20 Nov 2026; the Dollar Account kept in
//! USD. The Mula Valley current account opens at 2,14,000.00 Dr (godavari.toml) and no voucher
//! posts to it; $2,500 at 85.60 is 2,500 x 85.60 = 2,14,000.00.
//!
//! The tests were written after the screen, and passed on their first run. Seen failing
//! (2026-11-30) against one mutation, then restored: every engine call of
//! `src/screens/currencies.rs` replaced by one answering `Ok(Value(()))` without saving fails
//! the new currency, rates, ledger currency and in-use refusal tests (4 of 6; the listing and
//! the palette tests do not save).
//!
//! The opening note (2026-11-30): `alt_l_keeps_a_ledger_in_a_currency_with_its_opening_in_that_currency`
//! was changed first to expect the replaced rupee opening in the note, and failed with the old
//! note "... is now kept in $.".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::Api;
use ledgerly_app::screens::currencies::{CurrenciesScreen, CurrenciesState, Form, NewForm};
use ledgerly_app::shell::navigate::{self, CURRENCIES_KEY};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, Outcome, Paise, Rate, SignedAmount};
use ledgerly_model::Books;
use time::OffsetDateTime;
use time::macros::date;

const MULA: &str = "Mula Valley Co-op Bank, current A/c";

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

fn settled(s: &CurrenciesScreen) -> bool {
    !matches!(s.state(), CurrenciesState::Loading) && !s.is_busy()
}

fn frames_until(
    screen: &mut CurrenciesScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&CurrenciesScreen) -> bool,
) {
    let start = Instant::now();
    loop {
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _action = screen.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if done(screen) {
            return;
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

fn opened() -> (tempfile::TempDir, CurrenciesScreen, AppCtx, egui::Context) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forex.ledgerly");
    let api =
        ledgerly_sample::forex::create_with_forex(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let worker = ApiWorker::spawn(api).unwrap();
    let mut app = AppCtx {
        books: None,
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = CurrenciesScreen::new();
    let ctx = egui::Context::default();
    frames_until(&mut screen, &mut app, &ctx, None, "read", settled);
    (dir, screen, app, ctx)
}

fn books(app: &AppCtx) -> Books {
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(|api: &mut Api| api.books().unwrap());
    let start = Instant::now();
    loop {
        if let Poll::Ready(v) = ticket.poll() {
            return match v {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => panic!("{u:?}"),
            };
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open_form(
    screen: &mut CurrenciesScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    key: Key,
    modifiers: Modifiers,
) {
    frames_until(screen, app, ctx, Some(press(key, modifiers)), "form", |s| {
        s.form().is_some()
    });
}

fn save(screen: &mut CurrenciesScreen, app: &mut AppCtx, ctx: &egui::Context, what: &str) {
    frames_until(
        screen,
        app,
        ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        what,
        settled,
    );
}

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

#[test]
fn the_screen_lists_each_currency_with_its_latest_standard_rate_and_the_kept_ledgers() {
    let (_dir, screen, _app, _ctx) = opened();
    let c = screen.currencies();
    assert_eq!(c.len(), 1);
    assert_eq!(
        (
            c[0].symbol.as_str(),
            c[0].formal_name.as_str(),
            c[0].iso_code.as_str(),
            c[0].decimal_places,
            c[0].standard
        ),
        (
            "$",
            "USD",
            "USD",
            2,
            Some((rate("84"), date!(2026 - 11 - 20)))
        )
    );
    let kept: Vec<(&str, &str)> = screen
        .kept()
        .iter()
        .map(|k| (k.ledger.as_str(), k.currency.as_str()))
        .collect();
    assert_eq!(kept, [("Dollar Account", "USD")]);
}

#[test]
fn alt_c_creates_a_currency_and_every_field_must_be_given() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::C, Modifiers::ALT);
    let Some(Form::New(form)) = screen.form_mut() else {
        panic!("no new currency form: {:?}", screen.form());
    };
    // The help page gives no defaults, so the form starts empty.
    assert_eq!(**form, NewForm::default());
    form.symbol = "\u{20ac}".to_owned();
    form.formal_name = "EUR".to_owned();
    form.iso_code = "EUR".to_owned();
    form.decimal_places = "2".to_owned();
    form.millions = "No".to_owned();
    form.suffix = "No".to_owned();
    form.space = "Yes".to_owned();
    form.word = "Cent".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert_eq!(
        screen.form_error(),
        Some("Not saved: No. of decimal places for amounts in words is empty.")
    );
    assert_eq!(screen.currencies().len(), 1);
    let Some(Form::New(form)) = screen.form_mut() else {
        panic!("no new currency form");
    };
    form.words_decimal_places = "2".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(screen.note(), Some("Saved the currency EUR."));
    let b = books(&app);
    let eur = b
        .masters
        .currencies
        .values()
        .find(|c| c.formal_name == "EUR")
        .unwrap();
    assert_eq!(
        (
            eur.symbol.as_str(),
            eur.decimal_places,
            eur.show_in_millions,
            eur.suffix_symbol,
            eur.space_between,
            eur.word_after_decimal.as_str(),
            eur.words_decimal_places
        ),
        ("\u{20ac}", 2, false, false, true, "Cent", 2)
    );
}

#[test]
fn ctrl_enter_enters_rates_of_exchange_for_a_date() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Rates(form)) = screen.form_mut() else {
        panic!("no rates form");
    };
    // The currency on the cursor gives the currency.
    assert_eq!(form.currency, "$");
    form.date = "21-11-2026".to_owned();
    form.standard = "85".to_owned();
    form.selling = "84.50".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Saved the rates of exchange of $ from 21 Nov 2026.")
    );
    assert_eq!(
        screen.currencies()[0].standard,
        Some((rate("85"), date!(2026 - 11 - 21)))
    );
    let b = books(&app);
    let usd = b.masters.currencies.values().next().unwrap();
    let on = usd.rates_on(date!(2026 - 11 - 21)).unwrap();
    assert_eq!(
        (on.standard, on.selling, on.buying),
        (Some(rate("85")), Some(rate("84.50")), None)
    );
}

#[test]
fn alt_l_keeps_a_ledger_in_a_currency_with_its_opening_in_that_currency() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::L, Modifiers::ALT);
    let Some(Form::Ledger(form)) = screen.form_mut() else {
        panic!("no ledger form");
    };
    assert_eq!((form.currency.as_str(), form.side.as_str()), ("$", "Dr"));
    form.ledger = MULA.to_owned();
    form.opening = "$2500 @ 85.60".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        // provenance: derived. $2,500 at 85.60 is 2,14,000.00 rupees (Indian grouping), on the
        // Dr side chosen; the note says so because the rupee opening the ledger had is replaced.
        Some(
            "Mula Valley Co-op Bank, current A/c is now kept in $; its opening balance is now \
             2,14,000.00 Dr ($2500 at 85.60)."
        )
    );
    let b = books(&app);
    let mula = b.masters.ledgers.values().find(|l| l.name == MULA).unwrap();
    assert_eq!(mula.opening, SignedAmount::dr(Paise::new(21_400_000)));
    let kept = b.masters.ledger_currencies.get(&mula.id).unwrap();
    let opening = kept.opening.as_ref().unwrap();
    assert_eq!(
        (opening.amount, opening.rate),
        ("2500".parse::<Decimal>().unwrap(), rate("85.60"))
    );
    assert!(screen.kept().iter().any(|k| k.ledger == MULA));
}

#[test]
fn a_ledger_that_vouchers_post_to_is_refused_with_the_engines_reason() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::L, Modifiers::ALT);
    let Some(Form::Ledger(form)) = screen.form_mut() else {
        panic!("no ledger form");
    };
    form.ledger = "Saptagiri Commercial Bank A/c".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert!(screen.form().is_some());
    let error = screen.form_error().unwrap();
    assert!(error.starts_with("Not saved: "), "{error}");
    assert!(
        screen
            .kept()
            .iter()
            .all(|k| k.ledger != "Saptagiri Commercial Bank A/c")
    );
}

#[test]
fn esc_closes_a_form_and_the_palette_opens_the_screen() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::L, Modifiers::ALT);
    assert_eq!(
        screen.key_bar_name(&ledgerly_app::i18n::Tr::default()),
        "Keep a ledger in a currency"
    );
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Escape, Modifiers::NONE)),
        "closed",
        |s| s.form().is_none(),
    );
    assert_eq!(
        screen.key_bar_name(&ledgerly_app::i18n::Tr::default()),
        "Currencies"
    );
    let b = books(&app);
    let entries = navigate::screen_entries(Some(&b));
    assert!(entries.iter().any(|e| e.title == "Currencies"));
    let app = AppCtx {
        books: Some(b),
        ..AppCtx::default()
    };
    let opened = navigate::screen_for_key(CURRENCIES_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(
        opened.title(&ledgerly_app::i18n::Tr::default()),
        "Currencies"
    );
}
