//! S23: refusals name the master the user knows, never an internal id in debug form.
//!
//! Provenance: `derived`. A s22 follow-up (design/PARITY-GAPS.md, "unknown ledger still prints an
//! internal name or id"): a line whose ledger was deleted names that ledger by the name it had,
//! taken from the deletion recorded in the company's audit log; a ledger id that never existed
//! has no name, and is said as an id in words, not as `LedgerId(999)`.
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
fn a_line_on_a_deleted_ledger_names_the_ledger_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    api.execute(Command::CreateLedger(creditor("Old Supplier")))
        .unwrap();
    let b = books(&api);
    let old = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Old Supplier")
        .unwrap()
        .id;
    api.execute(Command::DeleteLedger(old)).unwrap();
    let b = books(&api);
    let err = api
        .execute(Command::PostVoucher(journal(&b, None, cash(&b), old)))
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "ledger 'Old Supplier' was deleted; choose another ledger"
    );
}

#[test]
fn a_ledger_id_that_never_existed_is_said_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    let b = books(&api);
    let err = api
        .execute(Command::PostVoucher(journal(
            &b,
            None,
            cash(&b),
            LedgerId(999),
        )))
        .unwrap_err();
    assert_eq!(err.to_string(), "no ledger has id 999");
    let err = api
        .execute(Command::PostVoucher(journal(
            &b,
            Some(VoucherTypeId(777)),
            cash(&b),
            cash(&b),
        )))
        .unwrap_err();
    assert_eq!(err.to_string(), "no voucher type has id 777");
}
