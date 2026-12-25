//! S111: an advance for goods that takes the year past fifty lakh rupees.
//!
//! Provenance: `derived` by hand in each test from 1961 s.194Q(1) (0.1 per cent "of such sum
//! exceeding fifty lakh rupees" in the year, by a buyer, at credit or payment, whichever is
//! earlier; cited in `s110_tds_goods.rs`). An advance is taxed at its payment (CBDT Circular 13/2021
//! as ICAI gives it, resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, 13.68, read 2026-12-25), and
//! a sum is counted once, at the earlier of the two. Amounts are in lakhs of rupees.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Outcome, Paise, SignedAmount};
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

/// A bill of `lakhs` credited on these references.
fn bill(id: u64, on: Date, lakhs: i64, refs: &[(BillRefKind, &str, i64)]) -> Voucher {
    let mut v = purchase(id, on, lakhs);
    for l in v.ledger_lines.iter_mut().filter(|l| l.ledger == BUILDER) {
        l.bills = refs
            .iter()
            .map(|(kind, name, part)| BillAllocation {
                kind: *kind,
                name: (*name).to_owned(),
                due_date: None,
                credit_days: None,
                amount: SignedAmount::cr(rs(part * LAKH)),
            })
            .collect::<Vec<_>>()
            .into();
    }
    v
}

/// A buyer whose party keeps bill-wise details, with an advance of 60 lakh posted on 1 August.
///
/// derived: 60 - 50 = 10 lakh above the limit, 0.1% = 1,000; the bank pays 59,99,000.
fn with_advance() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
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
    let v = save(&mut api, advance(1, date!(2025 - 08 - 01), 60));
    assert_eq!(tax(&v), rs(1_000));
    assert_eq!(
        amount_on(&v, BANK),
        Some(SignedAmount::cr(rs(59 * LAKH + 99_000)))
    );
    (dir, api)
}

fn save(api: &mut Api, v: Voucher) -> Voucher {
    let v = applied(api, v);
    post(api, v.clone());
    v
}

fn tax(v: &Voucher) -> Paise {
    stored_tds_working(v).unwrap().unwrap().total_tax
}

#[test]
fn a_bill_the_advance_paid_whole_adds_no_tax_and_the_next_owes_its_own() {
    // derived: the bill of 60 is the advance's 60: the year stays 60, 10 above and 10 taxed. A
    // further 5 makes 65: 15 above, 10 taxed, 5 left: 500.
    let (_dir, mut api) = with_advance();
    let v = save(
        &mut api,
        bill(
            2,
            date!(2025 - 09 - 01),
            60,
            &[(BillRefKind::Against, "A1", 60)],
        ),
    );
    assert_eq!(tax(&v), rs(0));
    let v = save(
        &mut api,
        bill(3, date!(2025 - 10 - 01), 5, &[(BillRefKind::New, "B-3", 5)]),
    );
    assert_eq!(tax(&v), rs(500));
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!(w.year_total, rs(65 * LAKH));
}

#[test]
fn a_larger_bill_owes_the_tax_on_what_the_advance_did_not_pay() {
    // derived: 80 against the 60 and 20 new: the year is 80, 30 above, 10 taxed at the advance,
    // 20 left: 2,000. 1,000 + 2,000 = 0.1% of 30 lakh. The bill's own sum in the working is the 20
    // the advance did not pay, so the two rows add up to 80.
    let (_dir, mut api) = with_advance();
    let v = save(
        &mut api,
        bill(
            2,
            date!(2025 - 09 - 01),
            80,
            &[
                (BillRefKind::Against, "A1", 60),
                (BillRefKind::New, "B-2", 20),
            ],
        ),
    );
    assert_eq!(tax(&v), rs(2_000));
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!((w.base, w.taxed), (rs(20 * LAKH), Some(rs(20 * LAKH))));
    assert_eq!(
        amount_on(&v, BUILDER),
        Some(SignedAmount::cr(rs(80 * LAKH - 2_000)))
    );
}

#[test]
fn a_bill_beside_the_open_advance_and_one_using_half_of_it() {
    // derived: 5 not set against the advance: the year is 65, 15 above, 10 taxed: 500. Then 30
    // against half of the advance: the year stays 60 + 5 = 65, and all 15 are taxed: nil.
    let (_dir, mut api) = with_advance();
    let v = save(
        &mut api,
        bill(2, date!(2025 - 09 - 01), 5, &[(BillRefKind::New, "B-2", 5)]),
    );
    assert_eq!(tax(&v), rs(500));
    let v = save(
        &mut api,
        bill(
            3,
            date!(2025 - 10 - 01),
            30,
            &[(BillRefKind::Against, "A1", 30)],
        ),
    );
    assert_eq!(tax(&v), rs(0));
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!(w.year_total, rs(65 * LAKH));
}

#[test]
fn the_advance_and_the_bill_are_rows_that_add_up_to_the_purchases() {
    // derived: the advance's row is 60 lakh with 1,000 and the bill's 20 lakh with 2,000.
    let (_dir, mut api) = with_advance();
    save(
        &mut api,
        bill(
            2,
            date!(2025 - 09 - 01),
            80,
            &[
                (BillRefKind::Against, "A1", 60),
                (BillRefKind::New, "B-2", 20),
            ],
        ),
    );
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("return unsupported")
    };
    let rows: Vec<_> = data.deductees.iter().map(|d| (d.amount, d.tax)).collect();
    assert_eq!(
        rows,
        vec![(rs(60 * LAKH), rs(1_000)), (rs(20 * LAKH), rs(2_000))]
    );
}
