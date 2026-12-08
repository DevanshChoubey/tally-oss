//! Round s60: the postings of a loaded company are in the order `Books` documents whatever the
//! number of vouchers, and a voucher whose postings cannot be made is named as before.
//!
//! Provenance: derived. `ledgerly_model::Books` says `postings` are sorted by `(date, voucher)`;
//! `load.rs` says the lines of one voucher keep their line order, a cancelled voucher has no
//! postings, and the first voucher in id order whose postings cannot be made is the one named.
//! The expected list is worked out in the test from those rules (the vouchers in id order, each
//! line in turn, then a stable sort by date and voucher), not from the code under test.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers outside #[test] fns unwrap fixture values"
)]

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_core::{
    Clock, CompanyId, Date, LedgerId, Month, OffsetDateTime, Paise, SignedAmount, StateCode,
    UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, Company, EntityKind, Features, LedgerLine, NegativeStockPolicy, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store, StoreError};

fn date(y: i32, m: Month, d: u8) -> Date {
    Date::from_calendar_date(y, m, d).unwrap()
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(7),
        name: "Example Traders".to_owned(),
        mailing_name: None,
        address: Address {
            lines: Vec::new(),
            pincode: None,
            state: None,
            country: String::new(),
        },
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date(2026, Month::April, 1),
        books_begin: date(2026, Month::April, 1),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn new_store(dir: &Path) -> SqliteStore {
    let path = dir.join("books.ledgerly");
    SqliteStore::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

fn line(ledger: u64, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger: LedgerId(ledger),
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn voucher(id: u64, on: Date, status: VoucherStatus, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1 + id % 3),
        number: Some(format!("V{id}").into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// Voucher `id`: its date runs against its id (later ids on earlier days, many on one day), it
/// has one to four lines on different ledgers, and every seventh is cancelled, every eleventh
/// optional and every thirteenth post-dated.
fn fixture(id: u64) -> Voucher {
    // 1 April 2026 is day 91 of the year; the days run to 31 May.
    let offset = u16::try_from((5_000 - id) * 7_919 % 61).unwrap();
    let day = Date::from_ordinal_date(2026, 91 + offset).unwrap();
    let status = if id.is_multiple_of(7) {
        VoucherStatus::Cancelled
    } else if id.is_multiple_of(11) {
        VoucherStatus::Optional
    } else if id.is_multiple_of(13) {
        VoucherStatus::PostDated
    } else {
        VoucherStatus::Regular
    };
    let paise = i64::try_from(id).unwrap() * 100 + 1;
    let lines = (0..=id % 4)
        .map(|n| {
            let amount = if n % 2 == 0 {
                SignedAmount::dr(Paise::new(paise + i64::try_from(n).unwrap()))
            } else {
                SignedAmount::cr(Paise::new(paise))
            };
            line(100 + (id + n) % 9, amount)
        })
        .collect();
    voucher(id, day, status, lines)
}

/// What a posting is, as a tuple the test can compare.
type Row = (u64, Date, u64, SignedAmount, VoucherStatus, u64);

#[test]
fn postings_of_thousands_of_vouchers_follow_date_then_voucher_then_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = new_store(dir.path());
    // More vouchers than a load page (2,000 records) and many parts of 512 postings.
    let vouchers: Vec<Voucher> = (1..=4_321).map(fixture).collect();
    // Committed in an order that is neither id nor date order.
    let mut events: Vec<Event> = vouchers
        .iter()
        .rev()
        .cloned()
        .map(Event::VoucherPosted)
        .collect();
    events.rotate_left(1_234);
    store.commit(&events, &meta()).unwrap();

    // The rule, worked out here: vouchers in id order, each line in turn, none for a cancelled
    // voucher; then a stable sort by (date, voucher).
    let mut expected: Vec<Row> = Vec::new();
    for v in &vouchers {
        if v.status == VoucherStatus::Cancelled {
            continue;
        }
        for l in &v.ledger_lines {
            expected.push((v.id.0, v.date, l.ledger.0, l.amount, v.status, v.type_id.0));
        }
    }
    expected.sort_by_key(|r| (r.1, r.0));

    let books = store.load_books(None).unwrap();
    let got: Vec<Row> = books
        .postings
        .iter()
        .map(|p| {
            (
                p.voucher.0,
                p.date,
                p.ledger.0,
                p.amount,
                p.status,
                p.type_id.0,
            )
        })
        .collect();
    assert_eq!(got.len(), expected.len());
    assert!(got == expected, "postings out of the documented order");
}

#[test]
fn the_first_voucher_in_id_order_with_a_negative_line_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = new_store(dir.path());
    let bad = |id: u64, on: Date| {
        voucher(
            id,
            on,
            VoucherStatus::Regular,
            vec![
                line(10, SignedAmount::dr(Paise::new(-100))),
                line(20, SignedAmount::cr(Paise::new(100))),
            ],
        )
    };
    // Voucher 5 comes first by id, voucher 9 first by date.
    store
        .commit(
            &[
                Event::VoucherPosted(bad(9, date(2026, Month::April, 2))),
                Event::VoucherPosted(bad(5, date(2026, Month::May, 20))),
            ],
            &meta(),
        )
        .unwrap();
    let loaded = store.load_books(None);
    assert!(
        matches!(&loaded, Err(StoreError::Encoding(m))
            if m.contains("negative amount") && m.contains("VoucherId(5)")),
        "{loaded:?}"
    );
}
