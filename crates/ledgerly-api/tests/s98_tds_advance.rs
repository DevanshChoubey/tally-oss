//! S98: TDS on an advance payment (a payment to a deductee party with an Advance reference).
//!
//! Provenance: `derived`, by hand in each test from the Income-tax Act 1961 s.194C as it stands
//! (`wm.incometaxindia.gov.in/w/section-194c`): tax is deducted "at the time of credit of such
//! sum ... or at the time of payment thereof ..., whichever is earlier" (sub-section (1)); a
//! firm is deducted from at two per cent; no deduction on one sum of Rs 30,000 or less, and none
//! while the year's sums stay at Rs 1,00,000 or less (sub-section (5) and its proviso). The
//! 2025 Act's s.393(1)(c) has the same timing words. Figures are in rupees.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature, TdsWorking};
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, SignedAmount};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

/// Turns bill-wise tracking on for `id` so the engine takes bill references on it.
fn make_bill_wise(api: &mut Api, id: LedgerId) {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        other @ Outcome::Unsupported(_) => panic!("{other:?}"),
    };
    let mut master = books.masters.ledgers.get(&id).unwrap().clone();
    master.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let result = api.execute(Command::AlterLedger(master));
    assert!(matches!(result, Ok(Outcome::Value(_))), "{result:?}");
}

/// A payment of `rupees` to the builder from the bank, all of it an Advance reference `name`,
/// for `nature`.
fn advance(id: u64, on: Date, rupees: i64, name: &str, includes_gst: bool) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(rs(rupees)));
    party.bills = vec![BillAllocation {
        kind: BillRefKind::Advance,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(rs(rupees)),
    }]
    .into();
    let mut v = voucher(
        id,
        BaseVoucherKind::Payment,
        on,
        vec![party, line(BANK, SignedAmount::cr(rs(rupees)))],
    );
    let details = AdvanceTds {
        nature: TdsNature::Contractor,
        includes_gst,
    };
    v.rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    v
}

fn value(outcome: Outcome<Voucher>) -> Voucher {
    match outcome {
        Outcome::Value(v) => v,
        other @ Outcome::Unsupported(_) => panic!("{other:?}"),
    }
}

fn worked(v: &Voucher) -> TdsWorking {
    stored_tds_working(v).unwrap().unwrap()
}

#[test]
fn an_advance_takes_its_tax_at_payment() {
    // derived: 50,000 > 30,000 (single sum), so tax at 2% = 1,000.00; the party stays debited
    // with the 50,000 paid; the bank is credited 50,000 - 1,000 = 49,000 and the TDS ledger 1,000.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 50_000, "A1", false))
            .unwrap(),
    );
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::dr(rs(50_000))));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(49_000))));
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
    let working = worked(&v);
    assert_eq!(working.base, rs(50_000));
    assert_eq!(working.total_tax, rs(1_000));
    assert_eq!(working.status, DeductionStatus::Deducted);
    post(&mut api, v);
}

#[test]
fn an_advance_within_both_limits_takes_no_tax() {
    // derived: 20,000 is not above 30,000 (single sum) and the year's sums, 20,000, are not above
    // 1,00,000, so nothing is deducted.
    let (_dir, api) = tds_file();
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 20_000, "A1", false))
            .unwrap(),
    );
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(20_000))));
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
    assert_eq!(worked(&v).status, DeductionStatus::BelowThreshold);
}

#[test]
fn an_advance_that_crosses_the_year_limit_catches_up_the_earlier_bills() {
    // derived: bills of 25,000 (1 Jun) and 25,000 (1 Jul) are each within 30,000 and together
    // 50,000 within 1,00,000: no tax. The advance of 55,000 (1 Aug) takes the year's sums to
    // 1,05,000, above 1,00,000, so the proviso taxes the whole: 2% of 55,000 = 1,100 on the
    // advance, 500 on each earlier bill, 2,100 in all (2% of 1,05,000). The bank is credited
    // 55,000 - 2,100 = 52,900.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    for (id, on) in [(1, date!(2025 - 06 - 01)), (2, date!(2025 - 07 - 01))] {
        let bill = applied(&api, journal(id, on, CONTRACT, BUILDER, 25_000));
        post(&mut api, bill);
    }
    let v = value(
        api.apply_tax_at_source(advance(3, date!(2025 - 08 - 01), 55_000, "A1", false))
            .unwrap(),
    );
    let working = worked(&v);
    assert_eq!(working.tax_on_bill, rs(1_100));
    let caught: Vec<_> = working.catch_up.iter().map(|c| c.tax).collect();
    assert_eq!(caught, vec![rs(500), rs(500)]);
    assert_eq!(working.total_tax, rs(2_100));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(52_900))));
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(2_100)))
    );
    post(&mut api, v);
}

#[test]
fn an_advance_that_includes_gst_is_refused_naming_the_payment() {
    let (_dir, api) = tds_file();
    match api
        .apply_tax_at_source(advance(7, date!(2025 - 08 - 01), 50_000, "A1", true))
        .unwrap()
    {
        Outcome::Unsupported(u) => {
            assert!(u.what.contains("GST"), "{u:?}");
            assert!(u.what.contains('7'), "{u:?}");
        }
        other @ Outcome::Value(_) => panic!("{other:?}"),
    }
}

#[test]
fn a_bill_is_refused_while_an_advance_to_the_party_is_in_the_books() {
    // The advance is taxed (1,000.00). A bill that took its full 50,000 would be taxed again, so
    // it is refused naming both vouchers until the bill's use of the advance is worked out.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 50_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, v);
    let bill = journal(2, date!(2025 - 08 - 10), CONTRACT, BUILDER, 50_000);
    match api.apply_tax_at_source(bill).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.what.contains("advance 1"), "{u:?}");
            assert!(u.what.contains("bill (2)"), "{u:?}");
        }
        other @ Outcome::Value(_) => panic!("{other:?}"),
    }
}

#[test]
fn the_advance_is_dated_once_in_the_deductions_and_the_return() {
    // derived: one deduction of 1,000.00 on 1 Aug 2025 (quarter 2 of 2025-26), on a base of
    // 50,000.00; it is pending until a challan covers it.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 50_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, v);
    let Outcome::Value(pending) = api.pending_deductions(TaxKind::Tds).unwrap() else {
        panic!("pending unsupported")
    };
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].date, date!(2025 - 08 - 01));
    assert_eq!(pending[0].deducted, rs(1_000));
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(data.deductees.len(), 1);
    assert_eq!(data.deductees[0].amount, rs(50_000));
    assert_eq!(data.deductees[0].tax, rs(1_000));
    assert_eq!(data.deductees[0].date, date!(2025 - 08 - 01));
}

#[test]
fn an_altered_advance_opens_as_typed_and_gives_the_same_tax_back() {
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 50_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, v.clone());
    let typed = value(api.tax_at_source_alteration(v.id).unwrap());
    assert_eq!(amount_on(&typed, BANK), Some(SignedAmount::cr(rs(50_000))));
    assert_eq!(amount_on(&typed, TDS_CONTRACT), None);
    assert!(typed.rare.extra.get(ADVANCE_TDS_KEY).is_some());
    let again = value(api.apply_tax_at_source_altered(typed).unwrap());
    assert_eq!(amount_on(&again, BANK), Some(SignedAmount::cr(rs(49_000))));
    assert_eq!(
        amount_on(&again, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
}
