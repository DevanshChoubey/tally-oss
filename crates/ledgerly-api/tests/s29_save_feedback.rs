//! Round s29 (UX review F-08, F-10, F-23): the save check of a draft voucher and what the notice
//! after a save says.
//!
//! Provenance: every expected value is `derived` from the amounts written in each test (a payment
//! of Rs 1,000 debits Rent and credits Cash: `100_000` paise each side) and from the rules the
//! module notes cite: an empty or unbalanced voucher is refused (spec section 5, invariant 1), a
//! date on or before the lock is refused (invariant 8), a cancelled voucher keeps its number and
//! has amount zero ("the voucher number gets retained", help.tallysolutions.com day book page,
//! read 2026-12-01; spec section 5). The number a save gave is compared with the number the
//! engine reported when it posted, not with a figure copied from a run.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ledgerly_api::{Api, ApiError, Command, CommandResult, SaveVerdict, VoucherAction};
use ledgerly_core::{
    Clock, CompanyId, Date, DrCr, EventSeq, GroupId, LedgerId, Outcome, Paise, SignedAmount,
    StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::{SqliteStore, Store};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(2);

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

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

/// The id of a reserved group, from the seed the company is created with.
fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn payment_type() -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: GroupId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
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

/// A payment of `rupees`: Dr Rent, Cr Cash. The number is left for the engine to allocate.
fn payment(id: u64, on: Date, rupees: i64) -> Voucher {
    let paise = Paise::new(rupees * 100);
    Voucher {
        id: VoucherId(id),
        type_id: payment_type(),
        number: None,
        series: None,
        date: on,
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
            line(RENT, SignedAmount::dr(paise)),
            line(CASH, SignedAmount::cr(paise)),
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

/// A company file with the Cash and Rent ledgers.
fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    let cash = ledger(CASH, "Cash", reserved(ReservedGroup::CashInHand));
    let rent = ledger(RENT, "Rent", reserved(ReservedGroup::IndirectExpenses));
    value(api.execute(Command::CreateLedger(cash)));
    value(api.execute(Command::CreateLedger(rent)));
    (dir, path, api)
}

fn value(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => {
            panic!("expected a committed value, got {other:?}")
        }
    }
}

/// The number of audit records in the file at `path`, read through a second connection.
fn event_count(path: &Path) -> usize {
    let store = SqliteStore::open(path).unwrap();
    store.events(EventSeq(1), usize::MAX).unwrap().len()
}

fn refused(verdict: &SaveVerdict) -> &str {
    match verdict {
        SaveVerdict::Refused(reason) => reason,
        other @ (SaveVerdict::Saveable | SaveVerdict::Unsupported(_)) => {
            panic!("expected a refusal, got {other:?}")
        }
    }
}

#[test]
fn an_empty_payment_cannot_be_saved_and_totals_nothing() {
    let (_dir, _path, api) = setup();
    let mut v = payment(0, date!(2026 - 05 - 01), 1_000);
    v.ledger_lines.clear();
    let check = api.save_check(&v).unwrap();
    assert_eq!(check.totals.debit, Paise::ZERO);
    assert_eq!(check.totals.credit, Paise::ZERO);
    assert_eq!(check.totals.difference, None);
    assert_ne!(refused(&check.verdict), "");
}

#[test]
fn an_unbalanced_voucher_gives_its_totals_and_difference_and_is_refused() {
    let (_dir, _path, api) = setup();
    let mut v = payment(0, date!(2026 - 05 - 01), 1_000);
    // Dr Rent 1,000 and Cr Cash 400: the debit side has 600 more.
    v.ledger_lines[1].amount = SignedAmount::cr(Paise::new(40_000));
    let check = api.save_check(&v).unwrap();
    assert_eq!(check.totals.debit, Paise::new(100_000));
    assert_eq!(check.totals.credit, Paise::new(40_000));
    assert_eq!(
        check.totals.difference,
        Some(SignedAmount {
            amount: Paise::new(60_000),
            side: DrCr::Dr
        })
    );
    refused(&check.verdict);
}

#[test]
fn a_balanced_payment_can_be_saved_and_the_check_writes_nothing() {
    let (_dir, path, api) = setup();
    let before = event_count(&path);
    let check = api
        .save_check(&payment(0, date!(2026 - 05 - 01), 1_000))
        .unwrap();
    assert_eq!(check.verdict, SaveVerdict::Saveable);
    assert_eq!(check.totals.debit, Paise::new(100_000));
    assert_eq!(check.totals.credit, Paise::new(100_000));
    assert_eq!(check.totals.difference, None);
    assert_eq!(event_count(&path), before);
}

#[test]
fn a_voucher_in_the_locked_period_is_refused_as_saving_it_would_be() {
    let (_dir, _path, mut api) = setup();
    value(api.execute(Command::LockPeriod(date!(2026 - 06 - 30))));
    let v = payment(0, date!(2026 - 05 - 01), 1_000);
    let check = api.save_check(&v).unwrap();
    let reason = refused(&check.verdict).to_owned();
    // The save itself is refused for the same voucher.
    let saved = api.execute(Command::PostVoucher(v));
    match saved {
        Err(e) => assert_eq!(reason, e.to_string()),
        other => panic!("expected the post to be refused, got {other:?}"),
    }
}

#[test]
fn the_notice_gives_the_type_the_number_and_the_day_book_amount() {
    let (_dir, _path, mut api) = setup();
    let posted = value(api.execute(Command::PostVoucher(payment(
        0,
        date!(2026 - 05 - 01),
        1_000,
    ))))
    .posted
    .unwrap();
    let saved = api.saved_voucher(posted.id).unwrap().value().unwrap();
    assert_eq!(saved.type_name, "Payment");
    assert_eq!(saved.number.as_deref(), posted.number.as_deref());
    assert!(saved.number.is_some());
    assert_eq!(saved.amount, Outcome::Value(Paise::new(100_000)));
    assert_eq!(saved.cancel, VoucherAction::Allowed);
    assert_eq!(saved.delete, VoucherAction::Allowed);
}

#[test]
fn a_cancelled_voucher_keeps_its_number_has_no_amount_and_cannot_be_cancelled_again() {
    let (_dir, _path, mut api) = setup();
    let posted = value(api.execute(Command::PostVoucher(payment(
        0,
        date!(2026 - 05 - 01),
        1_000,
    ))))
    .posted
    .unwrap();
    value(api.execute(Command::CancelVoucher(posted.id)));
    let saved = api.saved_voucher(posted.id).unwrap().value().unwrap();
    assert_eq!(saved.number.as_deref(), posted.number.as_deref());
    assert_eq!(saved.amount, Outcome::Value(Paise::ZERO));
    assert!(matches!(saved.cancel, VoucherAction::Refused(_)));
}

#[test]
fn an_altered_voucher_is_checked_as_an_alteration() {
    let (_dir, _path, mut api) = setup();
    let posted = value(api.execute(Command::PostVoucher(payment(
        0,
        date!(2026 - 05 - 01),
        1_000,
    ))))
    .posted
    .unwrap();
    // The stored voucher as it is: altering it to itself is taken (a post of its id is not).
    let check = api.save_check(&posted).unwrap();
    assert_eq!(check.verdict, SaveVerdict::Saveable);
}

#[test]
fn the_notice_of_an_unknown_voucher_is_an_error() {
    let (_dir, _path, api) = setup();
    assert!(matches!(
        api.saved_voucher(VoucherId(999)),
        Err(ApiError::Engine(_))
    ));
}
