//! Round s110: a master or the company's details altered by one user is not put back by another who
//! had it open.
//!
//! Provenance: `derived`. An alteration saves the whole record. Meera sets the PIN code of a
//! buyer, Ravi, who opened the buyer before that, changes its name: saved as it stands, Ravi's
//! record would have the old PIN code, and nobody would be told. So the second save is refused and the
//! first change stays.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{
    Api, ApiError, Books, BooksChange, Command, CreditPolicy, InvoiceSettings, PriceListChange,
};
use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_model::{BillWiseConfig, CreditTerms, Ledger, MasterSnapshot, PriceSlab};
use s23_fixture::{ITEM, KA_BUYER, MH_BUYER, company_file, ok};
use time::macros::date;

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

fn buyer(api: &Api) -> Ledger {
    books(api).masters.ledgers.get(&KA_BUYER).unwrap().clone()
}

fn pin(ledger: &Ledger) -> Option<&str> {
    ledger.party.as_ref().unwrap().address.pincode.as_deref()
}

/// `ledger` with a PIN code it does not have in the sample file (that is 560001).
fn with_pin(mut ledger: Ledger) -> Ledger {
    ledger.party.as_mut().unwrap().address.pincode = Some("560002".to_owned());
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
    assert_eq!(pin(&buyer(&ravi)), Some("560002"));
    assert_eq!(buyer(&ravi).name, name);

    // Opened again, it is saved with both changes.
    let opened = buyer(&ravi);
    let form = MasterSnapshot::Ledger(opened.clone());
    let save = Command::AlterLedger(renamed(opened));
    ok(ravi.execute_alteration(&form, &save));
    let now = buyer(&ravi);
    assert_eq!(
        (pin(&now), now.name.as_str()),
        (Some("560002"), "Ka Buyer Stores")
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
    assert_eq!(pin(&buyer(&ravi)), Some("560002"));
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

fn terms(ledger: ledgerly_core::LedgerId, rupees: Option<i64>, check_overdue: bool) -> CreditTerms {
    CreditTerms {
        ledger,
        limit: rupees.map(|r| Paise::new(r * 100)),
        check_overdue,
    }
}

fn terms_now(api: &Api, ledger: ledgerly_core::LedgerId) -> Option<CreditTerms> {
    books(api).masters.credit_terms.get(&ledger).copied()
}

#[test]
fn credit_terms_set_by_another_user_are_not_put_back() {
    // Both screens show the buyer with no limit and no check. Meera sets Rs 50,000. Ravi switches
    // the check on: his row, saved whole, would have no limit again. Overdue bills are checked
    // only for a ledger kept bill by bill, so the buyer is made one first.
    let (_dir, mut meera) = company_file();
    let mut by_bill = buyer(&meera);
    by_bill.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(meera.execute(Command::AlterLedger(by_bill)));
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let shown = terms(KA_BUYER, None, false);
    let hers = terms(KA_BUYER, Some(50_000), false);
    ok(meera.set_credit_terms_from(&[shown], vec![hers]));

    let name = buyer(&ravi).name;
    let his = terms(KA_BUYER, None, true);
    refused_as_changed(ravi.set_credit_terms_from(&[shown], vec![his]), &name);
    assert_eq!(terms_now(&ravi, KA_BUYER), Some(hers));

    // Another party's terms are his to set, and so are this party's once he has seen the limit.
    let other = terms(MH_BUYER, None, false);
    ok(ravi.set_credit_terms_from(&[other], vec![terms(MH_BUYER, Some(10_000), false)]));
    let both = terms(KA_BUYER, Some(50_000), true);
    ok(ravi.set_credit_terms_from(&[hers], vec![both]));
    assert_eq!(terms_now(&ravi, KA_BUYER), Some(both));
}

fn slab(rate: i64) -> PriceSlab {
    PriceSlab {
        from: None,
        less_than: None,
        rate: Rate(Decimal::from(rate)),
        discount_percent: None,
    }
}

fn list(opened: Vec<PriceSlab>, slabs: Vec<PriceSlab>) -> [PriceListChange; 1] {
    [PriceListChange {
        item: ITEM,
        opened,
        slabs,
    }]
}

#[test]
fn a_price_list_set_by_another_user_is_not_put_back() {
    // Neither screen has a Retail list from 1 April 2026. Meera keeps a rate of 120. Ravi, whose
    // screen still shows none, keeps 110: hers would be gone.
    let from = date!(2026 - 04 - 01);
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    ok(meera.set_price_list_from("Retail", from, &list(Vec::new(), vec![slab(120)])));

    let item = books(&ravi)
        .masters
        .stock_items
        .get(&ITEM)
        .unwrap()
        .name
        .clone();
    refused_as_changed(
        ravi.set_price_list_from("Retail", from, &list(Vec::new(), vec![slab(110)])),
        &item,
    );
    let rates = |api: &Api| -> Vec<Vec<PriceSlab>> {
        let books = books(api);
        let item = books.masters.stock_items.get(&ITEM).unwrap();
        item.prices.iter().map(|p| p.slabs.clone()).collect()
    };
    assert_eq!(rates(&ravi), vec![vec![slab(120)]]);

    // Another level is another list; and hers, once seen, may be changed.
    ok(ravi.set_price_list_from("Dealer", from, &list(Vec::new(), vec![slab(100)])));
    ok(ravi.set_price_list_from("Retail", from, &list(vec![slab(120)], vec![slab(110)])));
    let mut now = rates(&ravi);
    now.sort_by_key(|slabs| slabs[0].rate);
    assert_eq!(now, vec![vec![slab(100)], vec![slab(110)]]);
}

#[test]
fn a_setting_saved_whole_does_not_undo_another_users() {
    // The invoice settings are kept together. Meera types the terms, Ravi the signatory, each on
    // the empty settings both opened: Ravi's would have no terms.
    let (_dir, mut meera) = company_file();
    let mut ravi = Api::open(meera.company_file()).unwrap();
    let opened = ravi.invoice_settings().unwrap();
    let hers = InvoiceSettings {
        terms: "Payment in 30 days".to_owned(),
        ..opened.clone()
    };
    ok(meera.set_invoice_settings(&hers));

    let his = InvoiceSettings {
        signatory: "Ravi Kumar".to_owned(),
        ..opened.clone()
    };
    let save = |api: &mut Api, opened: &InvoiceSettings, new: &InvoiceSettings| {
        api.save_if_unchanged("Invoice printing", opened, Api::invoice_settings, |api| {
            api.set_invoice_settings(new)
        })
    };
    refused_as_changed(save(&mut ravi, &opened, &his), "Invoice printing");
    assert_eq!(ravi.invoice_settings().unwrap(), hers);

    // Another setting does not stand in the way of this one.
    meera.catch_up().unwrap();
    meera.set_credit_policy(CreditPolicy::Refuse).unwrap();
    let both = InvoiceSettings {
        signatory: "Ravi Kumar".to_owned(),
        ..hers.clone()
    };
    ok(save(&mut ravi, &hers, &both));
    assert_eq!(ravi.invoice_settings().unwrap(), both);
    assert_eq!(ravi.credit_policy().unwrap(), CreditPolicy::Refuse);
}
