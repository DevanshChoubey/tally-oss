//! Round s31: voucher numbers read from the index kept beside the books give exactly what reading
//! every voucher gives.
//!
//! Provenance: the expected outcome of every step is the outcome of the same step through
//! `post_voucher_with_lock` / `alter_voucher_with_lock`, which read every voucher (card E4's
//! numbering rules, tested by hand in `e3_vouchers` and `e4_numbering`). The index kept with
//! `forget` and `note` must equal one built afresh from the books after every step.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap and index (engineering rule B2)"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_engine::numbering::{NumberIndex, next_number, next_number_indexed};
use ledgerly_engine::vouchers::{
    alter_voucher_indexed, alter_voucher_with_lock, cancel_voucher_with_lock, cancelled_form,
    delete_voucher_with_lock, post_voucher_indexed, post_voucher_with_lock,
};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillWiseConfig, Books, Company, EntityKind, Features,
    Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod,
    RestartPeriod, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use ledgerly_store::Event;
use proptest::prelude::*;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(2);
const DEBTOR: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);

const T_PAYMENT: VoucherTypeId = VoucherTypeId(1);
const T_SALES: VoucherTypeId = VoucherTypeId(2);
const T_JOURNAL: VoucherTypeId = VoucherTypeId(3);
const T_RECEIPT: VoucherTypeId = VoucherTypeId(4);
const T_RETIRED: VoucherTypeId = VoucherTypeId(5);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn ledger(id: LedgerId, name: &str, bill_wise: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_string(),
        aliases: Vec::new(),
        group: Some(ledgerly_core::GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

fn vtype(
    id: VoucherTypeId,
    base: BaseVoucherKind,
    method: NumberingMethod,
    prefix: &str,
    width: u8,
    active: bool,
) -> VoucherType {
    VoucherType {
        id,
        name: format!("{base:?}"),
        base,
        abbreviation: String::new(),
        numbering: NumberingConfig {
            method,
            prevent_renumbering: false,
            prefix: prefix.to_string(),
            suffix: String::new(),
            width,
            restart: RestartPeriod::Never,
            series: Vec::new(),
            start: 1,
            prefill_zero: true,
        },
        active,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

fn empty_books(gst: bool) -> Books {
    let mut masters = Masters::default();
    for l in [
        ledger(CASH, "Cash", false),
        ledger(RENT, "Rent", false),
        ledger(DEBTOR, "Debtor A", true),
        ledger(SALES, "Sales", false),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    for t in [
        // Payment: automatic, prefix "PAY-", at least 3 digits, never restarts.
        vtype(
            T_PAYMENT,
            BaseVoucherKind::Payment,
            NumberingMethod::Automatic,
            "PAY-",
            3,
            true,
        ),
        // Sales: manual numbers (the user types the invoice number).
        vtype(
            T_SALES,
            BaseVoucherKind::Sales,
            NumberingMethod::Manual,
            "",
            0,
            true,
        ),
        vtype(
            T_JOURNAL,
            BaseVoucherKind::Journal,
            NumberingMethod::None,
            "",
            0,
            true,
        ),
        vtype(
            T_RECEIPT,
            BaseVoucherKind::Receipt,
            NumberingMethod::None,
            "",
            0,
            true,
        ),
        vtype(
            T_RETIRED,
            BaseVoucherKind::Journal,
            NumberingMethod::None,
            "",
            0,
            false,
        ),
    ] {
        masters.voucher_types.insert(t.id, t);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Test Traders".to_string(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                bill_wise: true,
                gst,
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

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn voucher(
    id: u64,
    type_id: VoucherTypeId,
    date: Date,
    number: Option<&str>,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: number.map(str::to_string).map(Into::into),
        series: None,
        date,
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

/// Payment: Dr rent, Cr cash, Rs `a`.
fn payment(id: u64, date: Date, number: Option<&str>, a: i64) -> Voucher {
    voucher(
        id,
        T_PAYMENT,
        date,
        number,
        vec![
            line(RENT, SignedAmount::dr(rs(a)), Vec::new()),
            line(CASH, SignedAmount::cr(rs(a)), Vec::new()),
        ],
    )
}

const T_MONTHLY: VoucherTypeId = VoucherTypeId(6);
const T_YEARLY: VoucherTypeId = VoucherTypeId(7);

/// The e3 books, with two more automatic types: one restarting every month, one every year with
/// a suffix and two series.
fn books() -> Books {
    let mut b = empty_books(false);
    let mut monthly = vtype(
        T_MONTHLY,
        BaseVoucherKind::Payment,
        NumberingMethod::Automatic,
        "M-",
        2,
        true,
    );
    monthly.numbering.restart = RestartPeriod::Monthly;
    let mut yearly = vtype(
        T_YEARLY,
        BaseVoucherKind::Journal,
        NumberingMethod::Automatic,
        "Y/",
        1,
        true,
    );
    yearly.numbering.restart = RestartPeriod::Yearly;
    "/x".clone_into(&mut yearly.numbering.suffix);
    yearly.numbering.series = vec!["A".to_owned(), "B".to_owned()];
    b.masters.voucher_types.insert(monthly.id, monthly);
    b.masters.voucher_types.insert(yearly.id, yearly);
    b
}

/// How a step numbers its voucher.
#[derive(Debug, Clone)]
enum Num {
    /// Left for the engine.
    Auto,
    /// The type's prefix, this counter, the type's suffix.
    Counter(u64),
    /// A counter of more digits than a u64 holds.
    TooLong,
    /// Text that does not fit the format.
    Odd(u8),
}

#[derive(Debug, Clone)]
enum Step {
    Post {
        ty: u8,
        day: u16,
        series: bool,
        num: Num,
    },
    Alter {
        pick: usize,
        day: u16,
        num: Num,
    },
    Cancel {
        pick: usize,
    },
    Delete {
        pick: usize,
    },
}

fn num() -> impl Strategy<Value = Num> {
    prop_oneof![
        4 => Just(Num::Auto),
        3 => (1_u64..12).prop_map(Num::Counter),
        1 => Just(Num::TooLong),
        1 => (0_u8..3).prop_map(Num::Odd),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (0_u8..4, 0_u16..500, any::<bool>(), num())
            .prop_map(|(ty, day, series, num)| Step::Post { ty, day, series, num }),
        2 => (any::<usize>(), 0_u16..500, num())
            .prop_map(|(pick, day, num)| Step::Alter { pick, day, num }),
        1 => any::<usize>().prop_map(|pick| Step::Cancel { pick }),
        1 => any::<usize>().prop_map(|pick| Step::Delete { pick }),
    ]
}

fn type_of(ty: u8) -> VoucherTypeId {
    match ty {
        0 => T_PAYMENT,
        1 => T_SALES,
        2 => T_MONTHLY,
        _ => T_YEARLY,
    }
}

fn number(b: &Books, ty: VoucherTypeId, num: &Num) -> Option<String> {
    let cfg = &b.masters.voucher_types[&ty].numbering;
    match num {
        Num::Auto => None,
        Num::Counter(c) => Some(format!("{}{c:0>2}{}", cfg.prefix, cfg.suffix)),
        Num::TooLong => Some(format!("{}{}{}", cfg.prefix, "9".repeat(25), cfg.suffix)),
        Num::Odd(k) => Some(format!("odd-{k}")),
    }
}

fn day(d: u16) -> Date {
    date!(2026 - 03 - 01) + time::Duration::days(i64::from(d))
}

/// The books after `events`, with `index` kept current the way the API keeps it.
fn apply(b: &mut Books, index: &mut NumberIndex, events: &[Event]) {
    for event in events {
        let (id, after) = match event {
            Event::VoucherPosted(v) => (v.id, Some(v.clone())),
            Event::VoucherAltered { after, .. } => (after.id, Some(after.clone())),
            Event::VoucherCancelled { before } => (before.id, Some(cancelled_form(before))),
            Event::VoucherDeleted { before } => (before.id, None),
            other @ (Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::SettingChanged { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_)) => panic!("unexpected event {other:?}"),
        };
        if let Some(old) = b.vouchers.get(&id).cloned() {
            index.forget(&old, b);
            b.vouchers.remove(&id);
        }
        if let Some(v) = after {
            b.vouchers.insert(id, v.clone());
            index.note(&v, b);
        }
    }
}

fn same<T: std::fmt::Debug>(read: &T, indexed: &T) -> Result<(), TestCaseError> {
    prop_assert_eq!(format!("{read:?}"), format!("{indexed:?}"));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn the_index_gives_what_reading_every_voucher_gives(steps in prop::collection::vec(step(), 1..60)) {
        let mut b = books();
        let mut index = NumberIndex::build(&b);
        let mut next_id = 1_u64;
        for step in steps {
            let outcome = match &step {
                Step::Post { ty, day: d, series, num: n } => {
                    let ty = type_of(*ty);
                    let mut v = payment(next_id, day(*d), None, 10);
                    next_id += 1;
                    v.type_id = ty;
                    v.number = number(&b, ty, n).map(Into::into);
                    if ty == T_YEARLY {
                        v.series = Some(if *series { "A" } else { "B" }.into());
                    }
                    let read = post_voucher_with_lock(v.clone(), &b, None);
                    let indexed = post_voucher_indexed(v, &b, None, &index);
                    same(&read, &indexed)?;
                    read
                }
                Step::Alter { pick, day: d, num: n } => {
                    let ids: Vec<VoucherId> = b.vouchers.keys().copied().collect();
                    if ids.is_empty() {
                        continue;
                    }
                    let mut v = b.vouchers.get(&ids[pick % ids.len()]).unwrap().clone();
                    v.date = day(*d);
                    if let Some(given) = number(&b, v.type_id, n) {
                        v.number = Some(given.into());
                    }
                    let read = alter_voucher_with_lock(v.clone(), &b, None);
                    let indexed = alter_voucher_indexed(v, &b, None, &index);
                    same(&read, &indexed)?;
                    read
                }
                Step::Cancel { pick } | Step::Delete { pick } => {
                    let ids: Vec<VoucherId> = b.vouchers.keys().copied().collect();
                    if ids.is_empty() {
                        continue;
                    }
                    let id = ids[pick % ids.len()];
                    if matches!(step, Step::Cancel { .. }) {
                        cancel_voucher_with_lock(id, &b, None)
                    } else {
                        delete_voucher_with_lock(id, &b, None)
                    }
                }
            };
            if let Ok(Outcome::Value(events)) = outcome {
                apply(&mut b, &mut index, &events);
            }
            prop_assert_eq!(&index, &NumberIndex::build(&b));
            for ty in [T_PAYMENT, T_MONTHLY, T_YEARLY, T_SALES] {
                let vt = b.masters.voucher_types[&ty].clone();
                for series in [None, Some("A"), Some("B")] {
                    for d in [0_u16, 31, 45, 400] {
                        let read = next_number(&vt, series, day(d), &b);
                        let indexed = next_number_indexed(&vt, series, day(d), &b, &index);
                        same(&read, &indexed)?;
                    }
                }
            }
        }
    }
}

#[test]
fn a_changed_format_is_read_from_the_books() {
    // provenance: derived. With the prefix changed from "PAY-" to "P-" after PAY-001 was saved,
    // PAY-001 no longer fits the format and counts for nothing (e4: a number of another format is
    // not counted), so the next number is P-001, as reading the books gives.
    let mut b = books();
    let v = payment(1, day(40), Some("PAY-001"), 10);
    b.vouchers.insert(v.id, v);
    let index = NumberIndex::build(&b);
    let mut vt = b.masters.voucher_types[&T_PAYMENT].clone();
    vt.numbering.prefix = "P-".to_owned();
    b.masters.voucher_types.insert(vt.id, vt.clone());
    assert_eq!(next_number(&vt, None, day(40), &b).unwrap(), "P-001");
    assert_eq!(
        next_number_indexed(&vt, None, day(40), &b, &index).unwrap(),
        "P-001"
    );
}
