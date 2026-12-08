//! S25: a voucher posted with id 0 (unassigned), as the app's voucher entry and item invoice
//! post it, gets the next free voucher id, the same way a `Create*` command with id 0 does.
//!
//! Provenance: `derived`. The contract in `crates/ledgerly-api/src/command.rs` (`next_id`): id 0
//! means "unassigned", and the next free id is one more than the largest id in use. Two new
//! vouchers posted one after the other are two vouchers, each saved under its own id.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, ReservedLedger, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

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

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("books unsupported: {u:?}"),
    }
}

fn new_company(dir: &std::path::Path) -> Api {
    match Api::create_company(&dir.join("c.ledgerly"), &company(), clock()).unwrap() {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn creditor(name: &str) -> Ledger {
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryCreditors))
        .unwrap()
        .id;
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn journal(b: &Books, type_id: Option<VoucherTypeId>, a: LedgerId, c: LedgerId) -> Voucher {
    let type_id = type_id.unwrap_or_else(|| {
        b.masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Journal)
            .unwrap()
            .id
    });
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        series: None,
        date: date!(2026 - 05 - 10),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(a, SignedAmount::dr(Paise::new(10_000))),
            line(c, SignedAmount::cr(Paise::new(10_000))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn cash(b: &Books) -> LedgerId {
    b.masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ReservedLedger::Cash))
        .unwrap()
        .id
}

#[test]
fn two_vouchers_posted_with_id_0_are_both_saved_under_distinct_ids() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    api.execute(Command::CreateLedger(creditor("Supplier")))
        .unwrap();
    let b = books(&api);
    let supplier = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Supplier")
        .unwrap()
        .id;
    let first = match api
        .execute(Command::PostVoucher(journal(&b, None, cash(&b), supplier)))
        .unwrap()
    {
        Outcome::Value(r) => r.posted.unwrap().id,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let b = books(&api);
    let second = match api
        .execute(Command::PostVoucher(journal(&b, None, cash(&b), supplier)))
        .unwrap()
    {
        Outcome::Value(r) => r.posted.unwrap().id,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    // derived: an empty company has no vouchers, so the first gets 1 and the second 2.
    assert_eq!(first, VoucherId(1));
    assert_eq!(second, VoucherId(2));
    let b = books(&api);
    assert_eq!(
        b.vouchers.keys().copied().collect::<Vec<_>>(),
        vec![VoucherId(1), VoucherId(2)]
    );
}

#[test]
fn a_voucher_posted_with_a_named_id_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    api.execute(Command::CreateLedger(creditor("Supplier")))
        .unwrap();
    let b = books(&api);
    let supplier = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Supplier")
        .unwrap()
        .id;
    let mut v = journal(&b, None, cash(&b), supplier);
    v.id = VoucherId(40);
    let posted = match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(r) => r.posted.unwrap().id,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(posted, VoucherId(40));
}

#[test]
fn a_voucher_posted_after_the_highest_one_was_deleted_is_saved_and_survives_a_reopen() {
    // derived: `next_id` gives one more than the largest id in use; once voucher 2 is deleted the
    // largest in use is 1, so the next post is saved as 2 (the same rule `Create*` commands use for
    // masters). The store must accept that id again and keep it after the file is reopened.
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    api.execute(Command::CreateLedger(creditor("Supplier")))
        .unwrap();
    let b = books(&api);
    let supplier = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Supplier")
        .unwrap()
        .id;
    for _ in 0..2 {
        let b = books(&api);
        match api
            .execute(Command::PostVoucher(journal(&b, None, cash(&b), supplier)))
            .unwrap()
        {
            Outcome::Value(_) => {}
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
    match api.execute(Command::DeleteVoucher(VoucherId(2))).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let b = books(&api);
    let mut again = journal(&b, None, cash(&b), supplier);
    again.narration = "after the delete".to_owned().into();
    let id = match api.execute(Command::PostVoucher(again)).unwrap() {
        Outcome::Value(r) => r.posted.unwrap().id,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(id, VoucherId(2));
    drop(api);
    let api = Api::open(&dir.path().join("c.ledgerly")).unwrap();
    let b = books(&api);
    assert_eq!(
        b.vouchers.keys().copied().collect::<Vec<_>>(),
        vec![VoucherId(1), VoucherId(2)]
    );
    assert_eq!(
        b.vouchers.get(&VoucherId(2)).unwrap().narration.as_ref(),
        "after the delete"
    );
}
