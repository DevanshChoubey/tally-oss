//! S72 tests: `unpaid_bills::reavailing_of`, the credit re-availed under CGST Rule 37(2) that the
//! 180-day working reports next to the reversal.
//!
//! Provenance: `derived`, by hand, from the texts in `s68_reavail_and_annual.rs` (CGST Rules 2017
//! r.37(1), (2) and (4) as substituted w.e.f. 1.10.2022, read on CBIC's tax information portal on
//! 2026-12-18) and s.16(2) second proviso. The invoice is that file's: 10 January 2026, value with
//! tax 1,18,000.00 with 18,000.00 integrated tax, so the 180th day is 9 July 2026 and a monthly
//! filer reverses in August 2026. The sums are `rule37_reversal`'s and `rule37_reavail`'s; these
//! tests only check what the working takes from them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Outcome, Paise, Period};
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_conditions::{ReturnCycle, UnpaidInvoice};
use ledgerly_gst::unpaid_bills::{Reavailing, reavailing_of};
use time::macros::date;

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn invoice(payments: Vec<(time::Date, i64)>) -> UnpaidInvoice {
    UnpaidInvoice {
        invoice_date: date!(2026 - 01 - 10),
        payable: Paise::new(11_800_000),
        deemed_paid: Paise::ZERO,
        payments: payments
            .into_iter()
            .map(|(d, p)| (d, Paise::new(p)))
            .collect(),
        itc: igst(1_800_000),
        reverse_charge: false,
    }
}

fn august() -> Period {
    Period::new(date!(2026 - 08 - 01), date!(2026 - 08 - 31)).unwrap()
}

fn value(r: Option<Outcome<Reavailing>>) -> Reavailing {
    match r {
        Some(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

#[test]
fn paid_late_in_full_gives_back_all_of_the_reversal() {
    // Nothing paid by 9 Jul 2026: 18,000.00 reversed in August 2026 (Rule 37(1)). Paid in full on
    // 20 Sep 2026: 18,000.00 x 1,18,000.00 / 1,18,000.00 = 18,000.00 re-availed (Rule 37(2)), the
    // earliest return September 2026, nothing left reversed.
    let inv = invoice(vec![(date!(2026 - 09 - 20), 11_800_000)]);
    let r = value(reavailing_of(&inv, Some(ReturnCycle::Monthly)).unwrap());
    assert_eq!(r.reversal.tax_period, august());
    assert_eq!(r.reversal.reversal, igst(1_800_000));
    assert_eq!(r.claims.claims.len(), 1);
    assert_eq!(r.claims.claims[0].payment_date, date!(2026 - 09 - 20));
    assert_eq!(r.claims.claims[0].credit, igst(1_800_000));
    assert_eq!(
        r.claims.claims[0].earliest_period,
        Period::new(date!(2026 - 09 - 01), date!(2026 - 09 - 30)).unwrap()
    );
    assert_eq!(r.claims.total, igst(1_800_000));
    assert_eq!(r.claims.still_reversed, Gstr3bTaxAmounts::default());
}

#[test]
fn paid_late_in_two_parts_has_a_claim_for_each() {
    // Reversal 18,000.00. 29,500.00 (a quarter of 1,18,000.00) on 20 Oct 2026 re-avails
    // 18,000.00 / 4 = 4,500.00; the other 88,500.00 on 15 Nov 2026 re-avails 18,000.00 x 3 / 4 =
    // 13,500.00. Together 18,000.00, nothing left.
    let inv = invoice(vec![
        (date!(2026 - 11 - 15), 8_850_000),
        (date!(2026 - 10 - 20), 2_950_000),
    ]);
    let r = value(reavailing_of(&inv, Some(ReturnCycle::Monthly)).unwrap());
    let credits: Vec<_> = r.claims.claims.iter().map(|c| c.credit).collect();
    assert_eq!(credits, [igst(450_000), igst(1_350_000)]);
    assert_eq!(r.claims.claims[0].payment_date, date!(2026 - 10 - 20));
    assert_eq!(r.claims.total, igst(1_800_000));
    assert_eq!(r.claims.still_reversed, Gstr3bTaxAmounts::default());
}

#[test]
fn partly_paid_before_and_after_the_180th_day() {
    // 59,000.00 (half) on 1 Mar 2026 is in time: unpaid 59,000.00, reversal 9,000.00 in August
    // 2026, not 18,000.00. Another 29,500.00 on 20 Oct 2026 re-avails 18,000.00 x 29,500.00 /
    // 1,18,000.00 = 4,500.00; 4,500.00 stays reversed. The in-time payment is not re-availed.
    let inv = invoice(vec![
        (date!(2026 - 03 - 01), 5_900_000),
        (date!(2026 - 10 - 20), 2_950_000),
    ]);
    let r = value(reavailing_of(&inv, Some(ReturnCycle::Monthly)).unwrap());
    assert_eq!(r.reversal.reversal, igst(900_000));
    assert_eq!(r.claims.claims.len(), 1);
    assert_eq!(r.claims.total, igst(450_000));
    assert_eq!(r.claims.still_reversed, igst(450_000));
}

#[test]
fn a_payment_on_the_180th_day_is_in_time_and_gives_nothing_back() {
    // 9 Jul 2026 is the 180th day (10 Jan 2026 + 180 days; General Clauses Act 1897 s.9(1): the
    // invoice day is left out). Paid in full that day, nothing is reversed and nothing re-availed.
    let inv = invoice(vec![(date!(2026 - 07 - 09), 11_800_000)]);
    assert_eq!(
        reavailing_of(&inv, Some(ReturnCycle::Monthly)).unwrap(),
        None
    );
    // The day after is late: the whole 18,000.00 was reversed and comes back.
    let late = invoice(vec![(date!(2026 - 07 - 10), 11_800_000)]);
    let r = value(reavailing_of(&late, Some(ReturnCycle::Monthly)).unwrap());
    assert_eq!(r.claims.total, igst(1_800_000));
}

#[test]
fn nothing_paid_late_is_as_before() {
    // No payment, or only a payment in time: no part for the bill.
    for payments in [
        vec![],
        vec![(date!(2026 - 03 - 01), 5_900_000)],
        vec![(date!(2026 - 06 - 01), 11_800_000)],
    ] {
        let inv = invoice(payments);
        assert_eq!(
            reavailing_of(&inv, Some(ReturnCycle::Monthly)).unwrap(),
            None
        );
        assert_eq!(reavailing_of(&inv, None).unwrap(), None);
    }
}

#[test]
fn with_no_filing_frequency_a_late_payment_is_unsupported_with_the_reason() {
    // Something was reversed (nothing paid in 180 days) whatever the frequency, so the late
    // payment re-avails, but the return that carried the reversal is not known: Unsupported.
    let inv = invoice(vec![(date!(2026 - 09 - 20), 11_800_000)]);
    match reavailing_of(&inv, None).unwrap() {
        Some(Outcome::Unsupported(u)) => {
            assert!(u.reason.contains("filing frequency"), "{u:?}");
        }
        other => panic!("{other:?}"),
    }
    // Paid in full within the 180 days and again later: nothing was reversed, so no part.
    let inv = invoice(vec![
        (date!(2026 - 06 - 01), 11_800_000),
        (date!(2026 - 09 - 20), 100_000),
    ]);
    assert_eq!(reavailing_of(&inv, None).unwrap(), None);
}

#[test]
fn a_quarterly_filer_reverses_and_re_avails_by_quarter() {
    // 180th day 9 Jul 2026: the reversal is in October to December 2026. Paid in full on 20 Sep
    // 2026 (a month before): the earliest return is that quarter, the reversal's.
    let inv = invoice(vec![(date!(2026 - 09 - 20), 11_800_000)]);
    let r = value(reavailing_of(&inv, Some(ReturnCycle::Quarterly)).unwrap());
    let q = Period::new(date!(2026 - 10 - 01), date!(2026 - 12 - 31)).unwrap();
    assert_eq!(r.reversal.tax_period, q);
    assert_eq!(r.claims.claims[0].earliest_period, q);
}
