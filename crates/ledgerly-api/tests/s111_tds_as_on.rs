//! Round s111: tax outstanding as on a day does not count a payment made after it.
//!
//! Provenance: `derived`. Contract work by a firm with a PAN: 2% of a bill above Rs 30,000, as in
//! `s25_tds_voucher`. The challan of March is paid in April, so at the year end the tax is still
//! owed and is the balance of the duty ledger in the Trial Balance of 31 March.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::reports::Outstandings;
use ledgerly_core::{Date, Outcome, VoucherId};
use s25_tds_fixture::*;
use time::macros::date;

fn as_on(api: &Api, day: Date) -> Outstandings {
    match api.tds_outstandings(TaxKind::Tds, day).unwrap() {
        Outcome::Value(o) => o,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// derived: bill of Rs 50,000 on 10-2-2027, tax 1,000, paid 5-3-2027. Bill of Rs 40,000 on
/// 10-3-2027, tax 800, paid 20-4-2027. On 28-2 the first is owed, on 31-3 only the second, on
/// 19-4 still, on 20-4 nothing.
#[test]
fn a_challan_paid_after_the_day_leaves_the_tax_outstanding_on_it() {
    let (_dir, mut api) = tds_file();
    let mut pay = |id: u64, on: Date, rupees: i64, from: Date, to: Date, paid: Date| {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, rupees));
        post(&mut api, v);
        let draft = api
            .stat_payment_draft(
                TaxKind::Tds,
                from,
                to,
                &by_neft(BANK),
                paid,
                VoucherId(id + 1),
            )
            .unwrap();
        match draft {
            Outcome::Value(v) => post(&mut api, v),
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    };
    let (feb, mar) = (date!(2027 - 02 - 01), date!(2027 - 03 - 01));
    let (end_feb, end_mar) = (date!(2027 - 02 - 28), date!(2027 - 03 - 31));
    pay(
        1,
        date!(2027 - 02 - 10),
        50_000,
        feb,
        end_feb,
        date!(2027 - 03 - 05),
    );
    pay(
        3,
        date!(2027 - 03 - 10),
        40_000,
        mar,
        end_mar,
        date!(2027 - 04 - 20),
    );
    for (day, owed, rows) in [
        (end_feb, 1_000, 1),
        (end_mar, 800, 1),
        (date!(2027 - 04 - 19), 800, 1),
        (date!(2027 - 04 - 20), 0, 0),
    ] {
        let o = as_on(&api, day);
        assert_eq!((o.total_pending, o.rows.len()), (rs(owed), rows), "{day}");
    }
    // What is left to pay reads every payment, whatever its date: nothing is paid twice.
    let Outcome::Value(left) = api.pending_deductions(TaxKind::Tds).unwrap() else {
        panic!("a list");
    };
    assert_eq!(left.len(), 0);
}
