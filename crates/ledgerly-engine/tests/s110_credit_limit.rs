//! Round s110: what counts against a party's credit limit, case by case.
//!
//! Provenance: every expected figure is `derived` by hand; the arithmetic stands next to it. The
//! rules are the pages cited in `ledgerly-engine/src/credit_limit.rs` (read 2026-12-21): credit
//! usage is "the amount currently outstanding from that customer", a post-dated voucher is not
//! considered "until the transaction is converted" on its date, and the warning for pending
//! overdue bills. Where the pages are silent (alterations, advances, several vouchers saved
//! together, foreign currency) the case states what was decided and why.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap, index and panic (engineering rule B2)"
)]

mod s26_fixture;

use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::credit_limit::{CreditExcess, check_events, positions, set_credit_terms};
use ledgerly_model::{BillRefKind, Books, CreditTerms, MasterSnapshot, Voucher, VoucherStatus};
use ledgerly_store::Event;
use ledgerly_store::follow::{Followed, follow};
use s26_fixture::{
    BANK, CREDITOR, DEBTOR, SALES, T_PAYMENT, T_RECEIPT, T_SALES, bill, books, books_with_usd, fx,
    line, on_bill, on_line, voucher,
};
use time::macros::date;

/// The day every check is made on.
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

/// Applies `events` to `books` as a commit would, so its postings are the store's own.
fn after(mut books: Books, events: &[Event]) -> Books {
    assert_eq!(follow(&mut books, events).unwrap(), Followed::Current);
    books
}

fn posted(books: Books, v: Voucher) -> Books {
    after(books, &[Event::VoucherPosted(v)])
}

/// The books with `limit` rupees on the debtor.
fn limited(limit: i64) -> Books {
    with_terms(books(), DEBTOR, Some(limit), false)
}

fn with_terms(mut b: Books, ledger: LedgerId, limit: Option<i64>, check_overdue: bool) -> Books {
    b.masters.credit_terms.insert(
        ledger,
        CreditTerms {
            ledger,
            limit: limit.map(rs),
            check_overdue,
        },
    );
    b
}

/// A sale of `rupees` to the debtor on bill `S<id>`.
fn sale(id: u64, on: Date, rupees: i64) -> Voucher {
    let name = format!("S{id}");
    voucher(
        id,
        T_SALES,
        on,
        vec![
            line(
                DEBTOR,
                dr(rupees),
                vec![bill(BillRefKind::New, &name, dr(rupees))],
            ),
            line(SALES, cr(rupees), Vec::new()),
        ],
    )
}

/// A receipt of `rupees` from the debtor, allocated to `name` as `kind`.
fn receipt(id: u64, on: Date, rupees: i64, kind: BillRefKind, name: &str) -> Voucher {
    voucher(
        id,
        T_RECEIPT,
        on,
        vec![
            line(BANK, dr(rupees), Vec::new()),
            line(DEBTOR, cr(rupees), vec![bill(kind, name, cr(rupees))]),
        ],
    )
}

fn check(books: &Books, events: &[Event]) -> Vec<CreditExcess> {
    check_events(events, books, TODAY).unwrap()
}

fn check_post(books: &Books, v: Voucher) -> Vec<CreditExcess> {
    check(books, &[Event::VoucherPosted(v)])
}

fn check_alter(books: &Books, to: Voucher) -> Vec<CreditExcess> {
    let from = books.vouchers.get(&to.id).unwrap().clone();
    check(
        books,
        &[Event::VoucherAltered {
            before: from,
            after: to,
        }],
    )
}

/// The one party questioned.
fn one(found: Vec<CreditExcess>) -> CreditExcess {
    let [only] = <[CreditExcess; 1]>::try_from(found).unwrap();
    only
}

#[test]
fn an_invoice_past_the_limit_gives_the_balance_the_voucher_the_limit_and_the_excess() {
    // derived: owed 90,000; this invoice 20,000; 90,000 + 20,000 = 1,10,000; limit 1,00,000;
    // over by 10,000.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 90_000));
    let found = one(check_post(&b, sale(2, TODAY, 20_000)));
    assert_eq!(found.party, "Overseas Buyer");
    assert_eq!(found.balance, dr(90_000));
    assert_eq!(found.voucher, dr(20_000));
    assert_eq!(found.after, dr(110_000));
    assert_eq!(found.limit, Some(rs(100_000)));
    assert_eq!(found.excess, rs(10_000));
    assert_eq!(found.overdue, Outcome::Value(Vec::new()));
    assert!(found.breaks_terms());
}

#[test]
fn a_balance_at_the_limit_is_within_it_and_one_paisa_more_is_not() {
    // derived: 90,000 + 10,000 = 1,00,000, the limit itself; one paisa more is over by 0.01.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 90_000));
    assert_eq!(check_post(&b, sale(2, TODAY, 10_000)), Vec::new());
    let mut v = sale(2, TODAY, 10_000);
    v.ledger_lines[0].amount = SignedAmount::dr(Paise::new(1_000_001));
    assert_eq!(one(check_post(&b, v)).excess, Paise::new(1));
}

#[test]
fn a_party_without_a_limit_is_never_questioned_and_a_zero_limit_gives_no_credit() {
    assert_eq!(check_post(&books(), sale(1, TODAY, 900_000)), Vec::new());
    // derived: nothing owed, 1 rupee sold, limit 0: over by 1.
    let found = one(check_post(&limited(0), sale(1, TODAY, 1)));
    assert_eq!(found.excess, rs(1));
}

#[test]
fn an_altered_voucher_is_not_counted_twice() {
    // The stored invoice of 80,000 becomes 95,000, limit 1,00,000. Counted twice it would be
    // 80,000 + 95,000 = 1,75,000; the party will owe 95,000, which is within the limit.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 80_000));
    assert_eq!(
        check_alter(&b, sale(1, date!(2021 - 05 - 01), 95_000)),
        Vec::new()
    );
    // derived: to 1,20,000: without it 0, so 0 + 1,20,000 = 1,20,000, over by 20,000.
    let found = one(check_alter(&b, sale(1, date!(2021 - 05 - 01), 120_000)));
    assert_eq!(found.balance.amount, Paise::ZERO);
    assert_eq!(found.voucher, dr(120_000));
    assert_eq!(found.after, dr(120_000));
    assert_eq!(found.excess, rs(20_000));
}

#[test]
fn an_alteration_that_does_not_raise_what_is_owed_is_not_questioned_over_the_limit() {
    // The party owes 1,50,000 against 1,00,000 already. A new date, or a lower amount
    // (1,40,000), adds nothing to what it owes.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 150_000));
    assert_eq!(
        check_alter(&b, sale(1, date!(2021 - 05 - 02), 150_000)),
        Vec::new()
    );
    assert_eq!(
        check_alter(&b, sale(1, date!(2021 - 05 - 01), 140_000)),
        Vec::new()
    );
}

#[test]
fn an_invoice_moved_to_another_party_counts_for_that_party_only() {
    // The invoice of 60,000 moves from the debtor to the other party, whose limit is 50,000:
    // derived 0 + 60,000 = 60,000, over by 10,000. The debtor owes less and is not questioned.
    let b = with_terms(limited(100), CREDITOR, Some(50_000), false);
    let b = posted(b, sale(1, date!(2021 - 05 - 01), 60_000));
    let mut moved = sale(1, date!(2021 - 05 - 01), 60_000);
    moved.ledger_lines[0].ledger = CREDITOR;
    let found = one(check_alter(&b, moved));
    assert_eq!(found.ledger, CREDITOR);
    assert_eq!(found.excess, rs(10_000));
}

#[test]
fn an_optional_voucher_counts_only_when_it_becomes_regular() {
    let mut optional = sale(1, date!(2021 - 05 - 01), 120_000);
    optional.status = VoucherStatus::Optional;
    let b = limited(100_000);
    assert_eq!(check_post(&b, optional.clone()), Vec::new());
    let b = posted(b, optional);
    // Its 1,20,000 is not in the balance: a sale of 10,000 leaves 10,000 owed.
    assert_eq!(check_post(&b, sale(2, TODAY, 10_000)), Vec::new());
    // Made regular it adds the whole 1,20,000: over by 20,000.
    let found = one(check_alter(&b, sale(1, date!(2021 - 05 - 01), 120_000)));
    assert_eq!(found.excess, rs(20_000));
}

#[test]
fn a_post_dated_voucher_counts_from_its_date() {
    // A post-dated cheque of 50,000 for 1 September does not make room on 1 August:
    // derived 90,000 + 20,000 = 1,10,000, over 1,00,000 by 10,000.
    let mut cheque = receipt(2, date!(2021 - 09 - 01), 50_000, BillRefKind::Against, "S1");
    cheque.status = VoucherStatus::PostDated;
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 90_000));
    let b = posted(b, cheque);
    let next = Event::VoucherPosted(sale(3, TODAY, 20_000));
    let found = one(check(&b, std::slice::from_ref(&next)));
    assert_eq!(found.balance, dr(90_000));
    assert_eq!(found.excess, rs(10_000));
    // On 1 September it does: 90,000 - 50,000 = 40,000, and 40,000 + 20,000 = 60,000.
    let on_its_date = check_events(&[next], &b, date!(2021 - 09 - 01)).unwrap();
    assert_eq!(on_its_date, Vec::new());
    // A post-dated invoice is not questioned while its date has not come.
    let mut later = sale(4, date!(2021 - 09 - 15), 500_000);
    later.status = VoucherStatus::PostDated;
    assert_eq!(check_post(&b, later), Vec::new());
}

#[test]
fn a_receipt_is_not_questioned_but_lowering_a_saved_one_is() {
    // Owed 1,50,000 against 1,00,000: money coming in is never questioned.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 150_000));
    let paid = receipt(2, date!(2021 - 06 - 01), 80_000, BillRefKind::Against, "S1");
    assert_eq!(check_post(&b, paid.clone()), Vec::new());
    // derived: 1,50,000 - 80,000 = 70,000. The receipt was 30,000, not 80,000: without it
    // 1,50,000 is owed, with it 1,20,000, over by 20,000.
    let b = posted(b, paid);
    let found = one(check_alter(
        &b,
        receipt(2, date!(2021 - 06 - 01), 30_000, BillRefKind::Against, "S1"),
    ));
    assert_eq!(found.balance, dr(150_000));
    assert_eq!(found.voucher, cr(30_000));
    assert_eq!(found.after, dr(120_000));
    assert_eq!(found.excess, rs(20_000));
}

#[test]
fn an_advance_makes_room_before_it_is_set_against_a_bill() {
    // derived: an advance of 50,000 leaves the party 50,000 in credit; a sale of 1,20,000 then
    // leaves 1,20,000 - 50,000 = 70,000 owed, within 1,00,000. A sale of 1,60,000 leaves
    // 1,10,000, over by 10,000.
    let advance = receipt(1, date!(2021 - 05 - 01), 50_000, BillRefKind::Advance, "A1");
    let b = posted(limited(100_000), advance);
    assert_eq!(check_post(&b, sale(2, TODAY, 120_000)), Vec::new());
    let found = one(check_post(&b, sale(2, TODAY, 160_000)));
    assert_eq!(found.balance, cr(50_000));
    assert_eq!(found.after, dr(110_000));
    assert_eq!(found.excess, rs(10_000));
}

#[test]
fn the_opening_balance_counts() {
    // derived: opening 95,000 + 10,000 = 1,05,000, over 1,00,000 by 5,000.
    let mut b = limited(100_000);
    b.masters.ledgers.get_mut(&DEBTOR).unwrap().opening = dr(95_000);
    let found = one(check_post(&b, sale(1, TODAY, 10_000)));
    assert_eq!(found.balance, dr(95_000));
    assert_eq!(found.excess, rs(5_000));
}

#[test]
fn a_foreign_currency_party_counts_at_the_rupee_value_of_each_voucher() {
    // derived: US$5,000 at 80 = 4,00,000; US$2,000 at 85 = 1,70,000; together 5,70,000 against a
    // limit of 5,00,000: over by 70,000. The first sale is not valued again at 85 (that would be
    // 7,000 x 85 = 5,95,000).
    let dollars = |id: u64, amount: &str, at: &str, rupees: i64| {
        let mut v = sale(id, date!(2021 - 05 - 01), rupees);
        v.rare.forex = vec![on_line(0, fx(amount, at)), on_bill(0, 0, fx(amount, at))].into();
        v
    };
    let b = with_terms(books_with_usd(Vec::new()), DEBTOR, Some(500_000), false);
    let b = posted(b, dollars(1, "5000", "80", 400_000));
    let found = one(check_post(&b, dollars(2, "2000", "85", 170_000)));
    assert_eq!(found.after, dr(570_000));
    assert_eq!(found.excess, rs(70_000));
}

#[test]
fn what_the_company_owes_a_supplier_is_not_held_against_the_limit() {
    // A payment of 30,000 to a supplier the company owes 40,000 debits the supplier, but it still
    // owes the company nothing (10,000 Cr). Paying 60,000 leaves 20,000 Dr, over 5,000 by 15,000.
    let mut b = with_terms(books(), CREDITOR, Some(5_000), false);
    b.masters.ledgers.get_mut(&CREDITOR).unwrap().opening = cr(40_000);
    let payment = |rupees| {
        voucher(
            1,
            T_PAYMENT,
            TODAY,
            vec![
                line(CREDITOR, dr(rupees), Vec::new()),
                line(BANK, cr(rupees), Vec::new()),
            ],
        )
    };
    assert_eq!(check_post(&b, payment(30_000)), Vec::new());
    assert_eq!(one(check_post(&b, payment(60_000))).excess, rs(15_000));
}

#[test]
fn vouchers_saved_together_add_up_and_one_that_only_changes_number_does_not_count() {
    // derived: 60,000 + 50,000 = 1,10,000, over by 10,000; either alone is within the limit.
    let b = limited(100_000);
    let two = [
        Event::VoucherPosted(sale(1, TODAY, 60_000)),
        Event::VoucherPosted(sale(2, TODAY, 50_000)),
    ];
    let found = one(check(&b, &two));
    assert_eq!(found.voucher, dr(110_000));
    assert_eq!(found.excess, rs(10_000));
    // An insertion moves the number of a saved sale: that sale is in the balance, not in "this
    // voucher". 90,000 owed, 20,000 inserted: over by 10,000.
    let b = posted(b, sale(3, TODAY, 90_000));
    let mut renumbered = sale(3, TODAY, 90_000);
    renumbered.number = Some("99".into());
    let found = one(check(
        &b,
        &[
            Event::VoucherAltered {
                before: sale(3, TODAY, 90_000),
                after: renumbered,
            },
            Event::VoucherPosted(sale(4, TODAY, 20_000)),
        ],
    ));
    assert_eq!(found.balance, dr(90_000));
    assert_eq!(found.voucher, dr(20_000));
    assert_eq!(found.excess, rs(10_000));
}

#[test]
fn an_overdue_bill_is_named_when_more_credit_is_given() {
    // S1 of 10,000 was due on 31 July 2021, S2 of 5,000 is due on 1 August. On 1 August only S1
    // is past its due date; 4,000 was received against it, so 6,000 is open.
    let mut first = sale(1, date!(2021 - 07 - 01), 10_000);
    first.ledger_lines[0].bills[0].due_date = Some(date!(2021 - 07 - 31));
    let mut second = sale(2, date!(2021 - 07 - 02), 5_000);
    second.ledger_lines[0].bills[0].due_date = Some(TODAY);
    let b = with_terms(books(), DEBTOR, None, true);
    let b = posted(posted(b, first), second);
    let b = posted(
        b,
        receipt(3, date!(2021 - 07 - 20), 4_000, BillRefKind::Against, "S1"),
    );
    let found = one(check_post(&b, sale(4, TODAY, 1_000)));
    assert_eq!(found.excess, Paise::ZERO);
    let Outcome::Value(bills) = &found.overdue else {
        panic!("expected the bills, got {:?}", found.overdue);
    };
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].name, "S1");
    assert_eq!(bills[0].due, date!(2021 - 07 - 31));
    assert_eq!(bills[0].open, rs(6_000));
    // The rest of S1 paid, nothing is overdue. A receipt is not questioned either way.
    let last = receipt(5, TODAY, 6_000, BillRefKind::Against, "S1");
    assert_eq!(check_post(&b, last.clone()), Vec::new());
    assert_eq!(
        check_post(&posted(b, last), sale(4, TODAY, 1_000)),
        Vec::new()
    );
}

#[test]
fn the_bill_a_voucher_opens_is_not_held_against_that_voucher() {
    // The sale of 1 June, due 30 June, is altered from 10,000 to 12,000 on 1 August. Its own bill
    // is overdue; that is no reason to question correcting it.
    let mut stored = sale(1, date!(2021 - 06 - 01), 10_000);
    stored.ledger_lines[0].bills[0].due_date = Some(date!(2021 - 06 - 30));
    let mut raised = sale(1, date!(2021 - 06 - 01), 12_000);
    raised.ledger_lines[0].bills[0].due_date = Some(date!(2021 - 06 - 30));
    let b = posted(with_terms(books(), DEBTOR, None, true), stored);
    assert_eq!(check_alter(&b, raised), Vec::new());
}

#[test]
fn overdue_bills_that_cannot_be_read_are_said_and_not_taken_as_none() {
    // The ledger was switched to keep no bills after the check was asked for.
    let mut b = with_terms(books(), DEBTOR, None, true);
    b.masters.ledgers.get_mut(&DEBTOR).unwrap().bill_wise = None;
    let found = one(check_post(&b, sale(1, TODAY, 1_000)));
    assert!(matches!(found.overdue, Outcome::Unsupported(_)));
    assert!(!found.breaks_terms());
}

#[test]
fn the_positions_on_a_date_count_the_vouchers_up_to_it() {
    // derived: on 31 May 60,000 is owed; on 30 June 60,000 + 55,000 = 1,15,000, over 1,00,000 by
    // 15,000.
    let b = posted(limited(100_000), sale(1, date!(2021 - 05 - 01), 60_000));
    let b = posted(b, sale(2, date!(2021 - 06 - 10), 55_000));
    let may = positions(&b, date!(2021 - 05 - 31)).unwrap();
    assert_eq!((may[0].balance, may[0].excess), (dr(60_000), Paise::ZERO));
    let june = positions(&b, date!(2021 - 06 - 30)).unwrap();
    assert_eq!((june[0].balance, june[0].excess), (dr(115_000), rs(15_000)));
}

fn terms(ledger: LedgerId, limit: Option<i64>, check_overdue: bool) -> CreditTerms {
    CreditTerms {
        ledger,
        limit: limit.map(rs),
        check_overdue,
    }
}

fn events_of(b: &Books, new: CreditTerms) -> Vec<Event> {
    match set_credit_terms(&[new], b).unwrap() {
        Outcome::Value(events) => events,
        Outcome::Unsupported(u) => panic!("expected events, got {u:?}"),
    }
}

#[test]
fn terms_are_created_altered_left_and_removed() {
    let b = books();
    let first = terms(DEBTOR, Some(100_000), false);
    let created = events_of(&b, first);
    assert_eq!(
        created,
        vec![Event::MasterCreated(MasterSnapshot::CreditTerms(first))]
    );
    let b = after(b, &created);
    assert_eq!(events_of(&b, first), Vec::new());
    let second = terms(DEBTOR, None, true);
    assert_eq!(
        events_of(&b, second),
        vec![Event::MasterAltered {
            before: MasterSnapshot::CreditTerms(first),
            after: MasterSnapshot::CreditTerms(second),
        }]
    );
    // Blank and no check: the record goes, and the party is unlimited again.
    let gone = events_of(&b, terms(DEBTOR, None, false));
    assert_eq!(
        gone,
        vec![Event::MasterDeleted(MasterSnapshot::CreditTerms(first))]
    );
    assert!(after(b, &gone).masters.credit_terms.is_empty());
}

#[test]
fn terms_that_make_no_sense_are_refused() {
    let refused = |b: &Books, new: &[CreditTerms]| match set_credit_terms(new, b) {
        Err(EngineError::Invalid { reason, .. }) => reason,
        other => panic!("expected a refusal, got {other:?}"),
    };
    let mut b = books();
    refused(&b, &[terms(SALES, Some(1), false)]);
    refused(&b, &[terms(DEBTOR, Some(-1), false)]);
    refused(
        &b,
        &[terms(DEBTOR, Some(1), false), terms(DEBTOR, Some(2), false)],
    );
    // An opening balance with no opening bills: what is overdue in it cannot be known.
    b.masters.ledgers.get_mut(&DEBTOR).unwrap().opening = dr(1_000);
    refused(&b, &[terms(DEBTOR, None, true)]);
    b.masters.ledgers.get_mut(&DEBTOR).unwrap().bill_wise = None;
    refused(&b, &[terms(DEBTOR, None, true)]);
    assert!(matches!(
        set_credit_terms(&[terms(LedgerId(999), Some(1), false)], &b),
        Err(EngineError::NotFound { .. })
    ));
}
