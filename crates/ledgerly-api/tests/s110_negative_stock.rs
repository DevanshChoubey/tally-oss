//! Round s110: a voucher that takes stock below zero is asked about, refused or let through as
//! the company chose, whichever way it is saved.
//!
//! Sources: the sales configuration page (<https://help.tallysolutions.com/f12-configurations-in-txns/>,
//! read 2026-12-21: with too little stock "a warning message of negative stock with quantity
//! details appears", and the user can "proceed with the sales entry"); the stock items page
//! (<https://help.tallysolutions.com/stock-items-faq/>, read 2026-12-21: a sale from a godown
//! "where no stock items exist" shows a "negative balance" there). Every quantity is `derived` by
//! hand next to it. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, ApiError, Command, SaveVerdict, StockBelowZero};
use ledgerly_core::{
    Date, Decimal, EventSeq, GodownId, Outcome, Paise, Qty, Rate, UserId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Godown, GodownAllocation, InventoryLine, LineRefs, NegativeStockPolicy,
    Voucher, VoucherMode,
};
use ledgerly_store::{Actor, SqliteStore, Store};
use s23_fixture::{ITEM, KA_BUYER, MAIN, SUPPLIER, UNIT, company_file, invoice, ok};
use time::macros::date;

const STORE_ROOM: GodownId = GodownId(2);

fn d(n: i64) -> Decimal {
    Decimal::from(n)
}

/// A stock-only voucher `id` of `base` moving `qty` Widgets at 100.00 in `godown`.
fn stock(id: u64, base: BaseVoucherKind, on: Date, qty: i64, godown: GodownId) -> Voucher {
    let party = if base == BaseVoucherKind::DeliveryNote {
        Some(KA_BUYER)
    } else {
        (base == BaseVoucherKind::ReceiptNote).then_some(SUPPLIER)
    };
    let mut v = invoice(base, VoucherMode::ItemInvoice, KA_BUYER, None, Vec::new());
    v.id = VoucherId(id);
    v.party = party;
    v.number = Some(format!("N/{id}").into());
    v.date = on;
    v.inventory_lines = vec![InventoryLine {
        refs: LineRefs::default(),
        item: ITEM,
        qty: Qty(d(qty)),
        unit: UNIT,
        rate: Rate(d(100)),
        discount_percent: None,
        amount: Paise::new(qty * 10_000),
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch: None,
            qty: Qty(d(qty)),
            amount: Paise::new(qty * 10_000),
        }],
    }]
    .into();
    v
}

fn delivery(id: u64, on: Date, qty: i64) -> Voucher {
    stock(id, BaseVoucherKind::DeliveryNote, on, qty, MAIN)
}

/// A company with 120 Widgets received in Main Location on 1 May (voucher 1).
fn stocked() -> (tempfile::TempDir, PathBuf, Api) {
    let (dir, mut api) = company_file();
    let path = dir.path().join("company.ledgerly");
    let on = date!(2026 - 05 - 01);
    ok(api.execute(Command::PostVoucher(stock(
        1,
        BaseVoucherKind::ReceiptNote,
        on,
        120,
        MAIN,
    ))));
    (dir, path, api)
}

fn refusing() -> (tempfile::TempDir, PathBuf, Api) {
    let (dir, path, mut api) = stocked();
    api.set_stock_policy(NegativeStockPolicy::Block).unwrap();
    (dir, path, api)
}

fn count(api: &Api) -> usize {
    ok(api.books()).vouchers.len()
}

fn last_reason(path: &Path) -> Option<String> {
    let store = SqliteStore::open(path).unwrap();
    let events = store.events(EventSeq(1), usize::MAX).unwrap();
    events.last().unwrap().meta.reason.clone()
}

fn short(on: Date, before: i64, after: i64) -> StockBelowZero {
    StockBelowZero {
        item: "Widget".to_owned(),
        unit: "pcs".to_owned(),
        godown: None,
        batch: None,
        date: on,
        before: d(before),
        after: d(after),
    }
}

/// What a refused change says is short.
fn refused<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> Vec<StockBelowZero> {
    match out {
        Err(ApiError::StockBelowZero(r)) if r.refused => r.short,
        other => panic!("expected a refusal for stock, got {other:?}"),
    }
}

#[test]
fn a_company_that_never_chose_asks_and_a_yes_is_in_the_audit_record() {
    let (_dir, path, mut api) = stocked();
    // The record says Block, which the app wrote and nobody chose: it is read as ask.
    assert_eq!(
        ok(api.books()).company.negative_stock,
        NegativeStockPolicy::Block
    );
    assert_eq!(api.stock_policy().unwrap(), NegativeStockPolicy::Warn);
    // derived: 120 held, 500 delivered on 1 June: 120 - 500 = -380.
    let on = date!(2026 - 06 - 01);
    let v = delivery(2, on, 500);
    assert_eq!(api.save_check(&v).unwrap().verdict, SaveVerdict::Saveable);
    let post = |api: &mut Api| api.execute(Command::PostVoucher(v.clone()));
    let held = api.with_stock_asked(None, post).unwrap_err();
    assert!(matches!(&held, ApiError::StockBelowZero(r) if !r.refused));
    assert_eq!(count(&api), 1);
    let seen = api.take_stock_question().unwrap();
    assert_eq!(seen, vec![short(on, 120, -380)]);
    // A yes to other quantities is not a yes to these.
    let other = vec![short(on, 120, -1)];
    assert!(api.with_stock_asked(Some(other), post).is_err());
    ok(api.with_stock_asked(Some(seen), post));
    assert_eq!(count(&api), 2);
    let reason = last_reason(&path).unwrap();
    assert!(
        reason.contains("Widget would be 380 pcs below zero on 2026-06-01: 120 pcs there"),
        "{reason}"
    );
}

#[test]
fn where_nobody_can_be_asked_it_goes_in_and_the_audit_record_says_so() {
    let (_dir, path, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(delivery(
        2,
        date!(2026 - 06 - 01),
        120,
    ))));
    // derived: 120 - 120 = 0, which is not below zero.
    assert_eq!(last_reason(&path), None);
    ok(api.execute(Command::PostVoucher(delivery(3, date!(2026 - 06 - 02), 1))));
    // derived: 0 - 1 = -1.
    let reason = last_reason(&path).unwrap();
    assert!(
        reason.contains("1 pcs below zero on 2026-06-02"),
        "{reason}"
    );
}

#[test]
fn a_company_that_refuses_writes_nothing_and_says_where_to_change_it() {
    let (_dir, _path, mut api) = refusing();
    let v = delivery(2, date!(2026 - 06 - 01), 500);
    let SaveVerdict::Refused(why) = api.save_check(&v).unwrap().verdict else {
        panic!("expected a refusal")
    };
    for part in [
        "Widget",
        "380 pcs",
        "Company details",
        "ledgerly stock policy",
    ] {
        assert!(why.contains(part), "{part} is not in: {why}");
    }
    let found = refused(api.execute(Command::PostVoucher(v)));
    assert_eq!(found, vec![short(date!(2026 - 06 - 01), 120, -380)]);
    assert_eq!(count(&api), 1);
    assert_eq!(api.take_stock_question(), None);
}

#[test]
fn a_company_that_allows_is_told_nothing() {
    let (_dir, path, mut api) = stocked();
    api.set_stock_policy(NegativeStockPolicy::Allow).unwrap();
    let v = delivery(2, date!(2026 - 06 - 01), 500);
    ok(api.with_stock_asked(None, |api| api.execute(Command::PostVoucher(v))));
    assert_eq!(last_reason(&path), None);
}

#[test]
fn a_back_dated_entry_counts_for_what_it_leaves_later() {
    let (_dir, _path, mut api) = refusing();
    ok(api.execute(Command::PostVoucher(delivery(
        2,
        date!(2026 - 07 - 01),
        100,
    ))));
    // derived: 1 June: 120 - 30 = 90. 1 July: 90 - 100 = -10, where 120 - 100 = 20 were left.
    let found = refused(api.execute(Command::PostVoucher(delivery(3, date!(2026 - 06 - 01), 30))));
    assert_eq!(found, vec![short(date!(2026 - 07 - 01), 20, -10)]);
    // derived: 120 - 20 - 100 = 0.
    ok(api.execute(Command::PostVoucher(delivery(3, date!(2026 - 06 - 01), 20))));
}

#[test]
fn altering_and_cancelling_are_checked_too() {
    let (_dir, _path, mut api) = refusing();
    let june = date!(2026 - 06 - 01);
    ok(api.execute(Command::PostVoucher(delivery(2, june, 100))));
    // derived: the delivery raised to 130: 120 - 130 = -10, where 20 were left.
    let found = refused(api.execute(Command::AlterVoucher(delivery(2, june, 130))));
    assert_eq!(found, vec![short(june, 20, -10)]);
    // derived: the receipt lowered to 90: 90 - 100 = -10 from 1 June.
    let receipt = stock(
        1,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 05 - 01),
        90,
        MAIN,
    );
    let found = refused(api.execute(Command::AlterVoucher(receipt)));
    assert_eq!(found, vec![short(june, 20, -10)]);
    // derived: with the receipt gone nothing came in: 0 - 100 = -100.
    let found = refused(api.execute(Command::CancelVoucher(VoucherId(1))));
    assert_eq!(found, vec![short(june, 20, -100)]);
}

#[test]
fn an_old_shortage_does_not_stop_a_change_that_makes_it_no_worse() {
    let (_dir, _path, mut api) = stocked();
    let june = date!(2026 - 06 - 01);
    // derived: 120 - 130 = -10, let through.
    ok(api.execute(Command::PostVoucher(delivery(2, june, 130))));
    api.set_stock_policy(NegativeStockPolicy::Block).unwrap();
    let mut v = delivery(2, june, 130);
    v.narration = "Sent by road".into();
    ok(api.execute(Command::AlterVoucher(v)));
    // derived: 125 leaves -5, which is better than -10.
    ok(api.execute(Command::AlterVoucher(delivery(2, june, 125))));
    // derived: 140 leaves -20, which is worse than -5.
    let found = refused(api.execute(Command::AlterVoucher(delivery(2, june, 140))));
    assert_eq!(found, vec![short(june, -5, -20)]);
}

#[test]
fn a_godown_that_holds_too_little_counts() {
    let (_dir, _path, mut api) = refusing();
    ok(api.execute(Command::CreateGodown(Godown {
        id: STORE_ROOM,
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    // derived: 120 in Main Location and none in the Store Room: 10 from there leave -10, while the
    // item as a whole has 110.
    let june = date!(2026 - 06 - 01);
    let v = stock(2, BaseVoucherKind::DeliveryNote, june, 10, STORE_ROOM);
    let found = refused(api.execute(Command::PostVoucher(v)));
    let place = StockBelowZero {
        godown: Some("Store Room".to_owned()),
        ..short(june, 0, -10)
    };
    assert_eq!(found, vec![place]);
}

#[test]
fn a_physical_count_is_what_later_issues_are_taken_from() {
    let (_dir, _path, mut api) = refusing();
    let counted = stock(
        2,
        BaseVoucherKind::PhysicalStock,
        date!(2026 - 06 - 01),
        100,
        MAIN,
    );
    ok(api.execute(Command::PostVoucher(counted)));
    // derived: the count leaves 100 of 120; 100 - 110 = -10.
    let july = date!(2026 - 07 - 01);
    let found = refused(api.execute(Command::PostVoucher(delivery(3, july, 110))));
    assert_eq!(found, vec![short(july, 100, -10)]);
}

#[test]
fn an_import_is_never_held_back() {
    let (_dir, path, mut api) = refusing();
    api.set_actor(Actor::Import {
        job: "old books".to_owned(),
        on_behalf_of: UserId(1),
    });
    ok(api.execute(Command::PostVoucher(delivery(
        2,
        date!(2026 - 06 - 01),
        500,
    ))));
    let reason = last_reason(&path).unwrap();
    assert!(
        reason.contains("Imported without a question") && reason.contains("380 pcs"),
        "{reason}"
    );
}

#[test]
fn a_proposal_that_is_only_checked_says_what_falls_short() {
    let (_dir, _path, mut api) = stocked();
    let v = delivery(2, date!(2026 - 06 - 01), 500);
    let check = ok(api.check_voucher(v.clone()));
    assert_eq!(check.warnings.len(), 1);
    assert!(
        check.warnings[0].contains("380 pcs"),
        "{:?}",
        check.warnings
    );
    api.set_stock_policy(NegativeStockPolicy::Block).unwrap();
    let why = api.check_voucher(v).unwrap_err().to_string();
    assert!(why.contains("380 pcs"), "{why}");
    assert_eq!(count(&api), 1);
}
