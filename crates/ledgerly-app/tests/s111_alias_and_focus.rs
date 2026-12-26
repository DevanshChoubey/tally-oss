//! Round s111: an alias with a comma stays one alias when its master is altered, and the MSME bank
//! rates open with the keyboard in their field.
//!
//! Provenance: derived. The books take an alias with a comma (from the command line, an import or
//! another program), and an alteration that changes nothing changes nothing.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s111_saves;

use ledgerly_api::Command;
use ledgerly_app::screens::masters::MasterDraft;
use ledgerly_app::screens::msme_bank_rates::MsmeBankRatesScreen;
use ledgerly_core::Outcome;
use ledgerly_model::{Ledger, MasterSnapshot};
use s111_saves::{CLOCK, rig};

/// `Rent` as another program left it, with these aliases.
fn rent(aliases: &[&str]) -> (ledgerly_model::Books, Ledger, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::create(&dir.path().join("c.ledgerly"), CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let mut ledger = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Rent")
        .unwrap()
        .clone();
    ledger.aliases = aliases.iter().map(|a| (*a).to_owned()).collect();
    let saved = api.execute(Command::AlterLedger(ledger.clone()));
    assert!(matches!(saved, Ok(Outcome::Value(_))), "{saved:?}");
    let books = api.books().unwrap().value().unwrap();
    assert_eq!(books.masters.ledgers[&ledger.id].aliases, ledger.aliases);
    (books, ledger, dir)
}

#[test]
fn an_unchanged_alteration_keeps_every_alias_whole() {
    for aliases in [
        vec!["Rao, Sons and Co", "Office rent"],
        vec!["\"Old\" rent", "19\" rack, rent"],
        vec!["\"", "a"],
        vec!["Office rent"],
        vec![],
    ] {
        let (books, ledger, _dir) = rent(&aliases);
        let stored = MasterSnapshot::Ledger(ledger.clone());
        let form = MasterDraft::from_existing(&stored).value().unwrap();
        let built = form.build(&books, Some(ledger.id.0)).unwrap();
        assert_eq!(built, stored, "{aliases:?}");
    }
}

#[test]
fn aliases_typed_with_commas_between_them_are_still_apart() {
    let (books, ledger, _dir) = rent(&[]);
    let stored = MasterSnapshot::Ledger(ledger.clone());
    let form = MasterDraft::from_existing(&stored).value().unwrap();
    let MasterDraft::Ledger(mut form) = form else {
        panic!("not a ledger form");
    };
    for (typed, wanted) in [
        ("Shop, Office rent", vec!["Shop", "Office rent"]),
        ("\"Rao, Sons\", Shop", vec!["Rao, Sons", "Shop"]),
        // A quote nobody closed is a letter like any other.
        ("\"Shop, Yard", vec!["\"Shop", "Yard"]),
        ("19\" rack, Yard", vec!["19\" rack", "Yard"]),
    ] {
        typed.clone_into(&mut form.aliases);
        let built = MasterDraft::Ledger(form.clone())
            .build(&books, Some(ledger.id.0))
            .unwrap();
        let MasterSnapshot::Ledger(built) = built else {
            panic!("not a ledger");
        };
        assert_eq!(built.aliases, wanted, "{typed}");
    }
}

#[test]
fn the_bank_rates_open_with_the_keyboard_in_their_field() {
    let sample = |path: &std::path::Path| ledgerly_sample::create(path, CLOCK).unwrap();
    let mut r = rig(sample, MsmeBankRatesScreen::new());
    r.until("the rates", MsmeBankRatesScreen::is_read);
    r.frame(Vec::new());
    r.text("01-04-2026 6.5");
    assert_eq!(r.screen().text(), "01-04-2026 6.5");
}
