//! Round s46: the import screen's step-by-step path looks for the other program and lists its
//! companies through the facade (`Api::find_tally_companies_with`), with the period an import into
//! these books asks for.
//!
//! Provenance. The reply is a fictional, hand-built collection of companies in the shape the
//! bridge's own discover tests serve (`ledgerly-tally-bridge/tests/b1_discover.rs`); nothing is
//! `observed`. The period is `derived` from `import_range`'s rule: from the books' beginning to
//! 31 March of the financial year that holds today (the year starts on 1 April).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::cell::RefCell;

use ledgerly_api::{Api, ApiError, TallyCompanies};
use ledgerly_core::{Clock, CompanyId, Outcome, Period, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// A new company file on 21 November 2026.
fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    (dir, api)
}

/// Replays one canned answer and counts the requests.
struct Fixture {
    reply: Result<String, TransportError>,
    seen: RefCell<usize>,
}

impl TallyTransport for Fixture {
    fn post(&self, _xml_request: &str) -> Result<String, TransportError> {
        *self.seen.borrow_mut() += 1;
        self.reply.clone()
    }
}

fn answering(reply: Result<String, TransportError>) -> Fixture {
    Fixture {
        reply,
        seen: RefCell::new(0),
    }
}

const TWO_COMPANIES: &str = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER>\
    <BODY><DATA><COLLECTION>\
    <COMPANY NAME=\"Acme Traders\"><NAME TYPE=\"String\">Acme Traders</NAME></COMPANY>\
    <COMPANY NAME=\"Beta Stores\"><NAME TYPE=\"String\">Beta Stores</NAME></COMPANY>\
    </COLLECTION></DATA></BODY></ENVELOPE>";

#[test]
fn the_companies_come_with_the_period_an_import_asks_for() {
    let (_dir, mut api) = setup();
    let t = answering(Ok(TWO_COMPANIES.to_owned()));
    let found = api.find_tally_companies_with(&t).unwrap();
    // derived: books begin 1 Apr 2026; today, 21 Nov 2026, is in FY 2026-27, which ends
    // 31 Mar 2027.
    let period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    assert_eq!(
        found,
        Outcome::Value(TallyCompanies::Listed {
            names: vec!["Acme Traders".to_owned(), "Beta Stores".to_owned()],
            period,
        })
    );
    assert_eq!(*t.seen.borrow(), 1);
}

#[test]
fn a_program_that_is_not_running_names_the_port() {
    let (_dir, mut api) = setup();
    let t = answering(Err(TransportError::TallyNotRunning { port: 9000 }));
    let found = api.find_tally_companies_with(&t).unwrap();
    assert_eq!(
        found,
        Outcome::Value(TallyCompanies::NotRunning { port: 9000 })
    );
}

#[test]
fn an_http_error_is_an_error_not_an_empty_list() {
    let (_dir, mut api) = setup();
    let t = answering(Err(TransportError::Http { status: 500 }));
    let found = api.find_tally_companies_with(&t);
    assert!(matches!(found, Err(ApiError::Detect(_))), "{found:?}");
    assert!(
        found.is_err_and(|e| e.to_string().contains("500")),
        "the error names the HTTP status"
    );
}
