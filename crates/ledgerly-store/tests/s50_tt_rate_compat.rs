//! Round s50: a rate of exchange may hold the TT buying rate TDS is worked at (Income-tax Rules,
//! rule 207). A currency record written before it must keep its bytes (so its record hash) and
//! decode with no TT buying rate; one that has it round-trips.
//!
//! Provenance: `OLD_CURRENCY_CBOR` is observed: the CBOR of the event below as written by the code
//! at commit eb546a7d (before the field existed), printed by a temporary test and kept in
//! claude-tmp/s32-all/s50/old-currency-cbor.txt. It is not produced by the new code.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{CurrencyId, Date, Decimal, Month, Rate};
use ledgerly_model::{Currency, MasterSnapshot, RateOfExchange};
use ledgerly_store::Event;

const OLD_CURRENCY_CBOR: &str = "a16d4d617374657243726561746564a16843757272656e6379ab626964016673796d626f6c61246b666f726d616c5f6e616d65635553446869736f5f636f6465635553446e646563696d616c5f706c61636573027073686f775f696e5f6d696c6c696f6e73f46d7375666669785f73796d626f6cf46d73706163655f6265747765656ef472776f72645f61667465725f646563696d616c6443656e7474776f7264735f646563696d616c5f706c616365730265726174657381a46464617465821907ea190144687374616e646172646238346773656c6c696e67f666627579696e676538332e3530";

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn cbor(event: &Event) -> Vec<u8> {
    let mut bytes = Vec::new();
    ciborium::into_writer(event, &mut bytes).unwrap();
    bytes
}

fn usd(tt_buying: Option<Rate>) -> Event {
    Event::MasterCreated(MasterSnapshot::Currency(Currency {
        id: CurrencyId(1),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: false,
        suffix_symbol: false,
        space_between: false,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: vec![RateOfExchange {
            date: Date::from_calendar_date(2026, Month::November, 20).unwrap(),
            standard: Some(Rate(Decimal::new(84, 0))),
            selling: None,
            buying: Some(Rate(Decimal::new(8350, 2))),
            tt_buying,
        }],
        tally: None,
    }))
}

#[test]
fn an_old_currency_record_keeps_its_bytes_and_has_no_tt_buying_rate() {
    let old = unhex(OLD_CURRENCY_CBOR);
    let back: Event = ciborium::from_reader(old.as_slice()).unwrap();
    assert_eq!(back, usd(None));
    assert_eq!(cbor(&back), old);
}

#[test]
fn a_tt_buying_rate_round_trips_through_the_record() {
    let event = usd(Some(Rate(Decimal::new(8312, 2))));
    let back: Event = ciborium::from_reader(cbor(&event).as_slice()).unwrap();
    assert_eq!(back, event);
}
