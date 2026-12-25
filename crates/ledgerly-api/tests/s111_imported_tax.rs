//! Round s111: the TDS and TCS of a voucher saved without a working, as an import saves it, is
//! worked out when asked for, and no line of the voucher changes.
//!
//! Provenance (`derived`): 1961 s.194C, 2% to a firm on a contract above 30,000.00: 50,000.00
//! takes 1,000.00. A file that holds 900.00 is not that. A bill of 20,000.00 is within that limit,
//! and the year's 70,000.00 within 1,00,000.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::DeductionStatus;
use ledgerly_api::tds::voucher::{TDS_WORKING_KEY, stored_tds_working};
use ledgerly_core::{Date, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

/// A bill as a file holds it: `gross` to the builder, `tax` of it on the TDS ledger, which the
/// file lists between the other two lines.
fn imported(id: u64, on: Date, gross: i64, tax: i64) -> Voucher {
    let mut lines = vec![line(CONTRACT, SignedAmount::dr(rs(gross)))];
    if tax > 0 {
        lines.push(line(TDS_CONTRACT, SignedAmount::cr(rs(tax))));
    }
    lines.push(line(BUILDER, SignedAmount::cr(rs(gross - tax))));
    voucher(id, BaseVoucherKind::Journal, on, lines)
}

fn held(api: &Api, id: u64) -> Voucher {
    match api.books().unwrap() {
        Outcome::Value(b) => b.vouchers.get(&VoucherId(id)).unwrap().clone(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn the_working_is_stored_where_the_tax_agrees_and_nothing_else_changes() {
    let (_dir, mut api) = tds_file();
    // Within the limit; 50,000 at 2%.
    post(&mut api, imported(1, date!(2025 - 07 - 01), 20_000, 0));
    post(&mut api, imported(2, date!(2025 - 08 - 01), 50_000, 1_000));
    let before = [held(&api, 1), held(&api, 2)];
    let (from, to) = (date!(2025 - 07 - 01), date!(2025 - 09 - 30));
    let Outcome::Value(found) = api.record_unworked_tax(from, to).unwrap() else {
        panic!("refused")
    };
    assert_eq!(found.recorded, [VoucherId(1), VoucherId(2)]);
    assert_eq!(found.differing, []);
    for (old, id) in before.iter().zip(1..=2) {
        let mut now = held(&api, id);
        assert!(now.rare.extra.remove(TDS_WORKING_KEY).is_some());
        assert_eq!(&now, old, "voucher {id}");
    }
    let within = stored_tds_working(&held(&api, 1)).unwrap().unwrap();
    assert_eq!(within.status, DeductionStatus::BelowThreshold);
    let taxed = stored_tds_working(&held(&api, 2)).unwrap().unwrap();
    assert_eq!((taxed.base, taxed.total_tax), (rs(50_000), rs(1_000)));
    // The return has its row now.
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("refused")
    };
    assert_eq!(data.deductees.len(), 1);
    // Asked for again, there is nothing left to look at.
    let Outcome::Value(again) = api.record_unworked_tax(from, to).unwrap() else {
        panic!("refused")
    };
    assert_eq!((again.recorded.len(), again.differing.len()), (0, 0));
}

#[test]
fn a_tax_that_is_not_as_worked_out_is_named_with_both_and_left() {
    let (_dir, mut api) = tds_file();
    post(&mut api, imported(1, date!(2025 - 09 - 01), 50_000, 900));
    let before = held(&api, 1);
    let Outcome::Value(found) = api
        .record_unworked_tax(date!(2025 - 09 - 01), date!(2025 - 09 - 30))
        .unwrap()
    else {
        panic!("refused")
    };
    assert_eq!(found.recorded, []);
    assert_eq!(found.differing.len(), 1);
    let left = found.differing.first().unwrap();
    assert_eq!(left.voucher, VoucherId(1));
    assert!(left.reason.contains("900.00"), "{}", left.reason);
    assert!(left.reason.contains("1000.00"), "{}", left.reason);
    assert_eq!(held(&api, 1), before);
}

#[test]
fn a_tax_line_with_no_nature_beside_it_is_named_and_a_plain_voucher_is_not() {
    let (_dir, mut api) = tds_file();
    post(
        &mut api,
        voucher(
            1,
            BaseVoucherKind::Journal,
            date!(2025 - 08 - 01),
            vec![
                line(IGST, SignedAmount::dr(rs(500))),
                line(TDS_ANY, SignedAmount::cr(rs(500))),
            ],
        ),
    );
    post(
        &mut api,
        voucher(
            2,
            BaseVoucherKind::Journal,
            date!(2025 - 08 - 02),
            vec![
                line(BANK, SignedAmount::dr(rs(700))),
                line(IGST, SignedAmount::cr(rs(700))),
            ],
        ),
    );
    let Outcome::Value(found) = api
        .record_unworked_tax(date!(2025 - 08 - 01), date!(2025 - 08 - 31))
        .unwrap()
    else {
        panic!("refused")
    };
    assert_eq!(found.recorded, []);
    let named: Vec<VoucherId> = found.differing.iter().map(|v| v.voucher).collect();
    assert_eq!(named, [VoucherId(1)]);
}
