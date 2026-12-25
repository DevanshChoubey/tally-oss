//! Round s111: post-dated receipts counted against a credit limit before their date, for the
//! parties that have the choice on.
//!
//! Provenance: the figures are `derived` by hand, with the sum next to each. The choice is the
//! ledger's "Override credit limit using post-dated transactions, if required. This allows you to
//! manage credit limit by recording post-dated receipt vouchers"
//! (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>, read
//! 2026-12-25). It is off unless it is turned on, as `s110_credit_limit.rs` checks.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests may unwrap and panic (engineering rule B2)"
)]

mod s26_fixture;

use std::collections::BTreeSet;

use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_engine::credit_limit::{CreditExcess, check_events_counting, positions_counting};
use ledgerly_model::{BillRefKind, Books, CreditTerms, Voucher, VoucherStatus};
use ledgerly_store::Event;
use ledgerly_store::follow::{Followed, follow};
use s26_fixture::{BANK, DEBTOR, SALES, T_RECEIPT, T_SALES, bill, books, line, voucher};
use time::macros::date;

const TODAY: Date = date!(2021 - 08 - 01);

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn dr(rupees: i64) -> SignedAmount {
    SignedAmount::dr(rs(rupees))
}

fn cr(rupees: i64) -> SignedAmount {
    SignedAmount::cr(rs(rupees))
}

fn sale(id: u64, on: Date, rupees: i64) -> Voucher {
    let name = format!("S{id}");
    let bills = vec![bill(BillRefKind::New, &name, dr(rupees))];
    let lines = vec![
        line(DEBTOR, dr(rupees), bills),
        line(SALES, cr(rupees), Vec::new()),
    ];
    voucher(id, T_SALES, on, lines)
}

/// A post-dated receipt of `rupees` from the debtor for bill S1.
fn cheque(id: u64, on: Date, rupees: i64) -> Voucher {
    let bills = vec![bill(BillRefKind::Against, "S1", cr(rupees))];
    let lines = vec![
        line(BANK, dr(rupees), Vec::new()),
        line(DEBTOR, cr(rupees), bills),
    ];
    Voucher {
        status: VoucherStatus::PostDated,
        ..voucher(id, T_RECEIPT, on, lines)
    }
}

/// The debtor with a limit of 1,00,000 owes 90,000, and a cheque of 50,000 is dated 1 September.
fn with_a_cheque() -> Books {
    let mut b = books();
    b.masters.credit_terms.insert(
        DEBTOR,
        CreditTerms {
            ledger: DEBTOR,
            limit: Some(rs(100_000)),
            check_overdue: false,
        },
    );
    let events = [
        Event::VoucherPosted(sale(1, date!(2021 - 05 - 01), 90_000)),
        Event::VoucherPosted(cheque(2, date!(2021 - 09 - 01), 50_000)),
    ];
    assert_eq!(follow(&mut b, &events).unwrap(), Followed::Current);
    b
}

fn on(ledgers: &[LedgerId]) -> BTreeSet<LedgerId> {
    ledgers.iter().copied().collect()
}

fn check(b: &Books, event: Event, today: Date, early: &[LedgerId]) -> Vec<CreditExcess> {
    check_events_counting(&[event], b, today, &on(early)).unwrap()
}

#[test]
fn the_cheque_makes_room_at_once_only_for_a_party_that_has_the_choice() {
    let b = with_a_cheque();
    // Off: 90,000 + 20,000 = 1,10,000, over by 10,000.
    let next = || Event::VoucherPosted(sale(3, TODAY, 20_000));
    let found = check(&b, next(), TODAY, &[]);
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().unwrap().excess, rs(10_000));
    assert_eq!(found.first().unwrap().post_dated, Paise::ZERO);
    // The choice of another ledger changes nothing here.
    assert_eq!(check(&b, next(), TODAY, &[SALES]).len(), 1);
    // On: 90,000 - 50,000 + 20,000 = 60,000.
    assert_eq!(check(&b, next(), TODAY, &[DEBTOR]), Vec::new());
    // 40,000 + 65,000 = 1,05,000, over by 5,000.
    let more = Event::VoucherPosted(sale(3, TODAY, 65_000));
    let found = check(&b, more, TODAY, &[DEBTOR]);
    let one = found.first().unwrap();
    assert_eq!((one.balance, one.after), (dr(40_000), dr(105_000)));
    assert_eq!((one.post_dated, one.excess), (rs(50_000), rs(5_000)));
}

#[test]
fn the_cheque_is_counted_once_when_its_date_has_come() {
    let b = with_a_cheque();
    // On 1 September it is in the balance itself: 90,000 - 50,000 + 65,000 = 1,05,000.
    let more = Event::VoucherPosted(sale(3, TODAY, 65_000));
    let found = check(&b, more, date!(2021 - 09 - 01), &[DEBTOR]);
    let one = found.first().unwrap();
    assert_eq!((one.balance, one.after), (dr(40_000), dr(105_000)));
    assert_eq!((one.post_dated, one.excess), (Paise::ZERO, rs(5_000)));
}

#[test]
fn a_post_dated_invoice_still_waits_and_a_smaller_cheque_is_questioned() {
    let b = with_a_cheque();
    let later = Voucher {
        status: VoucherStatus::PostDated,
        ..sale(3, date!(2021 - 09 - 15), 500_000)
    };
    assert_eq!(
        check(&b, Event::VoucherPosted(later), TODAY, &[DEBTOR]),
        Vec::new()
    );
    // 90,000 - 50,000 + 55,000 = 95,000 is within the limit. The cheque lowered to 20,000 leaves
    // 1,45,000 - 20,000 = 1,25,000, over by 25,000.
    let mut b = b;
    let more = [Event::VoucherPosted(sale(3, TODAY, 55_000))];
    assert_eq!(follow(&mut b, &more).unwrap(), Followed::Current);
    let lowered = Event::VoucherAltered {
        before: cheque(2, date!(2021 - 09 - 01), 50_000),
        after: cheque(2, date!(2021 - 09 - 01), 20_000),
    };
    let found = check(&b, lowered, TODAY, &[DEBTOR]);
    let one = found.first().unwrap();
    assert_eq!((one.balance, one.after), (dr(145_000), dr(125_000)));
    assert_eq!(one.excess, rs(25_000));
}

#[test]
fn where_a_party_stands_keeps_the_balance_and_the_receipts_apart() {
    let mut b = with_a_cheque();
    let terms = b.masters.credit_terms.get_mut(&DEBTOR).unwrap();
    terms.limit = Some(rs(30_000));
    // 90,000 owed, 50,000 to come: 40,000 against 30,000, over by 10,000; without the choice
    // 90,000 against 30,000, over by 60,000.
    let stands = |early: &[LedgerId]| {
        let found = positions_counting(&b, TODAY, &on(early)).unwrap();
        let p = found.first().unwrap().clone();
        assert_eq!(p.overdue, Outcome::Value(Vec::new()));
        (p.balance, p.post_dated, p.excess)
    };
    assert_eq!(stands(&[DEBTOR]), (dr(90_000), rs(50_000), rs(10_000)));
    assert_eq!(stands(&[]), (dr(90_000), Paise::ZERO, rs(60_000)));
}
