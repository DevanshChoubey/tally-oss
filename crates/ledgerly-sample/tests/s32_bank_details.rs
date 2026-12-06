//! Round s32: every line of the sample company on a bank ledger carries its bank details, so the
//! matcher's suggestions on the sample's Saptagiri statement can be confirmed (before this round
//! the five uncleared November lines had none, and confirming them was refused with "the voucher
//! has no bank line to match").
//!
//! Provenance (`derived`): the instrument of each November line is read from the bank's own words
//! for it in the sample statement (`assets/saptagiri-nov-2026.mt940`, the mock's `STMT.lines`):
//! PY/0315 "NEFT/SHARMA PROPERTIES/RENT NOV" and RC/0215 "NEFT CR/SHREE GANESH TRADERS" and
//! RC/0219 "NEFT CR/KSK INDORE" are NEFT; PY/0316 "BILLPAY/CITY POWER DIST" and CT/0021
//! "ATM WDL/SELF" name no transfer kind, so they are Other. PY/0318 is cheque 004512 (the seed's
//! own `chq`). None of them is cleared on 20 Nov 2026.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests stop on any failure"
)]

use ledgerly_api::Api;
use ledgerly_core::{Clock, Outcome};
use ledgerly_model::{Books, InstrumentKind, MatchKind, ReservedGroup};
use time::OffsetDateTime;

fn sample() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("sample.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    (dir, api)
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn is_bank(books: &Books, ledger: ledgerly_core::LedgerId) -> bool {
    books
        .masters
        .ledgers
        .get(&ledger)
        .and_then(|l| l.group)
        .and_then(|g| books.masters.groups.get(&g))
        .is_some_and(|g| g.reserved == Some(ReservedGroup::BankAccounts))
}

#[test]
fn every_bank_line_of_the_sample_has_bank_details() {
    let (_dir, api) = sample();
    let books = books(&api);
    let missing: Vec<String> = books
        .vouchers
        .values()
        .filter(|v| {
            v.ledger_lines
                .iter()
                .any(|l| is_bank(&books, l.ledger) && l.bank.is_none())
        })
        .map(|v| v.number.clone().unwrap_or_default())
        .collect();
    assert_eq!(missing, Vec::<String>::new());
}

#[test]
fn the_november_lines_name_the_instrument_the_statement_shows() {
    let (_dir, api) = sample();
    let books = books(&api);
    let instrument = |number: &str| {
        let v = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(number))
            .unwrap();
        let bank = v
            .ledger_lines
            .iter()
            .find(|l| is_bank(&books, l.ledger))
            .and_then(|l| l.bank.as_deref())
            .unwrap();
        (bank.instrument, bank.bank_date)
    };
    assert_eq!(instrument("PY/0315"), (InstrumentKind::Neft, None));
    assert_eq!(instrument("RC/0215"), (InstrumentKind::Neft, None));
    assert_eq!(instrument("PY/0316"), (InstrumentKind::Other, None));
    assert_eq!(instrument("CT/0021"), (InstrumentKind::Other, None));
    assert_eq!(instrument("RC/0219"), (InstrumentKind::Neft, None));
    assert_eq!(instrument("PY/0318"), (InstrumentKind::Cheque, None));
}

#[test]
fn each_exact_suggestion_on_the_sample_statement_can_be_confirmed() {
    let (_dir, mut api) = sample();
    let books = books(&api);
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let stored = api.stored_bank_statements(bank).unwrap();
    let (statement, _) = stored.last().unwrap();
    let statement = *statement;
    let Outcome::Value(candidates) = api.bank_suggestions(statement, &[]).unwrap() else {
        panic!("suggestions")
    };
    let exact: Vec<_> = candidates
        .into_iter()
        .filter(|c| c.kind == MatchKind::Exact)
        .collect();
    assert_ne!(exact.len(), 0, "the matcher suggests something to confirm");
    for c in &exact {
        match api.confirm_bank_match(statement, c) {
            Ok(Outcome::Value(_)) => {}
            other => panic!("confirming {:?} gave {other:?}", c.vouchers),
        }
    }
}
