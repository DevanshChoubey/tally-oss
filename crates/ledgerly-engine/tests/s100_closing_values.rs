//! Round s100: closing stock entered by hand on a Stock-in-Hand ledger (the ledger commands).
//!
//! Provenance, for every expected value below, is `derived`: the product's help
//! (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-20) enters closing stock in the
//! Stock-in-Hand ledger "with the closing date and amount", with Integrate Accounts with
//! Inventory off, and says that "you can enter different dates and their closing stock values".
//! The rules on duplicate dates, dates before the books begin and negative amounts are ours (a
//! value is for one day, the books have no earlier day, and stock is never below nothing).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode};
use ledgerly_engine::EngineError;
use ledgerly_engine::masters_accounts::{alter_ledger, create_ledger};
use ledgerly_model::{
    Address, Books, ClosingValue, Company, EntityKind, Features, Group, Ledger, MasterSnapshot,
    Masters, NegativeStockPolicy, ReservedGroup,
};
use ledgerly_store::Event;
use time::macros::date;

fn group(id: u64, name: &str, reserved: Option<ReservedGroup>, parent: Option<u64>) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        parent: parent.map(GroupId),
        reserved,
        nature: None,
        affects_gross_profit: false,
        tally: None,
    }
}

fn ledger(id: u64, name: &str, group: u64, values: Vec<ClosingValue>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GroupId(group)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: values,
    }
}

fn value(date: time::Date, rupees: i64) -> ClosingValue {
    ClosingValue {
        date,
        amount: Paise::new(rupees * 100),
    }
}

/// Groups: 1 Current Assets, 2 Stock-in-Hand (under 1), 3 Sub stock (under 2), 4 Sundry Debtors.
/// Ledgers: 1 Godown stock (group 2), 5 Debtor (group 4).
fn books(inventory: bool) -> Books {
    let mut masters = Masters::default();
    for g in [
        group(
            1,
            "Current Assets",
            Some(ReservedGroup::CurrentAssets),
            None,
        ),
        group(
            2,
            "Stock-in-Hand",
            Some(ReservedGroup::StockInHand),
            Some(1),
        ),
        group(3, "Sub stock", None, Some(2)),
        group(
            4,
            "Sundry Debtors",
            Some(ReservedGroup::SundryDebtors),
            Some(1),
        ),
    ] {
        masters.groups.insert(g.id, g);
    }
    for l in [
        ledger(1, "Godown stock", 2, Vec::new()),
        ledger(5, "Debtor", 4, Vec::new()),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Fictional Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2025 - 04 - 01),
            books_begin: date!(2025 - 04 - 01),
            entity_kind: EntityKind::Proprietorship,
            features: Features {
                inventory,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn is_invalid(out: &Result<Outcome<Vec<Event>>, EngineError>) -> bool {
    matches!(out, Err(EngineError::Invalid { field, .. }) if field == "closing stock")
}

#[test]
fn values_are_kept_in_date_order_and_alter_replaces_them() {
    let b = books(false);
    let unsorted = vec![
        value(date!(2025 - 05 - 31), 40),
        value(date!(2025 - 04 - 30), 30),
    ];
    let altered = ledger(1, "Godown stock", 2, unsorted);
    let Ok(Outcome::Value(events)) = alter_ledger(altered, &b) else {
        panic!("the alteration is refused");
    };
    let [Event::MasterAltered { after, .. }] = events.as_slice() else {
        panic!("one alteration event expected");
    };
    let MasterSnapshot::Ledger(after) = after else {
        panic!("a ledger is stored");
    };
    // derived: two values entered in the wrong order are stored in date order.
    assert_eq!(
        after.closing_values,
        vec![
            value(date!(2025 - 04 - 30), 30),
            value(date!(2025 - 05 - 31), 40)
        ]
    );
}

#[test]
fn a_value_removed_leaves_the_ledger_as_before() {
    let mut b = books(false);
    let with = ledger(1, "Godown stock", 2, vec![value(date!(2025 - 04 - 30), 30)]);
    b.masters.ledgers.insert(with.id, with);
    let cleared = ledger(1, "Godown stock", 2, Vec::new());
    let Ok(Outcome::Value(events)) = alter_ledger(cleared, &b) else {
        panic!("the alteration is refused");
    };
    let [Event::MasterAltered { after, .. }] = events.as_slice() else {
        panic!("one alteration event expected");
    };
    // derived: removing the only value leaves no value on the stored ledger.
    let MasterSnapshot::Ledger(after) = after else {
        panic!("a ledger is stored");
    };
    assert_eq!(after.closing_values, Vec::new());
}

#[test]
fn a_sub_group_of_stock_in_hand_may_hold_values() {
    let b = books(false);
    let sub = ledger(7, "Packing stock", 3, vec![value(date!(2025 - 04 - 30), 5)]);
    assert!(matches!(create_ledger(sub, &b), Ok(Outcome::Value(_))));
}

#[test]
fn a_duplicate_date_is_refused() {
    let b = books(false);
    let two = vec![
        value(date!(2025 - 04 - 30), 30),
        value(date!(2025 - 04 - 30), 31),
    ];
    assert!(is_invalid(&alter_ledger(
        ledger(1, "Godown stock", 2, two),
        &b
    )));
}

#[test]
fn a_date_before_the_books_begin_is_refused() {
    let b = books(false);
    let early = vec![value(date!(2025 - 03 - 31), 30)];
    assert!(is_invalid(&alter_ledger(
        ledger(1, "Godown stock", 2, early),
        &b
    )));
}

#[test]
fn a_negative_value_is_refused() {
    let b = books(false);
    let negative = vec![value(date!(2025 - 04 - 30), -1)];
    assert!(is_invalid(&alter_ledger(
        ledger(1, "Godown stock", 2, negative),
        &b
    )));
}

#[test]
fn a_ledger_outside_stock_in_hand_is_refused() {
    let b = books(false);
    let debtor = ledger(5, "Debtor", 4, vec![value(date!(2025 - 04 - 30), 30)]);
    assert!(is_invalid(&alter_ledger(debtor, &b)));
}

#[test]
fn a_company_that_values_its_items_is_refused() {
    let b = books(true);
    let stock = ledger(1, "Godown stock", 2, vec![value(date!(2025 - 04 - 30), 30)]);
    assert!(is_invalid(&alter_ledger(stock, &b)));
}
