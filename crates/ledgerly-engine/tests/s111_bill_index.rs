//! Round s111: the bills of every ledger from one reading of the vouchers are the bills read one
//! ledger at a time.
//!
//! Provenance: `derived`. The reference is the plain question, which reads every voucher for its
//! one ledger ([`open_bills`] and the functions beside it); it is held to figures worked out by
//! hand in `e7_bills.rs`, `s26_forex_vouchers.rs` and `s111_interest.rs`. No figure is given here.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests may unwrap and panic (engineering rule B2)"
)]

mod s26_fixture;

use std::collections::BTreeSet;

use ledgerly_core::{
    CurrencyId, Date, Decimal, LedgerId, Paise, Rate, SignedAmount, VoucherTypeId,
};
use ledgerly_engine::bills::{BillIndex, bill_histories, forex_bills, has_forex_bills, open_bills};
use ledgerly_model::{
    BillRefKind, Books, ForexAmount, ForexTarget, Ledger, LineForex, Voucher, VoucherStatus,
};
use s26_fixture::{BANK, DEBTOR, SALES, T_RECEIPT, T_SALES, bill, books, line, voucher};
use time::macros::date;

/// The first of the parties the test adds.
const PARTY: u64 = 9_000;
const PARTIES: u64 = 6;

fn party(at: u64) -> LedgerId {
    LedgerId(PARTY + at % PARTIES)
}

fn put(b: &mut Books, v: Voucher) {
    let mut all: Vec<Voucher> = b.vouchers.values().cloned().collect();
    all.push(v);
    b.vouchers = all
        .into_iter()
        .map(|v| (v.id, v))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
}

fn sale(id: u64, on: Date, to: LedgerId, paise: i64) -> Voucher {
    let whole = Paise::new(paise);
    let opened = bill(BillRefKind::New, &format!("S{id}"), SignedAmount::dr(whole));
    voucher(
        id,
        T_SALES,
        on,
        vec![
            line(to, SignedAmount::dr(whole), vec![opened]),
            line(SALES, SignedAmount::cr(whole), Vec::new()),
        ],
    )
}

fn receipt(
    id: u64,
    on: Date,
    from: LedgerId,
    paise: i64,
    kind: BillRefKind,
    name: &str,
) -> Voucher {
    let whole = Paise::new(paise);
    let set = bill(kind, name, SignedAmount::cr(whole));
    voucher(
        id,
        T_RECEIPT,
        on,
        vec![
            line(BANK, SignedAmount::dr(whole), Vec::new()),
            line(from, SignedAmount::cr(whole), vec![set]),
        ],
    )
}

/// Sales to six parties, each settled in part, in full, on account or not at all; some receipts
/// optional, some post-dated, and one dated before its bill.
fn trade() -> Books {
    let mut b = books();
    let debtor = b.masters.ledgers.get(&DEBTOR).unwrap().clone();
    for at in 0..PARTIES {
        let l = Ledger {
            id: party(at),
            name: format!("Party {at}"),
            ..debtor.clone()
        };
        b.masters.ledgers.insert(l.id, l);
    }
    let start = date!(2021 - 05 - 01);
    for k in 0..60_u64 {
        let on = start + time::Duration::days(i64::try_from(k).unwrap());
        let paise = 10_000 + i64::try_from(k).unwrap() * 37;
        put(&mut b, sale(2 * k + 1, on, party(k), paise));
        let paid_on = if k == 11 {
            on - time::Duration::days(5)
        } else {
            on + time::Duration::days(9)
        };
        let name = format!("S{}", 2 * k + 1);
        let mut paid = match k % 4 {
            0 => receipt(
                2 * k + 2,
                paid_on,
                party(k),
                paise,
                BillRefKind::Against,
                &name,
            ),
            1 | 3 => receipt(
                2 * k + 2,
                paid_on,
                party(k),
                5_000,
                BillRefKind::Against,
                &name,
            ),
            _ => receipt(
                2 * k + 2,
                paid_on,
                party(k),
                700,
                BillRefKind::OnAccount,
                "",
            ),
        };
        if k % 7 == 3 {
            paid.status = VoucherStatus::Optional;
        } else if k % 7 == 5 {
            paid.status = VoucherStatus::PostDated;
        }
        put(&mut b, paid);
    }
    b
}

/// [`trade`] with the bills of parties 0 and 4 in dollars, billed at 80 and paid at 82.
fn trade_in_dollars() -> Books {
    let mut b = trade();
    let mut all: Vec<Voucher> = b.vouchers.values().cloned().collect();
    for v in &mut all {
        let numbered = v.ledger_lines.iter().zip(0_u32..);
        let picked = numbered.filter(|(l, _)| [party(0), party(4)].contains(&l.ledger));
        let mut forex = Vec::new();
        for (l, i) in picked {
            for (a, j) in l.bills.iter().zip(0_u32..) {
                let rate = if a.kind == BillRefKind::New { 80 } else { 82 };
                forex.push(LineForex {
                    target: ForexTarget::Bill(i, j),
                    amount: ForexAmount {
                        currency: CurrencyId(1),
                        amount: Decimal::new(a.amount.amount.get(), 2) / Decimal::from(80),
                        rate: Rate(Decimal::from(rate)),
                    },
                });
            }
        }
        if !forex.is_empty() {
            v.rare.forex = forex.into_iter().collect();
        }
    }
    b.vouchers = all
        .into_iter()
        .map(|v| (v.id, v))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    b
}

/// Asks every question of both, for every ledger on several dates. How many answers were bills and
/// how many were errors.
fn compare(b: &Books) -> (usize, usize) {
    let ids: BTreeSet<LedgerId> = b.masters.ledgers.keys().copied().collect();
    let read = BillIndex::of(b, &ids);
    let none = BillIndex::of(b, &BTreeSet::new());
    let (mut bills, mut errors) = (0, 0);
    for id in &ids {
        for on in [
            date!(2021 - 05 - 08),
            date!(2021 - 06 - 03),
            date!(2021 - 12 - 31),
        ] {
            let plain = open_bills(b, *id, on);
            assert_eq!(read.open_bills(*id, on), plain, "{id:?} on {on}");
            // A ledger that was not named is answered from the whole books.
            assert_eq!(none.open_bills(*id, on), plain, "{id:?} on {on}");
            assert_eq!(read.forex_bills(*id, on), forex_bills(b, *id, on));
            assert_eq!(read.histories(*id, on), bill_histories(b, *id, on));
            match plain {
                Ok(list) => bills += list.len(),
                Err(_) => errors += 1,
            }
        }
        assert_eq!(read.has_forex_bills(*id), has_forex_bills(b, *id));
    }
    (bills, errors)
}

#[test]
fn every_ledgers_bills_are_the_same_from_one_reading() {
    let (bills, errors) = compare(&trade());
    assert!(bills > 0);
    assert_eq!(errors, 0);
}

#[test]
fn bills_in_dollars_are_the_same_from_one_reading() {
    let b = trade_in_dollars();
    let (bills, errors) = compare(&b);
    assert!(bills > 0);
    assert_eq!(errors, 0);
    // The comparison is not of nothing with nothing.
    let on = date!(2021 - 06 - 03);
    assert_ne!(forex_bills(&b, party(4), on).unwrap(), []);
    assert!(has_forex_bills(&b, party(4)));
    assert!(!has_forex_bills(&b, party(1)));
}

#[test]
fn a_reference_that_cannot_be_applied_is_the_same_error_on_the_same_ledger_alone() {
    let mut b = trade();
    // Party 0's bill S1, named by party 1; and a bill nobody opened.
    let on = date!(2021 - 05 - 20);
    put(
        &mut b,
        receipt(901, on, party(1), 100, BillRefKind::Against, "S1"),
    );
    put(
        &mut b,
        receipt(902, on, party(2), 100, BillRefKind::Against, "none"),
    );
    let (bills, errors) = compare(&b);
    assert!(bills > 0);
    // Two ledgers, on the two dates after 20 May.
    assert_eq!(errors, 4);
}

#[test]
fn a_voucher_of_an_unknown_type_is_an_error_for_every_ledger_from_its_date() {
    let mut b = trade();
    let mut stray = sale(903, date!(2021 - 06 - 01), party(3), 100);
    stray.type_id = VoucherTypeId(77_777);
    put(&mut b, stray);
    let (bills, errors) = compare(&b);
    assert!(bills > 0, "8 May is before it");
    let with_bills = b.masters.ledgers.values().filter(|l| l.bill_wise.is_some());
    // Two dates each; and party 5 on 8 May, whose receipt of the day before settles a bill of 12
    // May: that is forgiven only while the books hold over all dates.
    assert_eq!(errors, 2 * with_bills.count() + 1);
}
