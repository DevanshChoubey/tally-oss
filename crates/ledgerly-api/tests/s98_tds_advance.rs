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

// ---- The bill that uses the advance ----

/// A bill of `rupees` (before GST) on the contract ledger, credited to the builder with these
/// references: kind, name and amount in rupees.
fn bill_with(id: u64, on: Date, rupees: i64, refs: &[(BillRefKind, &str, i64)]) -> Voucher {
    let mut v = journal(id, on, CONTRACT, BUILDER, rupees);
    let allocations: Vec<BillAllocation> = refs
        .iter()
        .map(|(kind, name, amount)| BillAllocation {
            kind: *kind,
            name: (*name).to_owned(),
            due_date: None,
            credit_days: None,
            amount: SignedAmount::cr(rs(*amount)),
        })
        .collect();
    v.ledger_lines[1].bills = allocations.into();
    v
}

fn credit_and_new(v: &Voucher) -> (SignedAmount, Option<SignedAmount>) {
    let party = v.ledger_lines.iter().find(|l| l.ledger == BUILDER).unwrap();
    let new = party
        .bills
        .iter()
        .find(|b| b.kind == BillRefKind::New)
        .map(|b| b.amount);
    (party.amount, new)
}

/// A company with the 50,000 advance `A1` of 1 Aug 2025 posted (tax 1,000.00).
fn with_advance() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 50_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, v);
    (dir, api)
}

#[test]
fn a_bill_equal_to_its_taxed_advance_takes_no_second_tax() {
    // derived: the advance of 50,000 was taxed 2% = 1,000.00 on 1 Aug. The bill of 50,000 is set
    // wholly against it: the whole sum was taxed once, so the bill deducts 2% of (50,000 -
    // 50,000) = 0, and the party's credit stays 50,000.
    let (_dir, mut api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::cr(rs(50_000))));
    let working = worked(&v);
    assert_eq!(working.total_tax, rs(0));
    assert_eq!(working.advance_cover.len(), 1);
    assert!(working.advance_cover[0].taxed);
    post(&mut api, v);
}

#[test]
fn a_bill_larger_than_its_advance_deducts_on_the_rest_only() {
    // derived: bill 80,000 against the taxed advance 50,000 (1,000.00 deducted): the rest is
    // 30,000, 2% = 600.00. The advance and the rest add up to 1,600.00 = 2% of 80,000. The
    // party's credit is 80,000 - 600 = 79,400, taken off the new reference (30,000 - 600).
    let (_dir, mut api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        80_000,
        &[
            (BillRefKind::Against, "A1", 50_000),
            (BillRefKind::New, "INV-2", 30_000),
        ],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(600))));
    let (credit, new) = credit_and_new(&v);
    assert_eq!(credit, SignedAmount::cr(rs(79_400)));
    assert_eq!(new, Some(SignedAmount::cr(rs(29_400))));
    assert_eq!(worked(&v).base, rs(30_000));
    post(&mut api, v);
}

#[test]
fn two_bills_on_one_advance_deduct_on_what_the_advance_did_not_pay() {
    // derived: advance 1,00,000 taxed 2,000. Bill 1 of 60,000 wholly against it: 0. Bill 2 of
    // 70,000 against 40,000 of it and 30,000 new: 2% of 30,000 = 600. Together 2,600 = 2% of the
    // 1,30,000 of bills. The year's sums counted once: bill 2 70,000 + bill 1 60,000 = 1,30,000.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let adv = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 100_000, "A1", false))
            .unwrap(),
    );
    assert_eq!(worked(&adv).total_tax, rs(2_000));
    post(&mut api, adv);
    let first = bill_with(
        2,
        date!(2025 - 08 - 05),
        60_000,
        &[(BillRefKind::Against, "A1", 60_000)],
    );
    let first = value(api.apply_tax_at_source(first).unwrap());
    assert_eq!(worked(&first).total_tax, rs(0));
    post(&mut api, first);
    let second = bill_with(
        3,
        date!(2025 - 08 - 10),
        70_000,
        &[
            (BillRefKind::Against, "A1", 40_000),
            (BillRefKind::New, "INV-3", 30_000),
        ],
    );
    let second = value(api.apply_tax_at_source(second).unwrap());
    let working = worked(&second);
    assert_eq!(working.total_tax, rs(600));
    assert_eq!(working.year_total, rs(130_000));
    post(&mut api, second);
}

#[test]
fn one_bill_against_two_advances_deducts_on_the_rest_only() {
    // derived: advance A1 40,000 on 1 Aug: 2% = 800. Advance A2 35,000 on 5 Aug (above 30,000):
    // 700. Bill of 1,00,000 against 40,000 + 35,000 and 25,000 new: 2% of 25,000 = 500.
    // 800 + 700 + 500 = 2,000 = 2% of 1,00,000.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    for (id, on, rupees, name) in [
        (1, date!(2025 - 08 - 01), 40_000, "A1"),
        (2, date!(2025 - 08 - 05), 35_000, "A2"),
    ] {
        let v = value(
            api.apply_tax_at_source(advance(id, on, rupees, name, false))
                .unwrap(),
        );
        post(&mut api, v);
    }
    let bill = bill_with(
        3,
        date!(2025 - 08 - 10),
        100_000,
        &[
            (BillRefKind::Against, "A1", 40_000),
            (BillRefKind::Against, "A2", 35_000),
            (BillRefKind::New, "INV-3", 25_000),
        ],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(worked(&v).total_tax, rs(500));
    assert_eq!(worked(&v).advance_cover.len(), 2);
}

#[test]
fn a_bill_that_alone_crosses_the_limit_takes_the_tax_on_the_part_of_an_untaxed_advance_too() {
    // derived: advance 20,000 (within 30,000 and 1,00,000: no tax). Bill 1,00,000 against it
    // and 80,000 new: the bill is above 30,000, so the whole 1,00,000 is taxed, the advance's
    // 20,000 included (it was not taxed before): 2% = 2,000.00.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let adv = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 20_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, adv);
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        100_000,
        &[
            (BillRefKind::Against, "A1", 20_000),
            (BillRefKind::New, "INV-2", 80_000),
        ],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(worked(&v).total_tax, rs(2_000));
    let (credit, new) = credit_and_new(&v);
    assert_eq!(credit, SignedAmount::cr(rs(98_000)));
    assert_eq!(new, Some(SignedAmount::cr(rs(78_000))));
    post(&mut api, v);
}

fn refused_text(outcome: Outcome<Voucher>) -> String {
    match outcome {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        other @ Outcome::Value(_) => panic!("{other:?}"),
    }
}

#[test]
fn a_bill_with_nothing_tying_it_to_an_open_advance_is_refused_naming_both() {
    let (_dir, api) = with_advance();
    let bill = journal(2, date!(2025 - 08 - 10), CONTRACT, BUILDER, 50_000);
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("bill 2"), "{text}");
    assert!(text.contains("advance 1"), "{text}");
    assert!(text.contains("Agst Ref"), "{text}");
}

#[test]
fn a_bill_after_the_advance_is_used_up_is_taxed_as_any_bill() {
    // derived: the advance 50,000 is wholly used by bill 2. Bill 3 of 40,000 (above 30,000) is
    // taxed 2% = 800.00 on its own sum; the year's sums 50,000 + 40,000 are within 1,00,000.
    let (_dir, mut api) = with_advance();
    let first = bill_with(
        2,
        date!(2025 - 08 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    let first = value(api.apply_tax_at_source(first).unwrap());
    post(&mut api, first);
    let later = journal(3, date!(2025 - 08 - 20), CONTRACT, BUILDER, 40_000);
    let v = value(api.apply_tax_at_source(later).unwrap());
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(800))));
    assert_eq!(worked(&v).year_total, rs(90_000));
}

#[test]
fn more_set_against_an_advance_than_it_paid_is_refused() {
    let (_dir, api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        60_000,
        &[(BillRefKind::Against, "A1", 60_000)],
    );
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("more is set against advance 1"), "{text}");
}

#[test]
fn a_bill_in_another_year_than_its_advance_is_refused() {
    // The advance is of 1 Aug 2025; a bill of 10 Apr 2026 is in 2026-27, where the year's
    // sums start again and the 2025 Act governs: how the advance counts there is not worked out.
    let (_dir, api) = with_advance();
    let bill = bill_with(
        2,
        date!(2026 - 04 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("another financial year"), "{text}");
}

#[test]
fn a_bill_set_against_more_than_its_amount_before_gst_is_refused() {
    // The advance is 45,000; the bill's expense line is 40,000 and its GST line 7,200, so the
    // party is credited 47,200. Setting 45,000 against the advance takes more than the 40,000
    // tax is worked on: whether the advance paid GST is not settled, so the bill is refused.
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let adv = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 45_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, adv);
    let mut bill = voucher(
        2,
        BaseVoucherKind::Journal,
        date!(2025 - 08 - 10),
        vec![
            line(CONTRACT, SignedAmount::dr(rs(40_000))),
            line(IGST, SignedAmount::dr(rs(7_200))),
            line(BUILDER, SignedAmount::cr(rs(47_200))),
        ],
    );
    bill.ledger_lines[2].bills = [
        (BillRefKind::Against, "A1", 45_000),
        (BillRefKind::New, "INV-2", 2_200),
    ]
    .iter()
    .map(|(kind, name, amount)| BillAllocation {
        kind: *kind,
        name: (*name).to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(rs(*amount)),
    })
    .collect::<Vec<_>>()
    .into();
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("amount before GST"), "{text}");
}

#[test]
fn a_refund_against_the_advance_is_refused_naming_it() {
    // The party returns the advance: a receipt crediting it Against reference A1. The tax
    // deducted on the advance would be left as it was, so the receipt is refused.
    let (_dir, api) = with_advance();
    let mut party = line(BUILDER, SignedAmount::cr(rs(50_000)));
    party.bills = vec![BillAllocation {
        kind: BillRefKind::Against,
        name: "A1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(rs(50_000)),
    }]
    .into();
    let refund = voucher(
        2,
        BaseVoucherKind::Receipt,
        date!(2025 - 08 - 20),
        vec![line(BANK, SignedAmount::dr(rs(50_000))), party],
    );
    let text = refused_text(api.apply_tax_at_source(refund).unwrap());
    assert!(text.contains("advance A1"), "{text}");
}
