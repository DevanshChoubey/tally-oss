//! Round s31: the trail kept beside the books names the same records as reading the whole log.
//!
//! Provenance: derived. The reference is worked out in the test by reading every record of the
//! log and keeping those whose event names the voucher (`VoucherPosted`, `VoucherAltered` before
//! or after, `VoucherCancelled`, `VoucherDeleted`), and, for a ledger, the name in its last
//! `MasterDeleted` record: the definitions in `ledgerly_store::Event`'s doc comments. Nothing is
//! taken from the code under test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code: rule B2 lets tests unwrap"
)]

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_core::{
    Clock, CompanyId, Date, EventSeq, GroupId, LedgerId, Month, OffsetDateTime, Paise,
    SignedAmount, StateCode, UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, Company, EntityKind, Features, Ledger, LedgerLine, MasterSnapshot,
    NegativeStockPolicy, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::commit::read_events;
use ledgerly_store::load::open_books;
use ledgerly_store::trail::Trail;
use ledgerly_store::{Actor, AuditMeta, AuditRecord, Event, SqliteStore, Store};
use proptest::prelude::*;

fn date(d: u8) -> Date {
    Date::from_calendar_date(2026, Month::May, d).unwrap()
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
            state: Some(StateCode::new(29).unwrap()),
            country: String::new(),
        },
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
        books_begin: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn new_store(dir: &Path) -> SqliteStore {
    SqliteStore::create(
        &dir.join("books.ledgerly"),
        &company(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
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

fn voucher(id: u64, day: u8, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1),
        number: Some(format!("V{id}").into()),
        series: None,
        date: date(day),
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
            line(10, SignedAmount::dr(Paise::new(paise))),
            line(20, SignedAmount::cr(Paise::new(paise))),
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

fn ledger(id: u64, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GroupId(1)),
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

/// One change to the books, chosen at random; ids that do not fit the books are skipped.
#[derive(Debug, Clone)]
enum Step {
    Post(u8, i64),
    Alter(u8, i64),
    Cancel(u8),
    Delete(u8),
    /// Creates ledger 100 + n under a new name, or deletes it when it exists.
    Ledger(u8, u16),
    Setting(u16),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (0_u8..30, 1_i64..1_000).prop_map(|(d, p)| Step::Post(d, p)),
        3 => (0_u8..30, 1_i64..1_000).prop_map(|(i, p)| Step::Alter(i, p)),
        1 => (0_u8..30).prop_map(Step::Cancel),
        1 => (0_u8..30).prop_map(Step::Delete),
        2 => (0_u8..4, any::<u16>()).prop_map(|(n, s)| Step::Ledger(n, s)),
        1 => any::<u16>().prop_map(Step::Setting),
    ]
}

fn mentions(event: &Event, id: VoucherId) -> bool {
    if let Event::VoucherAltered { before, after } = event {
        return before.id == id || after.id == id;
    }
    matches!(
        event,
        Event::VoucherPosted(v)
            | Event::VoucherCancelled { before: v }
            | Event::VoucherDeleted { before: v } if v.id == id
    )
}

fn last_deleted_name(records: &[AuditRecord], id: LedgerId) -> Option<String> {
    records.iter().rev().find_map(|r| {
        if let Event::MasterDeleted(MasterSnapshot::Ledger(l)) = &r.event
            && l.id == id
        {
            Some(l.name.clone())
        } else {
            None
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn the_trail_names_the_records_reading_the_whole_log_names(
        steps in prop::collection::vec(step(), 1..60),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = new_store(dir.path());
        let mut kept = open_books(&store).unwrap().trail;
        let mut vouchers: BTreeMap<u64, Voucher> = BTreeMap::new();
        let mut ledgers: BTreeMap<u64, Ledger> = BTreeMap::new();
        let mut next_id = 1_u64;
        for step in steps {
            let events = match step {
                Step::Post(day, paise) => {
                    let v = voucher(next_id, day % 28 + 1, paise);
                    next_id += 1;
                    vouchers.insert(v.id.0, v.clone());
                    vec![Event::VoucherPosted(v)]
                }
                Step::Alter(i, paise) => {
                    let Some(before) = vouchers.values().nth(usize::from(i)).cloned() else {
                        continue;
                    };
                    let mut after = before.clone();
                    after.ledger_lines = voucher(before.id.0, 1, paise).ledger_lines;
                    vouchers.insert(after.id.0, after.clone());
                    vec![Event::VoucherAltered { before, after }]
                }
                Step::Cancel(i) => {
                    let Some(before) = vouchers.values().nth(usize::from(i)).cloned() else {
                        continue;
                    };
                    if before.status == VoucherStatus::Cancelled {
                        continue;
                    }
                    let mut after = before.clone();
                    after.status = VoucherStatus::Cancelled;
                    after.ledger_lines = Vec::new();
                    vouchers.insert(after.id.0, after);
                    vec![Event::VoucherCancelled { before }]
                }
                Step::Delete(i) => {
                    let Some(before) = vouchers.values().nth(usize::from(i)).cloned() else {
                        continue;
                    };
                    vouchers.remove(&before.id.0);
                    vec![Event::VoucherDeleted { before }]
                }
                Step::Ledger(n, salt) => {
                    let id = 100 + u64::from(n);
                    if let Some(l) = ledgers.remove(&id) {
                        vec![Event::MasterDeleted(MasterSnapshot::Ledger(l))]
                    } else {
                        let l = ledger(id, &format!("Ledger {id} {salt}"));
                        ledgers.insert(id, l.clone());
                        vec![Event::MasterCreated(MasterSnapshot::Ledger(l))]
                    }
                }
                Step::Setting(n) => vec![Event::SettingChanged {
                    key: "s31.test".to_owned(),
                    before: String::new(),
                    after: n.to_string(),
                }],
            };
            let receipt = store.commit(&events, &meta()).unwrap();
            for (seq, event) in receipt.seqs.iter().zip(&events) {
                kept.note(*seq, event);
            }
        }
        let records = read_events(&store, EventSeq(1), 1_000_000).unwrap();
        let opened = open_books(&store).unwrap();
        prop_assert_eq!(&opened.trail, &kept, "kept at every commit, as read at open");
        prop_assert_eq!(&Trail::of_records(&records), &kept);
        for id in 0..next_id + 2 {
            let id = VoucherId(id);
            let expected: Vec<EventSeq> = records
                .iter()
                .filter(|r| mentions(&r.event, id))
                .map(|r| r.seq)
                .collect();
            prop_assert_eq!(kept.of(id).collect::<Vec<_>>(), expected);
        }
        for id in 100..106 {
            let id = LedgerId(id);
            prop_assert_eq!(
                kept.deleted_ledger(id).map(str::to_owned),
                last_deleted_name(&records, id)
            );
        }
    }
}
