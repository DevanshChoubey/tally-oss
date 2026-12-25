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
use ledgerly_core::{Date, LedgerId, Outcome, SignedAmount, VoucherId};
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
        let name = format!("INV-{id}");
        let bill = bill_with(id, on, 25_000, &[(BillRefKind::New, &name, 25_000)]);
        let bill = applied(&api, bill);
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
            // Saving works the tax out again, so a deduction typed by hand would be refused too.
            assert!(!u.reason.contains("by hand"), "{u:?}");
            assert!(u.reason.contains("bill first"), "{u:?}");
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

/// A company with the 50,000 advance `A1` of 15 Mar 2026 (2025-26) posted (tax 1,000.00).
fn with_march_advance() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let v = value(
        api.apply_tax_at_source(advance(1, date!(2026 - 03 - 15), 50_000, "A1", false))
            .unwrap(),
    );
    assert_eq!(worked(&v).total_tax, rs(1_000));
    post(&mut api, v);
    (dir, api)
}

#[test]
fn a_bill_of_the_next_year_on_an_advance_counts_the_same_either_way() {
    // derived: the advance of 15 Mar 2026 was taxed 2% = 1,000.00 in 2025-26. The bill of
    // 10 Apr 2026 (2026-27) is 1,00,000: 50,000 against the advance and 50,000 new.
    // Counted: the bill is above 30,000 on its own, so tax 2% of (1,00,000 - 50,000) = 1,000.00.
    // Left out: the new year's sum is 50,000, above 30,000, so 2% of 50,000 = 1,000.00. Both
    // readings agree, so the bill deducts 1,000.00.
    let (_dir, api) = with_march_advance();
    let bill = bill_with(
        2,
        date!(2026 - 04 - 10),
        100_000,
        &[
            (BillRefKind::Against, "A1", 50_000),
            (BillRefKind::New, "INV-2", 50_000),
        ],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(worked(&v).total_tax, rs(1_000));
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
}

#[test]
fn a_bill_wholly_on_an_advance_of_the_year_before_takes_no_tax() {
    // derived: the whole 50,000 was taxed with the advance (1,000.00). Counted, the tax on
    // (50,000 - 50,000) is nil; left out, nothing is left in the new year: nil both ways.
    let (_dir, api) = with_march_advance();
    let bill = bill_with(
        2,
        date!(2026 - 04 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(worked(&v).total_tax, rs(0));
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
}

#[test]
fn a_bill_of_the_next_year_whose_tax_depends_on_the_advance_counting_is_refused() {
    // derived: bill 60,000 on 10 Apr 2026: 50,000 against the advance of 15 Mar 2026 (taxed) and
    // 10,000 new. Counted: 60,000 is above 30,000, so 2% of the 10,000 not covered = 200.00.
    // Left out: the new year's sum is 10,000, within 30,000 and 1,00,000: nil. The two differ, so
    // the bill is refused naming it.
    let (_dir, api) = with_march_advance();
    let bill = bill_with(
        2,
        date!(2026 - 04 - 10),
        60_000,
        &[
            (BillRefKind::Against, "A1", 50_000),
            (BillRefKind::New, "INV-2", 10_000),
        ],
    );
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("bill 2"), "{text}");
    assert!(text.contains("earlier year"), "{text}");
}

#[test]
fn an_open_advance_of_the_year_before_does_not_stop_a_bill_that_is_not_set_against_it() {
    // derived: the advance of 15 Mar 2026 is open and is not in 2026-27's sums. A bill of
    // 40,000 with only a New reference is above 30,000: 2% = 800.00, the year's sum 40,000.
    let (_dir, api) = with_march_advance();
    let bill = bill_with(
        2,
        date!(2026 - 04 - 10),
        40_000,
        &[(BillRefKind::New, "INV-2", 40_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    let working = worked(&v);
    assert_eq!(working.total_tax, rs(800));
    assert_eq!(working.year_total, rs(40_000));
    assert_eq!(working.open_advances.len(), 1);
}

#[test]
fn a_bill_not_set_against_an_open_advance_is_taxed_in_full_and_names_the_advance() {
    // derived: advance A1 50,000 taxed 1,000.00 and still open. Bill 2 of 40,000, its credit a New
    // reference only, so it is not set against A1: 40,000 > 30,000, 2% = 800.00, the credit
    // 40,000 - 800 = 39,200. The year's sums are the advance 50,000 and the bill 40,000 = 90,000.
    let (_dir, mut api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        40_000,
        &[(BillRefKind::New, "INV-2", 40_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(amount_on(&v, TDS_CONTRACT), Some(SignedAmount::cr(rs(800))));
    let (credit, new) = credit_and_new(&v);
    assert_eq!(credit, SignedAmount::cr(rs(39_200)));
    assert_eq!(new, Some(SignedAmount::cr(rs(39_200))));
    let working = worked(&v);
    assert_eq!(working.year_total, rs(90_000));
    assert_eq!(working.advance_cover.len(), 0);
    assert_eq!(working.open_advances.len(), 1);
    assert_eq!(working.open_advances[0].name, "A1");
    assert_eq!(working.open_advances[0].amount, rs(50_000));
    post(&mut api, v);
}

#[test]
fn an_open_untaxed_advance_counts_as_its_own_sum_and_is_caught_up() {
    // derived: advance A1 20,000 (no tax: within 30,000 and 1,00,000), open. Bill of 85,000, New
    // only: the year's sums are 20,000 + 85,000 = 1,05,000, above 1,00,000, so the proviso taxes
    // the whole: 2% of 85,000 = 1,700.00 on the bill and 2% of 20,000 = 400.00 on the advance,
    // 2,100.00 in all (2% of 1,05,000). The credit is 85,000 - 2,100 = 82,900.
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
        85_000,
        &[(BillRefKind::New, "INV-2", 85_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    let working = worked(&v);
    assert_eq!(working.tax_on_bill, rs(1_700));
    assert_eq!(working.total_tax, rs(2_100));
    assert_eq!(credit_and_new(&v).0, SignedAmount::cr(rs(82_900)));
    assert_eq!(working.open_advances[0].amount, rs(20_000));
}

#[test]
fn a_bill_whose_credit_has_an_on_account_part_is_refused_beside_an_open_advance() {
    let (_dir, api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        40_000,
        &[(BillRefKind::OnAccount, "", 40_000)],
    );
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("advance 1"), "{text}");
    assert!(text.contains("On Account"), "{text}");
}

/// A company with advance A1 of 40,000 (1 Aug 2025, tax 800.00) and a second advance with the
/// same reference, 20,000 on 5 Aug (no tax: within the limits).
fn with_two_advances_of_one_reference() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    for (id, on, rupees) in [
        (1, date!(2025 - 08 - 01), 40_000),
        (2, date!(2025 - 08 - 05), 20_000),
    ] {
        let v = value(
            api.apply_tax_at_source(advance(id, on, rupees, "A1", false))
                .unwrap(),
        );
        post(&mut api, v);
    }
    (dir, api)
}

#[test]
fn two_open_advances_with_one_reference_do_not_stop_a_bill_that_names_neither() {
    // derived: advance 1 of 40,000 taxed 800.00, advance 2 of 20,000 untaxed, both open. Bill 3 of
    // 35,000 with a New reference only: above 30,000 on its own, 2% = 700.00; the year's sums
    // 40,000 + 20,000 + 35,000 = 95,000 are within 1,00,000, so nothing is caught up.
    let (_dir, api) = with_two_advances_of_one_reference();
    let bill = bill_with(
        3,
        date!(2025 - 08 - 10),
        35_000,
        &[(BillRefKind::New, "INV-3", 35_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    let working = worked(&v);
    assert_eq!(working.total_tax, rs(700));
    assert_eq!(working.open_advances.len(), 2);
}

#[test]
fn a_bill_that_names_a_reference_two_advances_carry_is_refused() {
    let (_dir, api) = with_two_advances_of_one_reference();
    let bill = bill_with(
        3,
        date!(2025 - 08 - 10),
        35_000,
        &[
            (BillRefKind::Against, "A1", 10_000),
            (BillRefKind::New, "INV-3", 25_000),
        ],
    );
    let text = refused_text(api.apply_tax_at_source(bill).unwrap());
    assert!(text.contains("advances 1, 2"), "{text}");
    assert!(text.contains("share the reference A1"), "{text}");
    assert!(text.contains("cannot be told"), "{text}");
}

#[test]
fn two_bills_on_one_day_count_each_other_the_same_way() {
    // derived: advance 1,00,000 taxed 2,000. Bill 2 (10 Aug) of 60,000 wholly against it: nil.
    // Bill 3 (also 10 Aug) of 70,000: 40,000 against it and 30,000 new: 2% of 30,000 = 600.00,
    // the year's sums 1,30,000. Bill 2 worked again with bill 3 in the books (same date) is
    // nil too and sees the same year's sums, 1,30,000: the order is the one `earlier_credits`
    // uses (every voucher dated on or before the voucher's own date).
    let (_dir, mut api) = tds_file();
    make_bill_wise(&mut api, BUILDER);
    let adv = value(
        api.apply_tax_at_source(advance(1, date!(2025 - 08 - 01), 100_000, "A1", false))
            .unwrap(),
    );
    post(&mut api, adv);
    let first = bill_with(
        2,
        date!(2025 - 08 - 10),
        60_000,
        &[(BillRefKind::Against, "A1", 60_000)],
    );
    let first_done = value(api.apply_tax_at_source(first.clone()).unwrap());
    post(&mut api, first_done);
    let second = bill_with(
        3,
        date!(2025 - 08 - 10),
        70_000,
        &[
            (BillRefKind::Against, "A1", 40_000),
            (BillRefKind::New, "INV-3", 30_000),
        ],
    );
    let second_done = value(api.apply_tax_at_source(second).unwrap());
    assert_eq!(worked(&second_done).total_tax, rs(600));
    assert_eq!(worked(&second_done).year_total, rs(130_000));
    post(&mut api, second_done);
    let Outcome::Value(Some(again)) = api.tds_working(&first).unwrap() else {
        panic!("no working")
    };
    assert_eq!(again.total_tax, rs(0));
    assert_eq!(again.year_total, rs(130_000));
}

#[test]
fn a_bill_wholly_covered_by_a_taxed_advance_adds_no_deduction() {
    // derived: the advance of 50,000 deducted 1,000.00 on 1 Aug. Bill 2 (10 Aug) of 50,000 is
    // wholly against it: nil tax, status deducted, no duty line. The deductions list, the
    // outstanding tax and the quarter's return hold the advance's one row of 1,000.00 only.
    let (_dir, mut api) = with_advance();
    let bill = bill_with(
        2,
        date!(2025 - 08 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    let v = value(api.apply_tax_at_source(bill).unwrap());
    assert_eq!(worked(&v).status, DeductionStatus::Deducted);
    assert_eq!(worked(&v).total_tax, rs(0));
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
    post(&mut api, v);
    let Outcome::Value(pending) = api.pending_deductions(TaxKind::Tds).unwrap() else {
        panic!("pending unsupported")
    };
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].deducted, rs(1_000));
    let Outcome::Value(out) = api
        .tds_outstandings(TaxKind::Tds, date!(2025 - 09 - 30))
        .unwrap()
    else {
        panic!("outstandings unsupported")
    };
    assert_eq!(out.rows.len(), 1);
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("return unsupported")
    };
    assert_eq!(data.deductees.len(), 1);
}

#[test]
fn an_advance_a_bill_is_set_against_cannot_be_cancelled_deleted_or_altered() {
    // The bill of 80,000 is set against the advance 1: its tax was worked with the advance, so
    // each of the three is refused naming the bill.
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
    let done = value(api.apply_tax_at_source(bill).unwrap());
    post(&mut api, done);
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        other @ Outcome::Unsupported(_) => panic!("{other:?}"),
    };
    let stored = books.vouchers.get(&VoucherId(1)).unwrap().clone();
    let mut moved = stored.clone();
    moved.date = date!(2025 - 08 - 02);
    for cmd in [
        Command::CancelVoucher(VoucherId(1)),
        Command::DeleteVoucher(VoucherId(1)),
        Command::AlterVoucher(moved),
    ] {
        match api.execute(cmd).unwrap() {
            Outcome::Unsupported(u) => {
                let text = format!("{} {}", u.what, u.reason);
                assert!(text.contains("bill 2"), "{text}");
                assert!(text.contains("advance 1"), "{text}");
            }
            other @ Outcome::Value(_) => panic!("{other:?}"),
        }
    }
    let text = refused_text(api.tax_at_source_alteration(VoucherId(1)).unwrap());
    assert!(text.contains("bill 2"), "{text}");
    // A change that leaves the advance as it was (its narration) touches no tax and is taken.
    let mut noted = stored;
    noted.narration = "Advance for the site work".into();
    let result = api.execute(Command::AlterVoucher(noted));
    assert!(matches!(result, Ok(Outcome::Value(_))), "{result:?}");
}

#[test]
fn an_advance_no_bill_uses_can_be_cancelled() {
    let (_dir, mut api) = with_advance();
    let result = api.execute(Command::CancelVoucher(VoucherId(1)));
    assert!(matches!(result, Ok(Outcome::Value(_))), "{result:?}");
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
fn a_refund_against_the_advance_is_saved_as_typed_and_its_tax_stands() {
    // The party returns the advance: a receipt crediting it Against reference A1. Round s111: the
    // tax deducted on the advance is still to be paid (2025 Act s.397(3)(a), 1961 s.200(1)), so
    // the receipt takes nothing back and is saved as typed. Until then it was refused.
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
    assert_eq!(
        value(api.apply_tax_at_source(refund.clone()).unwrap()),
        refund
    );
}
