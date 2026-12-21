//! S110: a bill smaller than the tax it carries, because it is the one that crosses the year's
//! limit.
//!
//! Provenance: `derived`, by hand in each test from `ledgerly-tds/src/pack.rs` for 2025-26:
//! s.194C contracts, 2% for a firm (20% without a PAN, s.206AA), above Rs 30,000 for one sum or
//! Rs 1,00,000 for the year, on the whole of the year's sums once crossed. Shah Builders is a firm
//! with a PAN, Rao Consultants a firm without one.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_core::{LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BillAllocation, BillRefKind, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

/// Four contracts of 25,000: 1,00,000 for the year, not above the limit.
fn at_the_limit(party: LedgerId) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    for (id, on) in [
        (1, date!(2025 - 05 - 01)),
        (2, date!(2025 - 06 - 01)),
        (3, date!(2025 - 07 - 01)),
        (4, date!(2025 - 08 - 01)),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, party, 25_000));
        assert_eq!(amount_on(&v, TDS_CONTRACT), None);
        post(&mut api, v);
    }
    (dir, api)
}

fn with_bills(mut v: Voucher, party: LedgerId, bills: Vec<BillAllocation>) -> Voucher {
    v.ledger_lines
        .iter_mut()
        .find(|l| l.ledger == party)
        .unwrap()
        .bills = bills.into();
    v
}

fn new_ref(name: &str, paise: i64) -> BillAllocation {
    BillAllocation {
        kind: BillRefKind::New,
        name: name.to_owned(),
        amount: SignedAmount::cr(Paise::new(paise)),
        due_date: None,
        credit_days: None,
    }
}

#[test]
fn the_party_owes_the_tax_the_bill_does_not_cover() {
    // derived: the year is 1,00,001, above 1,00,000. Without a PAN 20%: on the bill of 1.00,
    // 0.20; on the four earlier ones, 4 x 5,000 = 20,000. Tax 20,000.20. The party's credit of
    // 1.00 becomes a debit of 20,000.20 - 1.00 = 19,999.20, on its one bill reference too.
    let (_dir, mut api) = at_the_limit(CONSULTANT_NO_PAN);
    let typed = journal(5, date!(2025 - 09 - 01), CONTRACT, CONSULTANT_NO_PAN, 1);
    let v = applied(&api, typed.clone());
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(SignedAmount::cr(Paise::new(2_000_020)))
    );
    let owed = SignedAmount::dr(Paise::new(1_999_920));
    assert_eq!(amount_on(&v, CONSULTANT_NO_PAN), Some(owed));
    let billed = applied(
        &api,
        with_bills(typed.clone(), CONSULTANT_NO_PAN, vec![new_ref("B-5", 100)]),
    );
    let line = billed
        .ledger_lines
        .iter()
        .find(|l| l.ledger == CONSULTANT_NO_PAN)
        .unwrap();
    assert_eq!(line.amount, owed);
    assert_eq!(line.bills[0].amount, owed);
    // Worked again as it stands, it comes to the same; it can be saved, and opens for alteration
    // as it was typed.
    assert_eq!(applied(&api, v.clone()), v);
    post(&mut api, v);
    assert_eq!(
        api.tax_at_source_alteration(VoucherId(5)).unwrap(),
        Outcome::Value(typed)
    );
}

#[test]
fn the_party_changes_sides_where_the_tax_passes_the_bill() {
    // derived: with a PAN 2%. The earlier 1,00,000 carries 2,000; a bill of B carries 0.02 B.
    // 2,000 + 0.02 B = B at B = 2,000 / 0.98 = 2,040.816..., so no whole rupee bill is equal; at
    // 2,041 the tax is 2,000 + 40.82 = 2,040.82 and the party keeps 0.18; at 2,040 it is
    // 2,040.80 and the party owes 0.80.
    let (_dir, api) = at_the_limit(BUILDER);
    let on = date!(2025 - 09 - 01);
    let v = applied(&api, journal(5, on, CONTRACT, BUILDER, 2_041));
    assert_eq!(
        amount_on(&v, BUILDER),
        Some(SignedAmount::cr(Paise::new(18)))
    );
    let v = applied(&api, journal(5, on, CONTRACT, BUILDER, 2_040));
    assert_eq!(
        amount_on(&v, BUILDER),
        Some(SignedAmount::dr(Paise::new(80)))
    );
}

#[test]
fn several_references_smaller_than_the_tax_are_refused_with_advice() {
    let (_dir, api) = at_the_limit(CONSULTANT_NO_PAN);
    let v = with_bills(
        journal(5, date!(2025 - 09 - 01), CONTRACT, CONSULTANT_NO_PAN, 1),
        CONSULTANT_NO_PAN,
        vec![new_ref("B-5", 50), new_ref("B-6", 50)],
    );
    match api.apply_tds(v).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("one New Ref for the whole"), "{u:?}");
        }
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
    }
}
