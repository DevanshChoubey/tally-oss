//! Round s26: currency masters through the API. A currency, its rates of exchange and a ledger
//! kept in it are saved, survive reopening the company file, and keep the projections in step
//! with the event log.
//!
//! Sources, read 2026-11-30: <https://help.tallysolutions.com/create-alter-or-delete-currencies/>,
//! <https://help.tallysolutions.com/set-up-forex-rates/> and the forex FAQ
//! <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>. All data
//! is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, CreatedId, CurrencyCommand};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount};
use ledgerly_engine::currency::DatedRates;
use ledgerly_model::{Currency, ForexAmount, LedgerCurrency, RateOfExchange, ReservedGroup};
use s23_fixture::{company_file, ok, plain};
use time::macros::date;

fn usd() -> Currency {
    Currency {
        id: CurrencyId(0),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: true,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: Vec::new(),
        tally: None,
    }
}

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

#[test]
fn a_currency_with_rates_and_a_ledger_kept_in_it_survive_reopening() {
    let (dir, mut api) = company_file();
    api.enable_projections().unwrap();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id, got {:?}", made.created);
    };
    ok(api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 03 - 31),
        rates: vec![DatedRates {
            currency: id,
            standard: Some(rate("74.16")),
            selling: Some(rate("74")),
            buying: Some(rate("74.50")),
        }],
    })));
    let bank = LedgerId(90);
    ok(api.execute(Command::CreateLedger(plain(
        bank,
        "Dollar Account",
        ReservedGroup::BankAccounts,
    ))));
    // derived: $1,000 at 74.16 = 74,160.00.
    let mut altered = plain(bank, "Dollar Account", ReservedGroup::BankAccounts);
    altered.opening = SignedAmount::dr(Paise::new(7_416_000));
    let entry = LedgerCurrency {
        ledger: bank,
        currency: id,
        opening: Some(ForexAmount {
            currency: id,
            amount: Decimal::from(1000),
            rate: rate("74.16"),
        }),
    };
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(altered),
            currency: Some(entry),
        })),
    );
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let api = Api::open(&path).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    let c = &books.masters.currencies[&id];
    assert_eq!(c.formal_name, "USD");
    assert_eq!(
        c.rates,
        vec![RateOfExchange {
            date: date!(2026 - 03 - 31),
            standard: Some(rate("74.16")),
            selling: Some(rate("74")),
            buying: Some(rate("74.50")),
        }]
    );
    assert_eq!(books.masters.ledger_currencies[&bank], entry);
    assert_eq!(
        books.masters.ledgers[&bank].opening,
        SignedAmount::dr(Paise::new(7_416_000))
    );
    assert!(api.verify().unwrap().is_ok());
    assert!(api.rebuild_check().unwrap().is_match());
}

#[test]
fn deleting_a_ledger_kept_in_a_currency_removes_its_currency_entry() {
    let (_dir, mut api) = company_file();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let bank = LedgerId(90);
    let l = plain(bank, "Dollar Account", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(l.clone())));
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(l),
            currency: Some(LedgerCurrency {
                ledger: bank,
                currency: id,
                opening: None,
            }),
        })),
    );
    ok(api.execute(Command::DeleteLedger(bank)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    assert!(books.masters.ledger_currencies.is_empty());
    // With no ledger kept in it, the currency can go.
    ok(api.execute(Command::Currency(CurrencyCommand::Delete(id))));
}
