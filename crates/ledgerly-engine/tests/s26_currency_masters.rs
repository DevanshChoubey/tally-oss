//! Round s26: currency masters, rates of exchange and the currency a ledger is kept in.
//!
//! Provenance: every rule tested is from the product's help, read 2026-11-30:
//! - <https://help.tallysolutions.com/create-alter-or-delete-currencies/> (the fields; a unique
//!   symbol and formal name; the ISO code is three letters; decimal places in words "equal to or
//!   lesser than" the number of decimal places; a used currency cannot be deleted);
//! - <https://help.tallysolutions.com/set-up-forex-rates/> (standard, selling and buying rates by
//!   date, altered "multiple times in a day");
//! - <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/> (bill-wise
//!   only for the base currency; the opening balance in a foreign currency; the worked products
//!   of an amount and a rate).

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap, index and panic (engineering rule B2)"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, Paise, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::currency::{
    DatedRates, alter_currency, create_currency, delete_currency, set_ledger_currency,
    set_rates_of_exchange,
};
use ledgerly_model::{Currency, LedgerCurrency, MasterSnapshot, base_value};
use ledgerly_store::Event;
use s26_fixture::*;
use time::macros::date;

fn events(out: Result<Outcome<Vec<Event>>, EngineError>) -> Vec<Event> {
    match out.unwrap() {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn field_of(out: Result<Outcome<Vec<Event>>, EngineError>) -> String {
    match out {
        Err(EngineError::Invalid { field, .. }) => field,
        other => panic!("expected an Invalid error, got {other:?}"),
    }
}

#[test]
fn a_currency_is_created_with_every_field_the_help_lists() {
    let b = books();
    let got = events(create_currency(usd(), &b));
    assert_eq!(
        got,
        vec![Event::MasterCreated(MasterSnapshot::Currency(usd()))]
    );
}

#[test]
fn the_symbol_and_the_formal_name_are_unique() {
    let b = books_with_usd(Vec::new());
    let same_symbol = Currency {
        id: ledgerly_core::CurrencyId(2),
        formal_name: "AUD".to_owned(),
        iso_code: "AUD".to_owned(),
        ..usd()
    };
    assert!(matches!(
        create_currency(same_symbol, &b),
        Err(EngineError::Duplicate { .. })
    ));
    let same_name = Currency {
        id: ledgerly_core::CurrencyId(2),
        symbol: "US$".to_owned(),
        formal_name: "usd".to_owned(),
        ..usd()
    };
    assert!(matches!(
        create_currency(same_name, &b),
        Err(EngineError::Duplicate { .. })
    ));
}

#[test]
fn the_company_currency_symbol_and_name_are_taken() {
    let b = books();
    let rupee = Currency {
        symbol: "₹".to_owned(),
        ..usd()
    };
    assert!(matches!(
        create_currency(rupee, &b),
        Err(EngineError::Duplicate { .. })
    ));
    let inr = Currency {
        formal_name: "INR".to_owned(),
        ..usd()
    };
    assert!(matches!(
        create_currency(inr, &b),
        Err(EngineError::Duplicate { .. })
    ));
}

#[test]
fn the_iso_code_is_three_letters_or_blank() {
    let b = books();
    let two = Currency {
        iso_code: "US".to_owned(),
        ..usd()
    };
    assert_eq!(field_of(create_currency(two, &b)), "ISO currency code");
    let digits = Currency {
        iso_code: "840".to_owned(),
        ..usd()
    };
    assert_eq!(field_of(create_currency(digits, &b)), "ISO currency code");
    let blank = Currency {
        iso_code: String::new(),
        ..usd()
    };
    assert_eq!(events(create_currency(blank, &b)).len(), 1);
}

#[test]
fn decimal_places_in_words_are_at_most_the_decimal_places() {
    let b = books();
    let more = Currency {
        decimal_places: 2,
        words_decimal_places: 3,
        ..usd()
    };
    assert_eq!(
        field_of(create_currency(more, &b)),
        "decimal places for amounts in words"
    );
    let equal = Currency {
        decimal_places: 3,
        words_decimal_places: 3,
        ..usd()
    };
    assert_eq!(events(create_currency(equal, &b)).len(), 1);
}

#[test]
fn rates_are_one_entry_per_date_in_date_order_and_above_zero() {
    let b = books_with_usd(Vec::new());
    let out_of_order = Currency {
        rates: vec![
            rates(date!(2021 - 05 - 05), Some("76"), None, None),
            rates(date!(2021 - 05 - 02), Some("74.16"), None, None),
        ],
        ..usd()
    };
    assert_eq!(
        field_of(alter_currency(out_of_order, &b)),
        "rates of exchange"
    );
    let empty = Currency {
        rates: vec![rates(date!(2021 - 05 - 02), None, None, None)],
        ..usd()
    };
    assert_eq!(field_of(alter_currency(empty, &b)), "rates of exchange");
    let zero = Currency {
        rates: vec![rates(date!(2021 - 05 - 02), None, Some("0"), None)],
        ..usd()
    };
    assert_eq!(field_of(alter_currency(zero, &b)), "selling rate");
}

#[test]
fn rates_for_a_date_replace_that_dates_entry_and_keep_date_order() {
    let b = books_with_usd(vec![
        rates(date!(2021 - 05 - 02), Some("74.16"), None, None),
        rates(date!(2021 - 05 - 10), Some("75"), None, None),
    ]);
    let set = |standard: &str| DatedRates {
        currency: USD,
        standard: Some(rate(standard)),
        selling: Some(rate("75.50")),
        buying: None,
        tt_buying: None,
    };
    let got = events(set_rates_of_exchange(
        date!(2021 - 05 - 05),
        &[set("76")],
        &b,
    ));
    let Event::MasterAltered {
        after: MasterSnapshot::Currency(after),
        ..
    } = &got[0]
    else {
        panic!("expected a currency alteration, got {got:?}");
    };
    assert_eq!(
        after.rates,
        vec![
            rates(date!(2021 - 05 - 02), Some("74.16"), None, None),
            rates(date!(2021 - 05 - 05), Some("76"), Some("75.50"), None),
            rates(date!(2021 - 05 - 10), Some("75"), None, None),
        ]
    );
    // Altered again the same day: the date's entry is replaced, not added.
    let b2 = books_with_usd(after.rates.clone());
    let again = events(set_rates_of_exchange(
        date!(2021 - 05 - 05),
        &[set("76.25")],
        &b2,
    ));
    let Event::MasterAltered {
        after: MasterSnapshot::Currency(after2),
        ..
    } = &again[0]
    else {
        panic!("expected a currency alteration");
    };
    assert_eq!(after2.rates.len(), 3);
    assert_eq!(after2.rates[1].standard, Some(rate("76.25")));
    // No rate at all removes the date's entry.
    let clear = DatedRates {
        currency: USD,
        standard: None,
        selling: None,
        buying: None,
        tt_buying: None,
    };
    let removed = events(set_rates_of_exchange(date!(2021 - 05 - 05), &[clear], &b2));
    let Event::MasterAltered {
        after: MasterSnapshot::Currency(after3),
        ..
    } = &removed[0]
    else {
        panic!("expected a currency alteration");
    };
    assert_eq!(after3.rates.len(), 2);
}

#[test]
fn the_rate_in_force_is_the_latest_on_or_before_the_date() {
    let c = Currency {
        rates: vec![
            rates(date!(2021 - 05 - 02), Some("74.16"), None, None),
            rates(date!(2021 - 05 - 05), Some("76"), None, None),
        ],
        ..usd()
    };
    assert_eq!(c.rates_on(date!(2021 - 05 - 01)), None);
    assert_eq!(
        c.rates_on(date!(2021 - 05 - 04)).unwrap().standard,
        Some(rate("74.16"))
    );
    assert_eq!(
        c.rates_on(date!(2021 - 05 - 05)).unwrap().standard,
        Some(rate("76"))
    );
}

#[test]
fn a_currency_a_voucher_or_ledger_uses_is_not_deleted() {
    let b = books_with_usd(Vec::new());
    let mut v = voucher(1, T_SALES, date!(2021 - 05 - 02), Vec::new());
    v.rare.forex.push(on_line(0, fx("100", "90")));
    let used = with_voucher(b.clone(), v);
    assert!(matches!(
        delete_currency(USD, &used),
        Err(EngineError::InUse { vouchers: 1 })
    ));
    let mut kept = b.clone();
    kept.masters.ledger_currencies.insert(
        USD_BANK,
        LedgerCurrency {
            ledger: USD_BANK,
            currency: USD,
            opening: None,
        },
    );
    assert!(matches!(
        delete_currency(USD, &kept),
        Err(EngineError::InUseByMaster { .. })
    ));
    assert_eq!(events(delete_currency(USD, &b)).len(), 1);
}

/// derived: the FAQ's settlement example (bill settlement rounding) shows
/// $602.34 x 74.16 = 44,669.5344 as INR 44,669.53, $603.34 x 74.16 = 44,743.6944 as INR 44,743.69
/// and $1,205.68 x 74.16 = 89,413.2288 as INR 89,413.23; $10,000 x 74.16 = 741,600 exactly.
#[test]
fn a_base_value_is_exact_or_the_nearest_paisa_as_the_help_shows() {
    assert_eq!(
        base_value(dec("602.34"), rate("74.16")),
        Outcome::Value(paise(4_466_953))
    );
    assert_eq!(
        base_value(dec("603.34"), rate("74.16")),
        Outcome::Value(paise(4_474_369))
    );
    assert_eq!(
        base_value(dec("1205.68"), rate("74.16")),
        Outcome::Value(paise(8_941_323))
    );
    assert_eq!(
        base_value(dec("10000"), rate("74.16")),
        Outcome::Value(paise(74_160_000))
    );
}

/// derived: $0.05 at 0.1 = 0.005 rupee, exactly half a paisa; no help page shows a half.
#[test]
fn a_base_value_exactly_half_a_paisa_is_unsupported() {
    assert!(base_value(dec("0.05"), rate("0.1")).is_unsupported());
}

fn usd_bank(opening: Paise) -> ledgerly_model::Ledger {
    let mut l = ledger(USD_BANK, "Dollar Bank", false);
    l.opening = SignedAmount::dr(opening);
    l
}

#[test]
fn a_ledger_is_kept_in_a_currency_with_its_opening_balance_in_it() {
    let b = books_with_usd(vec![rates(
        date!(2021 - 03 - 31),
        Some("74.16"),
        None,
        None,
    )]);
    // derived: $1,000 at 74.16 = 74,160.00.
    let entry = LedgerCurrency {
        ledger: USD_BANK,
        currency: USD,
        opening: Some(fx("1000", "74.16")),
    };
    let got = events(set_ledger_currency(
        usd_bank(paise(7_416_000)),
        Some(entry),
        &b,
    ));
    assert!(got.contains(&Event::MasterCreated(MasterSnapshot::LedgerCurrency(entry))));
}

#[test]
fn a_foreign_opening_balance_must_be_worth_the_ledgers_opening_balance() {
    let b = books_with_usd(Vec::new());
    let entry = LedgerCurrency {
        ledger: USD_BANK,
        currency: USD,
        opening: Some(fx("1000", "74.16")),
    };
    assert!(
        set_ledger_currency(usd_bank(paise(7_500_000)), Some(entry), &b)
            .unwrap()
            .is_unsupported()
    );
    let none = LedgerCurrency {
        opening: None,
        ..entry
    };
    assert_eq!(
        field_of(set_ledger_currency(
            usd_bank(paise(7_416_000)),
            Some(none),
            &b
        )),
        "opening balance"
    );
}

#[test]
fn a_ledger_in_a_foreign_currency_is_not_kept_bill_by_bill() {
    let b = books_with_usd(Vec::new());
    let entry = LedgerCurrency {
        ledger: DEBTOR,
        currency: USD,
        opening: None,
    };
    assert_eq!(
        field_of(set_ledger_currency(
            ledger(DEBTOR, "Overseas Buyer", true),
            Some(entry),
            &b
        )),
        "bill-wise"
    );
}

#[test]
fn a_ledger_vouchers_post_to_keeps_its_currency() {
    let b = books_with_usd(Vec::new());
    let v = voucher(
        1,
        T_RECEIPT,
        date!(2021 - 05 - 02),
        vec![line(USD_BANK, SignedAmount::dr(paise(100)), Vec::new())],
    );
    let used = with_voucher(b, v);
    let entry = LedgerCurrency {
        ledger: USD_BANK,
        currency: USD,
        opening: None,
    };
    assert!(matches!(
        set_ledger_currency(usd_bank(Paise::ZERO), Some(entry), &used),
        Err(EngineError::InUse { vouchers: 1 })
    ));
}
