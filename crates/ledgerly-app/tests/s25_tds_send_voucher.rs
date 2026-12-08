//! S25: the order in which a voucher save runs its commands (`shell::submit::send_voucher`).
//!
//! The save first works out TDS and TCS on the voucher (`Api::apply_tax_at_source`), then runs the
//! commands the screen sends before the voucher (the item invoice's new batches), then posts the
//! voucher. It stops at the first step that is not booked, so a refusal leaves the company file as
//! it was. These tests check behaviour, not amounts: no expected value here is a computed figure.
//!
//! Seen failing (round s25), each by breaking `send_voucher` one way, watching the test fail and
//! restoring it:
//! - V2 an Unsupported command no longer stops the run (`return` dropped from its arm):
//!   `a_before_command_that_is_not_booked_stops_the_voucher`.
//! - V3 the commands before the voucher run ahead of `apply_tax_at_source`:
//!   `a_tax_refusal_on_an_item_invoice_creates_no_batches`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use ledgerly_api::{Api, Books, Command};
use ledgerly_app::shell::submit::{CommandReply, send_voucher};
use ledgerly_app::worker::{ApiWorker, Poll, Ticket};
use ledgerly_core::{
    BatchId, Clock, Decimal, LedgerId, Outcome, Paise, Qty, Rate, SignedAmount, StockItemId,
    UnitId, VoucherId,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::{
    BaseVoucherKind, Batch, GodownAllocation, InventoryLine, LedgerLine, StockItem, Unit, UnitKind,
    ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_sample::tds::{CONTRACT_CHARGES, CONTRACTOR};
use time::OffsetDateTime;
use time::macros::date;

fn company(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::tds::create_tds(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn wait<T: Send + 'static>(mut ticket: Ticket<T>) -> T {
    for _ in 0..2000 {
        if let Poll::Ready(v) = ticket.poll() {
            return v;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the worker did not answer")
}

fn books_of(worker: &ApiWorker) -> Books {
    wait(worker.run(|api| api.books().unwrap().value().unwrap().clone()))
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

/// A journal of Rs 20,000: Dr Contract charges, Cr the contractor. Saved alone it is booked with
/// its TDS (`s25_tds_entry_save`).
fn contract_journal(books: &Books) -> Voucher {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        series: None,
        date: date!(2026 - 11 - 21),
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
            line(CONTRACT_CHARGES, SignedAmount::dr(Paise::new(2_000_000))),
            line(CONTRACTOR, SignedAmount::cr(Paise::new(2_000_000))),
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

#[test]
fn a_before_command_that_is_not_booked_stops_the_voucher() {
    let api = company("s25_send_voucher_stop");
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let vouchers_before = books.vouchers.len();
    // Moving a reserved group's gross-profit flag is a case the engine does not handle: it answers
    // Unsupported (masters_accounts::alter_group).
    let mut reserved = books
        .masters
        .groups
        .values()
        .find(|g| g.reserved.is_some() && g.nature.is_some())
        .unwrap()
        .clone();
    reserved.affects_gross_profit = !reserved.affects_gross_profit;
    let reply = wait(send_voucher(
        &worker,
        vec![Command::AlterGroup(reserved)],
        contract_journal(&books),
    ));
    assert!(
        matches!(reply, CommandReply::Unsupported(_)),
        "the save must answer the refused command: {reply:?}"
    );
    assert_eq!(
        books_of(&worker).vouchers.len(),
        vouchers_before,
        "the voucher after a command that is not booked must not be posted"
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one save, from creating the batched item to reading the batches back"
)]
fn a_tax_refusal_on_an_item_invoice_creates_no_batches() {
    let mut api = company("s25_send_voucher_batches");
    let unit = match api
        .execute(Command::CreateUnit(Unit {
            id: UnitId(0),
            symbol: "nos".to_owned(),
            formal_name: "Numbers".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: None,
            tally: None,
        }))
        .unwrap()
    {
        Outcome::Value(_) => {
            let books = api.books().unwrap().value().unwrap().clone();
            *books.masters.units.keys().next_back().unwrap()
        }
        Outcome::Unsupported(u) => panic!("unit unsupported: {u:?}"),
    };
    let item = StockItem {
        id: StockItemId(0),
        name: "Steel beam".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit,
        alt_unit: None,
        hsn: None,
        gst_history: Vec::new(),
        valuation: ValuationMethod::AverageCost,
        batches_enabled: true,
        track_mfg_date: false,
        use_expiry_dates: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        ineligible_itc: None,
        reverse_charge: false,
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    };
    assert!(matches!(
        api.execute(Command::CreateStockItem(item)),
        Ok(Outcome::Value(_))
    ));
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let item = *books.masters.stock_items.keys().next_back().unwrap();
    assert!(books.masters.batches.is_empty());
    let new_batch = Batch {
        id: BatchId(0),
        item,
        name: "B-1".to_owned(),
        mfg: None,
        expiry: None,
    };
    // An item line on Contract charges, a ledger with a TDS nature of payment: the tax is not
    // worked out on item lines, so the save is refused.
    let mut voucher = contract_journal(&books);
    voucher.mode = VoucherMode::ItemInvoice;
    voucher.inventory_lines = vec![InventoryLine {
        item,
        qty: Qty(Decimal::from(2)),
        unit,
        rate: Rate(Decimal::from(10_000)),
        discount_percent: None,
        amount: Paise::new(2_000_000),
        ledger: Some(CONTRACT_CHARGES),
        godowns: vec![GodownAllocation {
            godown: MAIN_LOCATION,
            batch: Some(BatchId(1)),
            qty: Qty(Decimal::from(2)),
            amount: Paise::new(2_000_000),
        }],
        refs: ledgerly_model::LineRefs::default(),
    }]
    .into();
    let reply = wait(send_voucher(
        &worker,
        vec![Command::CreateBatch(new_batch)],
        voucher,
    ));
    assert!(
        matches!(reply, CommandReply::Unsupported(_)),
        "TDS on an item invoice is refused: {reply:?}"
    );
    assert!(
        books_of(&worker).masters.batches.is_empty(),
        "the refusal comes before the new batches, so none is created"
    );
}
