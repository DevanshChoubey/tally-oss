//! Round s110: a master or the company's details altered by one user is not put back by another who
//! had it open.
//!
//! Provenance: `derived`. An alteration saves the whole record. Meera sets the PIN code of a
//! buyer, Ravi, who opened the buyer before that, changes its name: saved as it stands, Ravi's
//! record would have no PIN code, and nobody would be told. So the second save is refused and the
//! first change stays.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Books, BooksChange, Command};
use ledgerly_core::Outcome;
use ledgerly_model::{Ledger, MasterSnapshot};
use s23_fixture::{KA_BUYER, company_file, ok};

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

fn buyer(api: &Api) -> Ledger {
    books(api).masters.ledgers.get(&KA_BUYER).unwrap().clone()
}

fn pin(ledger: &Ledger) -> Option<&str> {
    ledger.party.as_ref().unwrap().address.pincode.as_deref()
}

fn with_pin(mut ledger: Ledger) -> Ledger {
    ledger.party.as_mut().unwrap().address.pincode = Some("560001".to_owned());
    ledger
}

fn renamed(mut ledger: Ledger) -> Ledger {
    "Ka Buyer Stores".clone_into(&mut ledger.name);
    ledger
}

fn refused_as_changed<T: Debug>(out: Result<Outcome<T>, ApiError>, name: &str) {
    match out {
        Err(ApiError::BooksChanged(BooksChange::ThisRecord(said))) => assert_eq!(said, name),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_form_opened_before_another_users_change_does_not_undo_it() {
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let opened = buyer(&ravi);
    let name = opened.name.clone();
    ok(meera.execute(Command::AlterLedger(with_pin(opened.clone()))));

    // Ravi's program has read the newest books since; the form still holds the ledger it opened.
    assert!(ravi.catch_up().unwrap());
    let form = MasterSnapshot::Ledger(opened.clone());
    let save = Command::AlterLedger(renamed(opened));
    refused_as_changed(ravi.execute_alteration(&form, &save), &name);
    assert_eq!(pin(&buyer(&ravi)), Some("560001"));
    assert_eq!(buyer(&ravi).name, name);

    // Opened again, it is saved with both changes.
    let opened = buyer(&ravi);
    let form = MasterSnapshot::Ledger(opened.clone());
    let save = Command::AlterLedger(renamed(opened));
    ok(ravi.execute_alteration(&form, &save));
    let now = buyer(&ravi);
    assert_eq!(
        (pin(&now), now.name.as_str()),
        (Some("560001"), "Ka Buyer Stores")
    );
}

#[test]
fn an_alteration_that_meets_another_one_on_the_way_does_not_undo_it() {
    // Neither program has read the other's change: the save finds it, and must not simply be
    // worked out again on the newest books.
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let opened = buyer(&ravi);
    let name = opened.name.clone();
    ok(meera.execute(Command::AlterLedger(with_pin(opened.clone()))));
    refused_as_changed(ravi.execute(Command::AlterLedger(renamed(opened))), &name);
    assert_eq!(pin(&buyer(&ravi)), Some("560001"));
}

#[test]
fn a_change_to_another_master_does_not_stop_the_save() {
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let opened = buyer(&ravi);
    let mut other = books(&meera)
        .masters
        .ledgers
        .get(&s23_fixture::MH_BUYER)
        .unwrap()
        .clone();
    other.name = "Mh Buyer Stores".to_owned();
    ok(meera.execute(Command::AlterLedger(other)));
    let form = MasterSnapshot::Ledger(opened.clone());
    ok(ravi.execute_alteration(&form, &Command::AlterLedger(renamed(opened))));
    assert_eq!(buyer(&ravi).name, "Ka Buyer Stores");
}

#[test]
fn the_companys_details_are_not_put_back_either() {
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let opened = books(&ravi).company;
    let mut hers = opened.clone();
    hers.address.pincode = Some("560001".to_owned());
    ok(meera.alter_company_from(&opened, &hers));
    let mut his = opened.clone();
    his.mailing_name = Some("Test Traders, Bengaluru".to_owned());
    refused_as_changed(ravi.alter_company_from(&opened, &his), &opened.name);
    let now = books(&ravi).company;
    assert_eq!(now, hers);
}
