//! A year of TDS and TCS in the books of round s111, tax year 2026-27: sums worked by hand or
//! printed by ICAI, written down before the engine was run.
//!
//! Provenance, read 2026-12-25: `[TDS26]` ICAI, Direct Tax Laws, chapter 13, tax year 2026-27,
//! <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf> (the Act as amended by the Finance
//! Act 2026). Whether tax is collected on the GST in the price of scrap is not said there; the
//! Act's words "amount payable by the buyer" are followed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::voucher::stored_tds_working;
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::BaseVoucherKind;
use s25_tds_fixture::*;
use time::macros::date;

#[test]
fn icai_illustration_9_through_the_books_and_the_statement() {
    // observed in [TDS26] illustration 9: payments of 20,000, 15,000, 25,000, 25,000 and 17,000
    // to one contractor: tax "on the whole amount of 1,02,000 from the last payment"; 2% = 2,040,
    // so the last bill leaves 14,960 to pay.
    let (_dir, mut api) = tds_file();
    for (id, on, rupees) in [
        (1, date!(2026 - 05 - 05), 20_000),
        (2, date!(2026 - 06 - 06), 15_000),
        (3, date!(2026 - 08 - 08), 25_000),
        (4, date!(2026 - 12 - 10), 25_000),
    ] {
        let v = applied(&api, journal(id, on, CONTRACT, BUILDER, rupees));
        assert_eq!(amount_on(&v, TDS_CONTRACT), None, "bill {id}");
        post(&mut api, v);
    }
    let last = applied(
        &api,
        journal(5, date!(2027 - 01 - 29), CONTRACT, BUILDER, 17_000),
    );
    assert_eq!(
        amount_on(&last, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(2_040)))
    );
    assert_eq!(
        amount_on(&last, BUILDER),
        Some(SignedAmount::cr(rs(14_960)))
    );
    post(&mut api, last);
    // [TDS26] rule 218 and 219: due on 7 February 2027; Form 140 for the quarter to 31 March.
    let o = match api
        .tds_outstandings(TaxKind::Tds, date!(2027 - 02 - 10))
        .unwrap()
    {
        Outcome::Value(o) => o,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(o.total_pending, rs(2_040));
    assert!(o.rows.iter().all(|r| r.overdue_days == Some(3)));
    let q4 = match api.quarterly_return(TaxKind::Tds, 2026, 4).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(q4.form, "Form 140");
    assert_eq!(
        (q4.from, q4.to),
        (date!(2027 - 01 - 01), date!(2027 - 03 - 31))
    );
}

#[test]
fn tax_is_not_deducted_on_gst_shown_apart() {
    // [TDS26] 13.4 (after CBDT Circular 23/2017): GST "indicated separately" is outside the sum.
    // A fee of 60,000 with 10,800 of GST, no PAN: 20% of 60,000 = 12,000; 58,800 is left to pay.
    let (_dir, api) = tds_file();
    let mut v = journal(
        1,
        date!(2026 - 07 - 01),
        PROFESSIONAL,
        CONSULTANT_NO_PAN,
        60_000,
    );
    v.push_ledger_line(line(IGST, SignedAmount::dr(rs(10_800))));
    for l in &mut v.ledger_lines {
        if l.ledger == CONSULTANT_NO_PAN {
            l.amount = SignedAmount::cr(rs(70_800));
        }
    }
    let v = applied(&api, v);
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!((w.base, w.total_tax), (rs(60_000), rs(12_000)));
    assert_eq!(
        amount_on(&v, CONSULTANT_NO_PAN),
        Some(SignedAmount::cr(rs(58_800)))
    );
}

#[test]
fn scrap_is_two_per_cent_from_april_2026() {
    // [TDS26] 13.4: scrap 2%. 1,00,000 + IGST 18,000 payable by the buyer: 1% = 1,180 on 31 March
    // 2026 and 2% = 2,360 on 1 April 2026.
    let (_dir, api) = tds_file();
    for (on, tax) in [
        (date!(2026 - 03 - 31), 1_180),
        (date!(2026 - 04 - 01), 2_360),
    ] {
        let mut v = voucher(
            1,
            BaseVoucherKind::Sales,
            on,
            vec![
                line(SCRAP_BUYER, SignedAmount::dr(rs(1_18_000))),
                line(SCRAP_SALES, SignedAmount::cr(rs(1_00_000))),
                line(IGST, SignedAmount::cr(rs(18_000))),
            ],
        );
        v.party = Some(SCRAP_BUYER);
        let v = match api.apply_tcs(v).unwrap() {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        assert_eq!(amount_on(&v, TCS_ANY), Some(SignedAmount::cr(rs(tax))));
        assert_eq!(
            amount_on(&v, SCRAP_BUYER),
            Some(SignedAmount::dr(rs(1_18_000 + tax)))
        );
    }
}
