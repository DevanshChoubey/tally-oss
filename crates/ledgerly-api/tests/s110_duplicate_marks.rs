//! Round s110: duplicating a voucher that carries tax at source, or that pays it.
//!
//! provenance: derived. A duplicate is a new voucher with the first one's lines
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-20). s.194C taxes a firm at 2%
//! of a bill above 30,000 or of the year's above 1,00,000, so each bill's tax is its own.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_core::{Outcome, SignedAmount, VoucherId};
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn a_copy_of_a_taxed_bill_starts_before_the_tax_and_takes_its_own() {
    // derived: 35,000 in August: 700, the party gets 34,300. The copy dated September starts from
    // the bill as typed, 35,000 to the party, and takes 700 of its own.
    let (_dir, mut api) = tds_file();
    let typed = journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000);
    let bill = applied(&api, typed.clone());
    post(&mut api, bill);
    let copy = api
        .duplicate_voucher(VoucherId(1), Some(date!(2025 - 09 - 01)))
        .unwrap();
    let Outcome::Value(copy) = copy else {
        panic!("not copied: {copy:?}")
    };
    assert_eq!(copy.ledger_lines, typed.ledger_lines);
    assert!(copy.rare.extra.is_empty());
    let saved = applied(&api, copy);
    assert_eq!(
        amount_on(&saved, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(700)))
    );
    assert_eq!(
        amount_on(&saved, BUILDER),
        Some(SignedAmount::cr(rs(34_300)))
    );
}

#[test]
fn a_tax_payment_is_not_copied_with_the_deductions_it_paid() {
    // derived: 700 deducted and paid. A copy that kept the challan paid the same 700 again: 700
    // less 1,400 left minus 700 pending on the bill.
    let (_dir, mut api) = tds_file();
    let bill = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, bill);
    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!("no draft")
    };
    post(&mut api, payment);
    match api.duplicate_voucher(VoucherId(2), None).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("a payment of TDS or TCS"), "{}", u.reason);
        }
        Outcome::Value(v) => panic!("copied: {v:?}"),
    }
}

#[test]
fn a_copy_leaves_the_days_of_the_first_supply_behind() {
    // derived: MSMED Act s.15 counts the days to pay from the day of acceptance. A copy dated in
    // September that kept a bill's acceptance of 3 August had its last day to pay on 18 August,
    // before it was billed. Its date of supply, which places the tax, is its own too.
    let (_dir, mut api) = tds_file();
    let mut bill = journal(1, date!(2025 - 08 - 01), PROFESSIONAL, BUILDER, 1_000);
    bill.rare.acceptance_date = Some(date!(2025 - 08 - 03));
    bill.rare.supply_date = Some(date!(2025 - 07 - 30));
    post(&mut api, bill);
    let copy = api
        .duplicate_voucher(VoucherId(1), Some(date!(2025 - 09 - 01)))
        .unwrap();
    let Outcome::Value(copy) = copy else {
        panic!("not copied: {copy:?}")
    };
    assert_eq!(copy.rare.acceptance_date, None);
    assert_eq!(copy.rare.supply_date, None);
}
