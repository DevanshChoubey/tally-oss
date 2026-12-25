//! Round s111: the Statement in a foreign currency screen gives the report its choices ask for, and
//! its palette key opens the same report again.
//!
//! Provenance: `derived` from the choices made here.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{AnalysisKind, CurrencyStatement, ReportKind};
use ledgerly_app::screens::in_currency::InCurrencyScreen;
use ledgerly_app::shell::navigate::{self, IN_CURRENCY_KEY};
use ledgerly_app::{AppCtx, i18n::Tr};
use ledgerly_core::{Clock, CurrencyId, Decimal, Outcome, Rate};

fn chosen(rate: &str) -> InCurrencyScreen {
    let mut screen = InCurrencyScreen::new();
    screen.statement = Some(CurrencyStatement::BalanceSheet);
    screen.currency = Some(CurrencyId(1));
    rate.clone_into(&mut screen.rate);
    screen
}

#[test]
fn the_choices_name_the_report() {
    let kind = chosen("84.50").report().unwrap();
    assert_eq!(
        kind,
        ReportKind::Analysis(AnalysisKind::InCurrency(
            CurrencyStatement::BalanceSheet,
            CurrencyId(1),
            Rate(Decimal::new(8_450, 2))
        ))
    );
    let key = navigate::report_key(&kind).unwrap();
    assert_eq!(navigate::report_from_key(&key), Some(kind));
}

#[test]
fn a_choice_left_open_or_a_rate_that_is_none_is_asked_for() {
    for rate in ["", "0", "-84", "eighty"] {
        assert!(chosen(rate).report().is_err(), "{rate}");
    }
    let mut screen = chosen("84");
    screen.currency = None;
    assert!(screen.report().is_err());
}

#[test]
fn the_palette_opens_the_screen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forex.ledgerly");
    let clock = Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH);
    let api = ledgerly_sample::forex::create_with_forex(&path, clock).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let screen = navigate::screen_for_key(IN_CURRENCY_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(
        screen.title(&Tr::default()),
        "Statement in a foreign currency"
    );
}
