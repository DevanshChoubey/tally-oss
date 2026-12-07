//! S50: a rate of exchange may hold the State Bank of India's telegraphic transfer buying rate,
//! which TDS on income payable in a foreign currency is worked at (Income-tax Rules, rule 207(1)
//! and (3)(b), incometaxindia.gov.in/w/rule-207-1, read 2026-12-07 in the browser pane). It is
//! Ledgerly's own field: the product's rates of exchange are Std, Selling and Buying
//! (help.tallysolutions.com/set-up-forex-rates/, read 2026-11-30), none said to be that rate.
//!
//! Every company and figure here is a fictional fixture.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, CreatedId, CurrencyCommand};
use ledgerly_core::{CurrencyId, Decimal, Outcome, Rate};
use ledgerly_engine::currency::DatedRates;
use ledgerly_model::Currency;
use s23_fixture::{company_file, ok};
use time::macros::date;

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

fn with_usd() -> (tempfile::TempDir, Api, CurrencyId) {
    let (dir, mut api) = company_file();
    let made = ok(
        api.execute(Command::Currency(CurrencyCommand::Create(Currency {
            id: CurrencyId(0),
            symbol: "$".to_owned(),
            formal_name: "USD".to_owned(),
            iso_code: "USD".to_owned(),
            decimal_places: 2,
            show_in_millions: false,
            suffix_symbol: false,
            space_between: false,
            word_after_decimal: "Cent".to_owned(),
            words_decimal_places: 2,
            rates: Vec::new(),
            tally: None,
        }))),
    );
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id, got {:?}", made.created);
    };
    (dir, api, id)
}

fn set(api: &mut Api, id: CurrencyId, tt: &str) -> Result<(), String> {
    match api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 06 - 10),
        rates: vec![DatedRates {
            currency: id,
            standard: None,
            selling: None,
            buying: None,
            tt_buying: Some(rate(tt)),
        }],
    })) {
        Ok(Outcome::Value(_)) => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

// provenance: derived: a date with only the TT buying rate is an entry with a rate.
#[test]
fn a_date_with_only_the_tt_buying_rate_is_kept() {
    let (_dir, mut api, id) = with_usd();
    set(&mut api, id, "83.12").unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let usd = books.masters.currencies.get(&id).unwrap();
    assert_eq!(usd.rates.len(), 1);
    assert_eq!(usd.rates[0].tt_buying, Some(rate("83.12")));
    assert_eq!(usd.rates[0].standard, None);
}

// provenance: derived: a rate is rupees for one unit, so it must be above zero.
#[test]
fn a_tt_buying_rate_of_zero_is_refused() {
    let (_dir, mut api, id) = with_usd();
    let why = set(&mut api, id, "0").unwrap_err();
    assert!(why.contains("TT buying rate"), "{why}");
}
