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
//!
//! Alter and delete (2026-11-30): written before the code (they did not compile without
//! `Form::Alter`), then seen failing against a mutation that answered `Ok` without sending
//! `CurrencyCommand::Alter` or `CurrencyCommand::Delete` (both tests fail), then restored.
//!
//! The adjustment (2026-11-30): written before `Form::Adjust` existed; it then timed out with no
//! form open, because the plain J of the list took Alt+J first (fixed: Alt+J is read first);
//! then seen failing against a mutation that answered a journal number without posting (no
//! journal on the forex ledger), then restored.
//!
//! Opening bills (2026-11-30): written before `Form::Bills` existed (they did not compile), then
//! seen failing against a mutation that left out `CurrencyCommand::SetOpeningBills` (the note
//! read "... is now 0.00 Dr." and the dated-in-the-books bill was not refused), then restored.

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

/// Currency FAQ (help.tallysolutions.com/tally-prime/accounting/currency-faq/, read 2026-11-30),
/// question (e): a Specified Rate is removed by clearing the rates entered for its date. Saving
/// the date with every rate blank removes that date's entry and says so.
#[test]
fn ctrl_enter_with_every_rate_blank_removes_the_rates_entered_for_that_date() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Rates(form)) = screen.form_mut() else {
        panic!("no rates form");
    };
    form.date = "21-11-2026".to_owned();
    form.standard = "85".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Rates(form)) = screen.form_mut() else {
        panic!("no rates form");
    };
    form.date = "21-11-2026".to_owned();
    form.standard.clear();
    form.selling.clear();
    form.buying.clear();
    save(&mut screen, &mut app, &ctx, "removed");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Removed the rates of exchange of $ for 21 Nov 2026.")
    );
    let b = books(&app);
    let usd = b.masters.currencies.values().next().unwrap();
    assert!(
        usd.rates.iter().all(|r| r.date != date!(2026 - 11 - 21)),
        "{:?}",
        usd.rates
    );
}

#[test]
fn alt_l_keeps_a_ledger_in_a_currency_with_its_opening_in_that_currency() {
    let (_dir, mut screen, mut app, ctx) = opened();
    // The opening's rate must be the master's on the day before the books begin (the currency
    // FAQ, read 2026-11-30): the books begin 1 Apr 2026, so 85.60 is entered for 31 Mar 2026.
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Rates(form)) = screen.form_mut() else {
        panic!("no rates form");
    };
    form.date = "31-03-2026".to_owned();
    form.standard = "85.60".to_owned();
    save(&mut screen, &mut app, &ctx, "rates saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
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

/// Alter a currency (help.tallysolutions.com/create-alter-or-delete-currencies/, read 2026-11-30):
/// select the currency, change its details, Ctrl+A saves. Here Enter on the cursor's currency
/// opens its form with every field as the master has it.
#[test]
fn enter_alters_the_currency_on_the_cursor_with_its_fields_filled_in() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::NONE);
    let Some(Form::Alter(form)) = screen.form_mut() else {
        panic!("no alter form: {:?}", screen.form());
    };
    // provenance: derived. The sample's USD master (crates/ledgerly-sample/src/forex.rs).
    assert_eq!(
        form.fields,
        NewForm {
            symbol: "$".to_owned(),
            formal_name: "USD".to_owned(),
            iso_code: "USD".to_owned(),
            decimal_places: "2".to_owned(),
            millions: "Yes".to_owned(),
            suffix: "No".to_owned(),
            space: "Yes".to_owned(),
            word: "Cent".to_owned(),
            words_decimal_places: "2".to_owned(),
        }
    );
    form.fields.formal_name = "US Dollar".to_owned();
    form.fields.words_decimal_places = "1".to_owned();
    save(&mut screen, &mut app, &ctx, "altered");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(screen.note(), Some("Saved the currency US Dollar."));
    let b = books(&app);
    assert_eq!(b.masters.currencies.len(), 1);
    let usd = b.masters.currencies.values().next().unwrap();
    assert_eq!(
        (usd.formal_name.as_str(), usd.words_decimal_places),
        ("US Dollar", 1)
    );
    // The rates of exchange are kept: the Standard Rate of 84 on 20 Nov 2026.
    assert_eq!(
        usd.rates_on(date!(2026 - 11 - 20)).and_then(|r| r.standard),
        Some(rate("84"))
    );
}

/// Delete a currency (same page): Alt+D on the currency's alteration screen, with no other step;
/// it is not allowed while a transaction, a ledger's opening balance or a master uses it.
#[test]
fn alt_d_deletes_an_unused_currency_and_refuses_one_in_use_with_the_engines_reason() {
    let (_dir, mut screen, mut app, ctx) = opened();
    // USD is used: the Dollar Account is kept in it and vouchers carry it.
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::NONE);
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::D, Modifiers::ALT)),
        "refused",
        |s| settled(s) && s.form_error().is_some(),
    );
    assert!(matches!(screen.form(), Some(Form::Alter(_))));
    let error = screen.form_error().unwrap();
    assert!(error.starts_with("Not deleted: "), "{error}");
    assert_eq!(books(&app).masters.currencies.len(), 1);
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Escape, Modifiers::NONE)),
        "closed",
        |s| s.form().is_none(),
    );
    // A new currency that nothing uses goes.
    open_form(&mut screen, &mut app, &ctx, Key::C, Modifiers::ALT);
    let Some(Form::New(form)) = screen.form_mut() else {
        panic!("no new currency form");
    };
    **form = NewForm {
        symbol: "\u{20ac}".to_owned(),
        formal_name: "EUR".to_owned(),
        iso_code: "EUR".to_owned(),
        decimal_places: "2".to_owned(),
        millions: "No".to_owned(),
        suffix: "No".to_owned(),
        space: "Yes".to_owned(),
        word: "Cent".to_owned(),
        words_decimal_places: "2".to_owned(),
    };
    save(&mut screen, &mut app, &ctx, "created");
    assert_eq!(screen.currencies().len(), 2, "{:?}", screen.form_error());
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::J, Modifiers::NONE)),
        "moved",
        |_| true,
    );
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::NONE);
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::D, Modifiers::ALT)),
        "deleted",
        |s| settled(s) && s.form().is_none(),
    );
    assert_eq!(screen.note(), Some("Deleted the currency EUR."));
    let b = books(&app);
    assert!(
        b.masters
            .currencies
            .values()
            .all(|c| c.formal_name != "EUR")
    );
    assert_eq!(screen.currencies().len(), 1);
}

/// The forex gain or loss adjustment (help.tallysolutions.com/account-for-forex-gain-or-loss/,
/// read 2026-11-30): a journal against the forex gain/loss ledger. Alt+J asks for the date and
/// that ledger; the engine drafts the journal from the Unadjusted Forex Gain/Loss statement and
/// posts it.
#[test]
fn alt_j_posts_the_forex_adjustment_journal_and_then_has_nothing_to_adjust() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::J, Modifiers::ALT);
    let Some(Form::Adjust(form)) = screen.form_mut() else {
        panic!("no adjustment form: {:?}", screen.form());
    };
    form.date = "20-11-2026".to_owned();
    form.ledger = "Forex Gain/Loss".to_owned();
    save(&mut screen, &mut app, &ctx, "posted");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    let note = screen.note().unwrap().to_owned();
    assert!(
        note.starts_with("Posted the forex adjustment journal") && note.ends_with("20 Nov 2026."),
        "{note}"
    );
    let b = books(&app);
    let forex = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Forex Gain/Loss")
        .unwrap()
        .id;
    let journal = b
        .vouchers
        .values()
        .find(|v| v.ledger_lines.iter().any(|l| l.ledger == forex))
        .unwrap();
    // provenance: derived. The sample's hand check at 84 on 20 Nov 2026: the Dollar Account's
    // $500 gains 1,000.00 and GAI/01's $1,000 gains 1,000.00, so the forex ledger takes 2,000.00
    // Cr.
    let line = journal
        .ledger_lines
        .iter()
        .find(|l| l.ledger == forex)
        .unwrap();
    assert_eq!(line.amount, SignedAmount::cr(Paise::new(200_000)));
    assert_eq!(journal.date, date!(2026 - 11 - 20));
    // Adjusted, the statement shows nil, so a second adjustment has nothing to post.
    open_form(&mut screen, &mut app, &ctx, Key::J, Modifiers::ALT);
    let Some(Form::Adjust(form)) = screen.form_mut() else {
        panic!("no adjustment form");
    };
    form.date = "20-11-2026".to_owned();
    form.ledger = "Forex Gain/Loss".to_owned();
    save(&mut screen, &mut app, &ctx, "nothing");
    assert_eq!(
        screen.form_error(),
        Some("Not posted: nothing has a forex gain or loss to adjust on 20 Nov 2026.")
    );
}

/// Opening bills (the currency FAQ, Q2, read 2026-11-30): a party's opening balance broken into
/// bills in a foreign currency, each with its own rate of exchange, so the opening reflects in
/// the base currency. Alt+B asks for the ledger and the bills, one a line.
#[test]
fn alt_b_breaks_a_partys_opening_balance_into_bills_each_at_its_own_rate() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::B, Modifiers::ALT);
    let Some(Form::Bills(form)) = screen.form_mut() else {
        panic!("no opening bills form: {:?}", screen.form());
    };
    form.ledger = "Gulf Agro Imports".to_owned();
    form.bills = "EXP/101, 10-02-2026, $1,000 @ 74.16, Dr\nEXP/102, 01-03-2026, $500 @ 75.20, Dr\n\
                  OB/1, 15-03-2026, 1,000.50, Dr"
        .to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    // provenance: derived. $1,000 at 74.16 is 74,160.00, $500 at 75.20 is 37,600.00 and OB/1 is
    // 1,000.50 rupees: 74,160.00 + 37,600.00 + 1,000.50 = 1,12,760.50 Dr.
    assert_eq!(
        screen.note(),
        Some(
            "Gulf Agro Imports now opens with 3 bills; its opening balance is now 1,12,760.50 Dr."
        )
    );
    let b = books(&app);
    let party = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Gulf Agro Imports")
        .unwrap();
    assert_eq!(party.opening, SignedAmount::dr(Paise::new(11_276_050)));
    let bills = &b.masters.opening_bills.get(&party.id).unwrap().bills;
    let names: Vec<&str> = bills.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["EXP/101", "EXP/102", "OB/1"]);
    let first = bills[0].forex.as_ref().unwrap();
    assert_eq!(
        (first.amount, first.rate),
        ("1000".parse::<Decimal>().unwrap(), rate("74.16"))
    );
    assert_eq!(bills[0].date, date!(2026 - 02 - 10));
    assert_eq!(bills[2].forex, None);
}

#[test]
fn an_opening_bill_dated_in_the_books_is_refused_with_the_engines_reason_and_a_bad_line_is_named() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::B, Modifiers::ALT);
    let Some(Form::Bills(form)) = screen.form_mut() else {
        panic!("no opening bills form");
    };
    form.ledger = "Gulf Agro Imports".to_owned();
    form.bills = "EXP/101, 10-02-2026, $1000 @ 74.16\n".to_owned();
    save(&mut screen, &mut app, &ctx, "bad line");
    let error = screen.form_error().unwrap().to_owned();
    assert!(error.starts_with("Not saved: line 1 "), "{error}");
    let Some(Form::Bills(form)) = screen.form_mut() else {
        panic!("the form closed");
    };
    // The books begin on 1 Apr 2026 (the forex sample), so a bill of that day is in the books.
    form.bills = "EXP/101, 01-04-2026, $1000 @ 74.16, Dr".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert!(screen.form().is_some());
    let error = screen.form_error().unwrap();
    assert!(
        error.starts_with("Not saved: ") && error.contains("before the books begin"),
        "{error}"
    );
    let b = books(&app);
    assert!(b.masters.opening_bills.is_empty());
}

/// The Journal voucher class (`help.tallysolutions.com/account-for-forex-gain-or-loss/`, read
/// 2026-11-30): a class name, "Class for Forex Gain/Loss Adjustments" Yes and the forex ledger,
/// saved on the Journal voucher type. A ledger outside Indirect Expenses and Indirect Incomes is
/// refused with the engine's reason.
///
/// Seen failing (2026-11-30): written before `Form::Class` existed (it did not compile), then
/// against a mutation that saved without sending `CurrencyCommand::SetVoucherClasses`: no refusal
/// came back for Gulf Agro Imports (`form_error()` was `None`), then restored.
#[test]
fn alt_v_makes_a_journal_voucher_class_for_forex_gain_loss_adjustments() {
    let (_dir, mut screen, mut app, ctx) = opened();
    open_form(&mut screen, &mut app, &ctx, Key::V, Modifiers::ALT);
    let Some(Form::Class(form)) = screen.form_mut() else {
        panic!("no class form: {:?}", screen.form());
    };
    form.name = "Forex Gain Or Loss".to_owned();
    form.forex = "Yes".to_owned();
    form.ledger = "Gulf Agro Imports".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    let error = screen.form_error().unwrap().to_owned();
    assert!(error.contains("Indirect"), "{error}");
    let Some(Form::Class(form)) = screen.form_mut() else {
        panic!("the refused form stays open");
    };
    form.ledger = "Forex Gain/Loss".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Saved the voucher class Forex Gain Or Loss of Journal.")
    );
    let b = books(&app);
    let forex = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Forex Gain/Loss")
        .unwrap()
        .id;
    let classes: Vec<_> = b.masters.voucher_classes.values().collect();
    assert_eq!(classes.len(), 1);
    assert_eq!(
        classes[0].classes,
        vec![ledgerly_model::VoucherClass {
            name: "Forex Gain Or Loss".to_owned(),
            forex_gain_loss: Some(forex),
        }]
    );
}
