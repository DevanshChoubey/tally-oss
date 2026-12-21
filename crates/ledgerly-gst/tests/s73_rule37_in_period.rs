//! S73 tests: `rule37_period::rule37_in_period_of`, the Rule 37(1) reversal of table 4(B)(2) and
//! the reclaim information of one GSTR-3B return, over hand-built 180-day workings.
//!
//! Provenance: `derived`, by hand.
//! * CBIC Circular 170/02/2022-GST para 4.3 C (read 2026-12-20, gstcouncil.gov.in): a reversal
//!   "on account of rule 37 of CGST Rules (non-payment of consideration to supplier within 180
//!   days)" goes in Table 4(B)(2); the credit may be "reclaimed in Table 4(A)(5)" and is "also
//!   shown in Table 4(D)(1)".
//! * Rule 37(1) (CGST Rules 2017, substituted w.e.f. 1.10.2022): the reversal is in "FORM
//!   GSTR-3B for the tax period immediately following the period of one hundred and eighty
//!   days". The rows below carry that tax period as given. An invoice of 20 Nov 2026 has its
//!   180th day on 19 May 2027 (10 days to 30 Nov, 31 Dec, 31 Jan, 28 Feb, 31 Mar, 30 Apr = 161,
//!   plus 19), so a monthly filer reverses in June 2027.
//! * An invoice of 10 Oct 2026 has its 180th day on 8 Apr 2027 (21 + 30 + 31 + 31 + 28 + 31 = 172
//!   to 31 Mar, plus 8), so its return is May 2027: it cannot fall in June 2027.
//! * An invoice of 5 Jan 2027 has its 180th day on 4 Jul 2027 (26 + 28 + 31 + 30 + 31 + 30 = 176
//!   to 30 Jun, plus 4), in the quarter July to September, so a quarterly filer reverses in
//!   October to December 2027: it cannot fall in July to September.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Gstin, Outcome, Paise, Period, VoucherId};
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_conditions::{ReavailedCredit, ReturnCycle, Rule37Reavail, UnpaidReversal};
use ledgerly_gst::rule37_period::rule37_in_period_of;
use ledgerly_gst::unpaid_bills::{
    BillStatus, ReavailedBill, Reavailing, UnpaidBill, UnpaidBillsWorking,
};
use time::macros::date;

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn period(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn june() -> Period {
    period(date!(2027 - 06 - 01), date!(2027 - 06 - 30))
}

fn july() -> Period {
    period(date!(2027 - 07 - 01), date!(2027 - 07 - 31))
}

fn working(
    cycle: Option<ReturnCycle>,
    today: Date,
    bills: Vec<UnpaidBill>,
    reavailed: Vec<ReavailedBill>,
) -> UnpaidBillsWorking {
    UnpaidBillsWorking {
        gstin: Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap(),
        today,
        cycle,
        bills,
        reavailed,
        paid_in_time: 0,
    }
}

fn bill(id: u64, invoice: Option<Date>, status: Outcome<BillStatus>) -> UnpaidBill {
    UnpaidBill {
        voucher: VoucherId(id),
        supplier: None,
        invoice: None,
        invoice_date: invoice,
        payable: None,
        credit: Gstr3bTaxAmounts::default(),
        credit_latest_by: Outcome::unsupported("test", "not used"),
        credit_after_revocation: Outcome::Value(None),
        status,
    }
}

fn due(id: u64, invoice: Date, tax_period: Period, reversal: i64) -> UnpaidBill {
    bill(
        id,
        Some(invoice),
        Outcome::Value(BillStatus::Due(UnpaidReversal {
            tax_period,
            unpaid: Paise::new(1),
            reversal: igst(reversal),
        })),
    )
}

fn broken(id: u64, invoice: Option<Date>) -> UnpaidBill {
    bill(
        id,
        invoice,
        Outcome::unsupported("the 180-day rule", "a payment cannot be tied to the bill"),
    )
}

fn reversed(w: &UnpaidBillsWorking, p: Period) -> Outcome<Gstr3bTaxAmounts> {
    rule37_in_period_of(w, p).unwrap().reversed
}

fn reclaimable(w: &UnpaidBillsWorking, p: Period) -> Outcome<Gstr3bTaxAmounts> {
    rule37_in_period_of(w, p).unwrap().reclaimable
}

#[test]
fn a_month_with_two_reversals_adds_them_per_head() {
    // 11,520.00 + 18,000.00 = 29,520.00 integrated tax = 2,952,000 paise. The July reversal and
    // the bill still running on 30 Jun 2027 are other returns' (Rule 37(1)).
    let running = Outcome::Value(BillStatus::Running {
        unpaid: Paise::new(1),
        day_180: date!(2027 - 07 - 02),
        reversal_in: Outcome::Value(july()),
    });
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        vec![
            due(1, date!(2026 - 11 - 08), june(), 1_152_000),
            due(2, date!(2026 - 11 - 20), june(), 1_800_000),
            due(3, date!(2026 - 12 - 20), july(), 700_000),
            bill(4, Some(date!(2027 - 01 - 03)), running),
        ],
        Vec::new(),
    );
    assert_eq!(reversed(&w, june()), Outcome::Value(igst(2_952_000)));
}

#[test]
fn a_month_with_no_such_bill_is_nil() {
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        vec![due(3, date!(2026 - 12 - 20), july(), 700_000)],
        Vec::new(),
    );
    assert_eq!(
        reversed(&w, june()),
        Outcome::Value(Gstr3bTaxAmounts::default())
    );
}

#[test]
fn a_bill_that_cannot_be_worked_out_and_could_fall_in_the_month_blocks_it() {
    // Invoice 20 Nov 2026: 180th day 19 May 2027, return June 2027. The bill cannot be told, so
    // the other bill's 18,000.00 is not given as the total.
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        vec![
            due(1, date!(2026 - 11 - 08), june(), 1_800_000),
            broken(2, Some(date!(2026 - 11 - 20))),
        ],
        Vec::new(),
    );
    match reversed(&w, june()) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("voucher 2"), "{u:?}");
            assert!(u.reason.contains("cannot be tied"), "{u:?}");
        }
        Outcome::Value(v) => panic!("a partial sum was given: {v:?}"),
    }
}

#[test]
fn a_bill_with_no_invoice_date_cannot_be_placed_so_it_blocks() {
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        vec![broken(2, None)],
        Vec::new(),
    );
    assert!(matches!(reversed(&w, june()), Outcome::Unsupported(_)));
}

#[test]
fn a_bill_that_cannot_fall_in_the_month_does_not_block_it() {
    // Invoice 10 Oct 2026: 180th day 8 Apr 2027, return May 2027, not June.
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        vec![
            due(1, date!(2026 - 11 - 08), june(), 1_152_000),
            broken(2, Some(date!(2026 - 10 - 10))),
        ],
        Vec::new(),
    );
    assert_eq!(reversed(&w, june()), Outcome::Value(igst(1_152_000)));
}

#[test]
fn with_no_filing_frequency_both_parts_are_unsupported() {
    let w = working(
        None,
        date!(2027 - 06 - 30),
        vec![due(1, date!(2026 - 11 - 08), june(), 1_152_000)],
        Vec::new(),
    );
    for part in [reversed(&w, june()), reclaimable(&w, june())] {
        match part {
            Outcome::Unsupported(u) => assert!(u.reason.contains("filing frequency"), "{u:?}"),
            Outcome::Value(v) => panic!("{v:?}"),
        }
    }
}

#[test]
fn a_quarterly_filer_has_the_reversals_of_the_quarter() {
    // Return period July to September 2027. Two reversals of that quarter: 1,000.00 + 500.00 =
    // 1,50,000 paise. A reversal of the next quarter is not in it. A broken bill of 5 Jan 2027
    // (180th day 4 Jul 2027, return October to December) cannot fall in the quarter.
    let q2 = period(date!(2027 - 07 - 01), date!(2027 - 09 - 30));
    let q3 = period(date!(2027 - 10 - 01), date!(2027 - 12 - 31));
    let w = working(
        Some(ReturnCycle::Quarterly),
        date!(2027 - 09 - 30),
        vec![
            due(1, date!(2026 - 12 - 20), q2, 100_000),
            due(2, date!(2026 - 11 - 20), q2, 50_000),
            due(3, date!(2027 - 01 - 05), q3, 900_000),
            broken(4, Some(date!(2027 - 01 - 05))),
        ],
        Vec::new(),
    );
    assert_eq!(reversed(&w, q2), Outcome::Value(igst(150_000)));
}

fn reavailed(id: u64, claims: Vec<(Date, Period, i64)>) -> ReavailedBill {
    let total: i64 = claims.iter().map(|c| c.2).sum();
    ReavailedBill {
        voucher: VoucherId(id),
        supplier: None,
        invoice: None,
        invoice_date: None,
        payable: None,
        credit: Gstr3bTaxAmounts::default(),
        reavailing: Outcome::Value(Reavailing {
            reversal: UnpaidReversal {
                tax_period: june(),
                unpaid: Paise::new(1),
                reversal: igst(total),
            },
            claims: Rule37Reavail {
                claims: claims
                    .into_iter()
                    .map(|(d, p, c)| ReavailedCredit {
                        payment_date: d,
                        payment_counted: Paise::new(1),
                        earliest_period: p,
                        credit: igst(c),
                    })
                    .collect(),
                total: igst(total),
                still_reversed: Gstr3bTaxAmounts::default(),
            },
        }),
    }
}

#[test]
fn the_reclaim_counts_the_claims_whose_earliest_return_is_this_one_or_earlier() {
    // KP/2231 as in the s72 sample test: 4,608.00 (payment 25 Jun, earliest June) and 6,912.00
    // (payment 12 Jul, earliest July). Seen from the June return only the first can be claimed:
    // 460,800 paise; from July both: 460,800 + 691,200 = 1,152,000.
    let rows = vec![reavailed(
        1,
        vec![
            (date!(2027 - 06 - 25), june(), 460_800),
            (date!(2027 - 07 - 12), july(), 691_200),
        ],
    )];
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        Vec::new(),
        rows.clone(),
    );
    assert_eq!(reclaimable(&w, june()), Outcome::Value(igst(460_800)));
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 07 - 31),
        Vec::new(),
        rows,
    );
    assert_eq!(reclaimable(&w, july()), Outcome::Value(igst(1_152_000)));
}

#[test]
fn a_reclaim_that_cannot_be_worked_out_refuses_the_total() {
    let mut row = reavailed(1, vec![(date!(2027 - 06 - 25), june(), 460_800)]);
    row.reavailing = Outcome::unsupported("re-availing", "a share is not whole paise");
    let w = working(
        Some(ReturnCycle::Monthly),
        date!(2027 - 06 - 30),
        Vec::new(),
        vec![row],
    );
    assert!(matches!(reclaimable(&w, june()), Outcome::Unsupported(_)));
    // The reversal of the same period is not blocked by it.
    assert!(matches!(reversed(&w, june()), Outcome::Value(_)));
}

#[test]
fn the_set_off_uses_the_credit_left_after_the_reversal_of_the_same_return() {
    // Credit 10,000.00 IGST and 500.00 CGST, 4(B)(2) of 3,000.00 IGST: the credit that can pay
    // tax is 7,000.00 IGST and 500.00 CGST (Circular 170/02/2022-GST para 4.3 C and D: the net
    // credit is 4(A) - 4(B)).
    let credit = Gstr3bTaxAmounts {
        integrated: Paise::new(1_000_000),
        central: Paise::new(50_000),
        ..Gstr3bTaxAmounts::default()
    };
    let left = ledgerly_gst::setoff::credit_after_reversal(credit, igst(300_000)).unwrap();
    assert_eq!(
        left,
        Outcome::Value(Gstr3bTaxAmounts {
            integrated: Paise::new(700_000),
            central: Paise::new(50_000),
            ..Gstr3bTaxAmounts::default()
        })
    );
}

#[test]
fn a_reversal_over_the_credit_is_refused_not_clipped() {
    let left = ledgerly_gst::setoff::credit_after_reversal(igst(100_000), igst(300_000)).unwrap();
    assert!(matches!(left, Outcome::Unsupported(_)), "{left:?}");
}

#[test]
fn table_4c_after_the_reversal_is_4a_less_4b1_less_4b2() {
    use ledgerly_gst::gstr3b::ItcTable4;
    // 4(A)(5) 10,000.00 - 4(B)(1) 1,000.00 = 9,000.00 before 4(B)(2); 4(B)(2) of 3,000.00 gives
    // 6,000.00. With 4(B)(2) not worked out there is no 4(C) after it.
    let mut t = ItcTable4 {
        reverse_charge: Gstr3bTaxAmounts::default(),
        all_other: igst(1_000_000),
        reversed_permanently: igst(100_000),
        net_before_4b2: igst(900_000),
        reversed_other: Gstr3bTaxAmounts::default(),
        reclaimed: Gstr3bTaxAmounts::default(),
        ineligible_other: Gstr3bTaxAmounts::default(),
        reversed_rule_37: Outcome::Value(igst(300_000)),
        reclaimable: Outcome::Value(Gstr3bTaxAmounts::default()),
    };
    assert_eq!(t.net().unwrap(), Outcome::Value(igst(600_000)));
    t.reversed_rule_37 = Outcome::unsupported("GSTR-3B table 4(B)(2)", "test");
    assert!(matches!(t.net().unwrap(), Outcome::Unsupported(_)));
    t.reversed_rule_37 = Outcome::Value(igst(1_000_000));
    assert!(matches!(t.net().unwrap(), Outcome::Unsupported(_)));
}
