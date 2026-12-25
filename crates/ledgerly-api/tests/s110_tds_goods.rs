//! Round s110: TDS on the purchase of goods when an earlier bill took too little or too much tax.
//!
//! Provenance: `derived` from 1961 s.194Q(1): 0.1 per cent "of such sum exceeding fifty lakh
//! rupees" in the previous year, by a buyer. Each test writes its working. That the tax goes on
//! the earlier bill itself: help.tallysolutions.com/tds-on-purchase-of-goods-under-section-194q/,
//! read 2026-12-20 ("You can always alter the transaction ... and apply TDS").

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature};
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

const LAKH: i64 = 100_000;

/// The professional-fees ledger made a goods ledger, for a buyer in 2025-26.
fn goods_buyer(api: &mut Api) {
    let mut details = deductor();
    details.buyer_years.insert(2025, true);
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    let role = TdsLedgerRole::Expense {
        nature: TdsNature::PurchaseOfGoods,
    };
    assert_eq!(
        api.set_tds_ledger_role(PROFESSIONAL, Some(&role)).unwrap(),
        Outcome::Value(())
    );
}

fn purchase(id: u64, on: Date, lakhs: i64) -> Voucher {
    journal(id, on, PROFESSIONAL, BUILDER, lakhs * LAKH)
}

fn refusal(api: &Api, v: Voucher) -> String {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("expected a refusal, got {v:?}"),
    }
}

#[test]
fn a_bill_saved_before_the_ledger_had_its_role_stops_the_next_until_it_is_taxed() {
    // derived: 60 lakh of 1 August exceed 50 lakh by 10 lakh: 0.1% = 1,000. It was saved with no
    // tax. The next bill, 10 lakh, took only its own 1,000, and the first 1,000 was never due
    // again. Now it names the bill; altered and saved, that bill takes its 1,000, and the next
    // its own.
    let (_dir, mut api) = tds_file();
    post(&mut api, purchase(1, date!(2025 - 08 - 01), 60));
    goods_buyer(&mut api);
    let next = purchase(2, date!(2025 - 09 - 01), 10);
    let why = refusal(&api, next.clone());
    assert!(
        why.contains("Alter and save") && why.contains("1 of 2025-08-01"),
        "{why}"
    );
    let Outcome::Value(first) = api
        .apply_tax_at_source_altered(purchase(1, date!(2025 - 08 - 01), 60))
        .unwrap()
    else {
        panic!("the first bill was refused")
    };
    assert_eq!(
        amount_on(&first, TDS_ANY),
        Some(SignedAmount::cr(rs(1_000)))
    );
    let saved = api.execute(Command::AlterVoucher(first)).unwrap();
    assert!(matches!(saved, Outcome::Value(_)), "{saved:?}");
    assert_eq!(
        amount_on(&applied(&api, next), TDS_ANY),
        Some(SignedAmount::cr(rs(1_000)))
    );
}

#[test]
fn a_bill_dated_before_the_one_that_crossed_the_limit_is_not_passed_over() {
    // derived: 60 lakh on 1 September: 1,000 on 10 lakh. Then 5 lakh dated 1 August: 5 lakh is
    // within the limit on its date. The year is 65 lakh, 15 above, and tax was taken on 10; a
    // bill of 2 lakh took 200 on itself and left 500 out. It names the September bill, which has
    // to be worked again with the August one before it.
    let (_dir, mut api) = tds_file();
    goods_buyer(&mut api);
    let v = applied(&api, purchase(1, date!(2025 - 09 - 01), 60));
    post(&mut api, v);
    let v = applied(&api, purchase(2, date!(2025 - 08 - 01), 5));
    assert_eq!(amount_on(&v, TDS_ANY), None);
    post(&mut api, v);
    let why = refusal(&api, purchase(3, date!(2025 - 10 - 01), 2));
    assert!(
        why.contains("Cancel and enter again") && why.contains("1 of 2025-09-01"),
        "{why}"
    );
}

#[test]
fn tax_taken_before_a_bill_was_cancelled_is_not_taken_twice() {
    // derived: 30 + 30 lakh: the second takes 1,000 on 10 lakh. The first is cancelled; a bill of
    // 25 lakh makes the year 55, 5 above, on which tax was already taken (10 lakh): nothing more
    // is due. 500 was taken.
    let (_dir, mut api) = tds_file();
    goods_buyer(&mut api);
    for (id, on) in [(1, date!(2025 - 08 - 01)), (2, date!(2025 - 09 - 01))] {
        let v = applied(&api, purchase(id, on, 30));
        post(&mut api, v);
    }
    let out = api.execute(Command::CancelVoucher(VoucherId(1))).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let v = applied(&api, purchase(3, date!(2025 - 10 - 01), 25));
    assert_eq!(amount_on(&v, TDS_ANY), None);
}

fn with_ref(mut v: Voucher, kind: BillRefKind, name: &str) -> Voucher {
    for l in v.ledger_lines.iter_mut().filter(|l| l.ledger == BUILDER) {
        l.bills = vec![BillAllocation {
            kind,
            name: name.to_owned(),
            due_date: None,
            credit_days: None,
            amount: l.amount,
        }]
        .into();
    }
    v
}

fn advance(id: u64, on: Date, lakhs: i64) -> Voucher {
    let paid = rs(lakhs * LAKH);
    let v = voucher(
        id,
        BaseVoucherKind::Payment,
        on,
        vec![
            line(BUILDER, SignedAmount::dr(paid)),
            line(BANK, SignedAmount::cr(paid)),
        ],
    );
    let mut v = with_ref(v, BillRefKind::Advance, "A1");
    let details = AdvanceTds {
        nature: TdsNature::PurchaseOfGoods,
        includes_gst: false,
    };
    v.rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    v
}

#[test]
fn an_advance_for_goods_is_paid_while_the_year_is_within_the_limit() {
    // derived: s.194Q(1) deducts at credit or payment, whichever is earlier, on the sum above 50
    // lakh. An advance of 40 lakh is within it: no tax, the bank pays 40 lakh. A bill of 20 lakh
    // not set against it makes 60: 0.1% of 10 lakh = 1,000. The bill of 40 lakh set against the
    // advance adds nothing to the year: 60 lakh, tax taken on 10, none more. An advance of 60
    // lakh instead is taxed on 10: 1,000, and the bank pays 59,99,000 (round s111; refused
    // until then).
    let (_dir, mut api) = tds_file();
    goods_buyer(&mut api);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    let mut party = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let altered = api.execute(Command::AlterLedger(party)).unwrap();
    assert!(matches!(altered, Outcome::Value(_)), "{altered:?}");

    let above = applied(&api, advance(1, date!(2025 - 08 - 01), 60));
    assert_eq!(
        amount_on(&above, BANK),
        Some(SignedAmount::cr(rs(59 * LAKH + 99_000)))
    );

    let paid = applied(&api, advance(1, date!(2025 - 08 - 01), 40));
    assert_eq!(
        amount_on(&paid, BANK),
        Some(SignedAmount::cr(rs(40 * LAKH)))
    );
    assert_eq!(
        stored_tds_working(&paid).unwrap().unwrap().status,
        DeductionStatus::BelowThreshold
    );
    post(&mut api, paid);
    let other = with_ref(
        purchase(2, date!(2025 - 09 - 01), 20),
        BillRefKind::New,
        "B-2",
    );
    let other = applied(&api, other);
    assert_eq!(
        amount_on(&other, TDS_ANY),
        Some(SignedAmount::cr(rs(1_000)))
    );
    post(&mut api, other);
    let billed = purchase(3, date!(2025 - 10 - 01), 40);
    let billed = applied(&api, with_ref(billed, BillRefKind::Against, "A1"));
    assert_eq!(amount_on(&billed, TDS_ANY), None);
}
