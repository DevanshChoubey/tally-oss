//! Round s111: a stored bank rate or Schedule III choice that no screen or command could have stored
//! is named and refused when it is read, and no figure is worked out from it.
//!
//! Provenance: `derived` from the checks made when each is stored: a bank rate is above 0 and below
//! 100 with at most four places, one for each date ([`ledgerly_model::BankRates::new`]); a part of a
//! balance is not less than nil and under a line of the Balance Sheet; stock goes to one of three
//! lines ([`ledgerly_reports::schedule3::refusal`]).
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

use crate::{Api, ApiError, MSME_BANK_RATE_KEY};

fn open(dir: &Path) -> Api {
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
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
    };
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    Api::create(&dir.join("c.ledgerly"), &company, clock).unwrap()
}

fn names<T>(out: Result<T, ApiError>, wanted: &str) -> bool {
    matches!(out, Err(ApiError::BadSetting { key, .. }) if key == wanted)
}

#[test]
fn a_bank_rate_that_could_not_be_entered_is_refused_when_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = open(dir.path());
    // The stored date is the year and the day of the year.
    for value in [
        r#"[{"from":[2024,92],"percent":"-6.5"}]"#,
        r#"[{"from":[2024,92],"percent":"650"}]"#,
        r#"[{"from":[2024,92],"percent":"6.5"},{"from":[2024,92],"percent":"6.75"}]"#,
    ] {
        api.change_setting(MSME_BANK_RATE_KEY, value).unwrap();
        assert!(names(api.msme_bank_rates(), MSME_BANK_RATE_KEY), "{value}");
    }
    let good = r#"[{"from":[2024,92],"percent":"6.5"}]"#;
    api.change_setting(MSME_BANK_RATE_KEY, good).unwrap();
    let rates = api.msme_bank_rates().unwrap();
    assert_eq!(rates.rates().len(), 1);
}

#[test]
fn a_schedule_iii_choice_that_could_not_be_made_is_refused_when_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = open(dir.path());
    let part = "schedule3.part.1.2027-03-31";
    for (key, value) in [
        (part, "short-term-borrowings|-100"),
        (part, "other-expenses|100"),
        (part, "trade-payables-by-class|100"),
        ("schedule3.stock.all", "share-capital"),
    ] {
        api.change_setting(key, value).unwrap();
        assert!(names(api.schedule3_heads(), key), "{key} {value}");
        api.change_setting(key, "").unwrap();
    }
    for (key, value) in [
        (part, "short-term-borrowings|100"),
        (part, "short-term-borrowings|0"),
        ("schedule3.stock.all", "changes-in-inventories"),
    ] {
        api.change_setting(key, value).unwrap();
        assert!(api.schedule3_heads().is_ok(), "{key} {value}");
    }
}
