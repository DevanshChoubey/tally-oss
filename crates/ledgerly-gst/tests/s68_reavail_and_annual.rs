//! S68 tests: re-availing credit under CGST Rule 37(2) after a later payment, and the annual
//! recomputation of Rule 42(2).
//!
//! Provenance: `derived`, by hand from the rule texts. Official page
//! taxinformation.cbic.gov.in did not load on 2026-12-18 (certificate error), so the texts are:
//! * Rule 37 as in force from 1.10.2022, read 2026-12-18 on indiacode.ecourtsindia.com
//!   (cgst-rules-2017/rule/37) and gstzen.in: sub-rule (2), on payment "of the amount towards the
//!   value of such supply along with tax payable thereon to the supplier thereof", the person
//!   "shall be entitled to re-avail the input tax credit referred to in sub-rule (1)"; it names
//!   no return or period; sub-rule (4), the s.16(4) limit "shall not apply to a claim for
//!   re-availing". Sub-rule (1) reverses credit "proportionate to the amount not paid".
//! * Rule 42(2) in the GST Council's consolidated CGST Rules as amended up to 1.6.2021 (the
//!   repo's note, read 2026-12-07; amended w.e.f. 1.4.2019 by Notification 16/2019-CT) and gstzen.in
//!   (read 2026-12-18): the credit of sub-rule (1) "shall be calculated finally for the financial
//!   year before the due date for furnishing of the return for the month of September following
//!   the end of the financial year"; an excess of the final D1 + D2 over the monthly total is
//!   reversed "in the month not later than the month of September", with interest "at the rate
//!   specified in sub-section (1) of section 50 for the period starting from the first day of April
//!   of the succeeding financial year till the date of payment"; a shortfall is claimed as credit
//!   "in his return for a month not later than the month of September".
//! * Notification 13/2017-CT (repo note): s.50(1) interest is 18 per cent a year.
//!
//! The 180th day of an invoice of 10 January 2026 is 9 July 2026 (see s23_itc_conditions.rs).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{FinancialYear, Outcome, Paise, Period};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_conditions::{
    AnnualCommonCreditInputs, CommonCreditInputs, ReturnCycle, UnpaidInvoice, rule37_reavail,
    rule42_annual_recomputation,
};
use time::macros::date;

fn igst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn cgst_sgst(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        central: Paise::new(paise),
        state_ut: Paise::new(paise),
        ..Gstr3bTaxAmounts::default()
    }
}

fn period(from: time::Date, to: time::Date) -> Period {
    Period::new(from, to).unwrap()
}

fn invoice(payable: i64, itc: Gstr3bTaxAmounts) -> UnpaidInvoice {
    UnpaidInvoice {
        invoice_date: date!(2026 - 01 - 10),
        payable: Paise::new(payable),
        deemed_paid: Paise::ZERO,
        payments: Vec::new(),
        itc,
        reverse_charge: false,
    }
}

// ---------------------------------------------------------------- Rule 37(2)

#[test]
fn a_full_payment_after_the_reversal_re_avails_all_of_it() {
    // provenance: derived — invoice 10 Jan 2026, 1,18,000 with 18,000 IGST, nothing paid in the
    // 180 days (to 9 July 2026): 18,000 reversed in August 2026. Paid in full on 20 Sep 2026:
    // 18,000 x 1,18,000 / 1,18,000 = 18,000 re-availed, earliest in September 2026, none left.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![(date!(2026 - 09 - 20), Paise::new(11_800_000))];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.claims.len(), 1);
    assert_eq!(out.claims[0].payment_date, date!(2026 - 09 - 20));
    assert_eq!(out.claims[0].payment_counted, Paise::new(11_800_000));
    assert_eq!(
        out.claims[0].earliest_period,
        period(date!(2026 - 09 - 01), date!(2026 - 09 - 30))
    );
    assert_eq!(out.claims[0].credit, igst(1_800_000));
    assert_eq!(out.total, igst(1_800_000));
    assert_eq!(out.still_reversed, Gstr3bTaxAmounts::default());
}

#[test]
fn part_payments_re_avail_in_proportion_and_never_more_than_was_reversed() {
    // provenance: derived — 59,000 paid on 1 March 2026 (in time): unpaid 59,000, reversal half of
    // 18,000 = 9,000. Later: 29,500 on 20 Oct 2026 re-avails 18,000 x 29,500 / 1,18,000 = 4,500
    // (29,500 is a quarter of 1,18,000); 40,000 on 15 Nov 2026 counts only the 29,500 still
    // unpaid, another 4,500. Total 9,000 = the reversal, nothing left; the order of entry in
    // `payments` does not matter.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![
        (date!(2026 - 11 - 15), Paise::new(4_000_000)),
        (date!(2026 - 03 - 01), Paise::new(5_900_000)),
        (date!(2026 - 10 - 20), Paise::new(2_950_000)),
    ];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.claims.len(), 2);
    assert_eq!(out.claims[0].payment_date, date!(2026 - 10 - 20));
    assert_eq!(out.claims[0].payment_counted, Paise::new(2_950_000));
    assert_eq!(out.claims[0].credit, igst(450_000));
    assert_eq!(
        out.claims[0].earliest_period,
        period(date!(2026 - 10 - 01), date!(2026 - 10 - 31))
    );
    assert_eq!(out.claims[1].payment_date, date!(2026 - 11 - 15));
    assert_eq!(out.claims[1].payment_counted, Paise::new(2_950_000));
    assert_eq!(out.claims[1].credit, igst(450_000));
    assert_eq!(out.total, igst(900_000));
    assert_eq!(out.still_reversed, Gstr3bTaxAmounts::default());
}

#[test]
fn a_part_payment_leaves_the_rest_reversed() {
    // provenance: derived — nothing paid in time, so 18,000 is reversed; 29,500 of 1,18,000 paid
    // on 20 Oct 2026 re-avails 4,500; 13,500 stays reversed.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![(date!(2026 - 10 - 20), Paise::new(2_950_000))];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.total, igst(450_000));
    assert_eq!(out.still_reversed, igst(1_350_000));
}

#[test]
fn a_payment_before_the_reversal_period_waits_for_that_period() {
    // provenance: derived — the 180 days end on 9 July 2026 and the reversal is in August 2026. A
    // payment on 20 July 2026 comes after the 180 days (so the reversal is the whole 18,000) but
    // there is nothing to re-avail before August's GSTR-3B reverses it: earliest period August.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![(date!(2026 - 07 - 20), Paise::new(11_800_000))];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(
        out.claims[0].earliest_period,
        period(date!(2026 - 08 - 01), date!(2026 - 08 - 31))
    );
    assert_eq!(out.total, igst(1_800_000));
}

#[test]
fn a_payment_within_the_180_days_is_in_the_reversal_not_a_re_availing() {
    // provenance: derived — paid in full on 9 July 2026, the 180th day: in time, nothing is
    // reversed, so nothing is re-availed.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![(date!(2026 - 07 - 09), Paise::new(11_800_000))];
    let out = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap();
    let Outcome::Value(out) = out else {
        panic!("expected a value");
    };
    assert!(out.claims.is_empty());
    assert_eq!(out.total, Gstr3bTaxAmounts::default());
    assert_eq!(out.still_reversed, Gstr3bTaxAmounts::default());
}

#[test]
fn a_quarterly_filer_re_avails_in_the_quarter_of_the_payment() {
    // provenance: derived — as above, 180th day 9 July 2026, the reversal is in the quarter
    // October-December 2026. Paid in full on 15 Jan 2027: the quarter January-March 2027 is
    // later than that, so it is the earliest.
    let mut inv = invoice(11_800_000, igst(1_800_000));
    inv.payments = vec![(date!(2027 - 01 - 15), Paise::new(11_800_000))];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Quarterly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(
        out.claims[0].earliest_period,
        period(date!(2027 - 01 - 01), date!(2027 - 03 - 31))
    );
}

#[test]
fn each_tax_head_is_re_availed_in_proportion() {
    // provenance: derived — CGST 9,000 and SGST 9,000 on 1,18,000, nothing paid in time (18,000
    // reversed in all); 59,000 (half) paid on 20 Oct 2026 re-avails 4,500 of each.
    let mut inv = invoice(11_800_000, cgst_sgst(900_000));
    inv.payments = vec![(date!(2026 - 10 - 20), Paise::new(5_900_000))];
    let Outcome::Value(out) = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.total, cgst_sgst(450_000));
    assert_eq!(out.still_reversed, cgst_sgst(450_000));
}

#[test]
fn a_share_that_is_not_a_whole_number_of_paise_is_unsupported() {
    // provenance: derived — 3 rupees payable, 1 rupee of IGST, nothing paid in time: the
    // reversal is the whole 100 paise; a later payment of 1 paise re-avails 100 x 1 / 300 paise,
    // not a whole number, and the rule gives no rounding.
    let mut inv = invoice(300, igst(100));
    inv.payments = vec![(date!(2026 - 10 - 20), Paise::new(1))];
    let out = rule37_reavail(&inv, ReturnCycle::Monthly).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)));
}

#[test]
fn reverse_charge_and_pre_october_2022_invoices_re_avail_nothing_or_stay_unsupported() {
    // provenance: derived — reverse charge is outside Rule 37(1), so nothing was reversed; an
    // invoice of 10 Jan 2022 has its 180 days end before 1.10.2022, where the reversal itself is
    // Unsupported (GSTR-2 text), so the re-availing is too.
    let mut rc = invoice(11_800_000, igst(1_800_000));
    rc.reverse_charge = true;
    rc.payments = vec![(date!(2026 - 10 - 20), Paise::new(11_800_000))];
    let Outcome::Value(out) = rule37_reavail(&rc, ReturnCycle::Monthly).unwrap() else {
        panic!("expected a value");
    };
    assert!(out.claims.is_empty());

    let mut old = invoice(11_800_000, igst(1_800_000));
    old.invoice_date = date!(2022 - 01 - 10);
    old.payments = vec![(date!(2022 - 12 - 20), Paise::new(11_800_000))];
    let out = rule37_reavail(&old, ReturnCycle::Monthly).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)));
}

// ---------------------------------------------------------------- Rule 42(2)

fn year_inputs() -> CommonCreditInputs {
    // T 1,00,000; T2 10,000; T4 50,000: C1 = 90,000, C2 = 40,000. E/F = 2,50,000 / 10,00,000 = 1/4.
    CommonCreditInputs {
        total: igst(10_000_000),
        non_business: Gstr3bTaxAmounts::default(),
        exempt: igst(1_000_000),
        blocked: Gstr3bTaxAmounts::default(),
        taxable_only: igst(5_000_000),
        exempt_turnover: Paise::new(25_000_000),
        total_turnover: Paise::new(100_000_000),
        common_partly_non_business: false,
        last_period_turnover: None,
    }
}

fn annual(monthly: Gstr3bTaxAmounts) -> AnnualCommonCreditInputs {
    AnnualCommonCreditInputs {
        financial_year: FinancialYear::april(2024).unwrap(),
        year: year_inputs(),
        monthly_reversals: monthly,
        construction_services_para_5b: false,
        cycle: ReturnCycle::Monthly,
    }
}

#[test]
fn an_excess_final_reversal_is_reversed_by_september_with_interest_from_1_april() {
    // provenance: derived — Rule 42(2): the year as one period, C2 = 40,000, D1 = 1/4 of it =
    // 10,000, D2 nil. Monthly reversals totalled 8,000: the excess 2,000 is reversed in the return
    // for September 2025 (the month of September following the year 2024-25), with interest
    // from 1 April 2025. The interest is not worked out (no day count in the rule).
    let Outcome::Value(out) = rule42_annual_recomputation(&annual(igst(800_000))).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.final_credit.reversal, igst(1_000_000));
    assert_eq!(out.additional_reversal, igst(200_000));
    assert_eq!(out.credit_to_reclaim, Gstr3bTaxAmounts::default());
    assert_eq!(
        out.last_return_period,
        period(date!(2025 - 09 - 01), date!(2025 - 09 - 30))
    );
    assert_eq!(out.interest_from, Some(date!(2025 - 04 - 01)));
    assert!(matches!(out.interest, Outcome::Unsupported(_)));
}

#[test]
fn an_over_reversal_in_the_months_is_claimed_back_with_no_interest() {
    // provenance: derived — the final D1 is 10,000; the months reversed 12,000: 2,000 is claimed as
    // credit in a return not later than September 2025; no excess, so no interest.
    let Outcome::Value(out) = rule42_annual_recomputation(&annual(igst(1_200_000))).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.additional_reversal, Gstr3bTaxAmounts::default());
    assert_eq!(out.credit_to_reclaim, igst(200_000));
    assert_eq!(out.interest_from, None);
    assert_eq!(out.interest, Outcome::Value(Gstr3bTaxAmounts::default()));
}

#[test]
fn equal_totals_leave_nothing_to_do() {
    // provenance: derived — final 10,000 against 10,000 reversed in the months.
    let Outcome::Value(out) = rule42_annual_recomputation(&annual(igst(1_000_000))).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.additional_reversal, Gstr3bTaxAmounts::default());
    assert_eq!(out.credit_to_reclaim, Gstr3bTaxAmounts::default());
    assert_eq!(out.interest_from, None);
}

#[test]
fn d2_for_non_business_use_is_part_of_the_final_figure() {
    // provenance: derived — as above plus Rule 42(1)(j): D2 = 5% of C2 = 2,000, so the final
    // D1 + D2 = 12,000; reversed in the months 10,000, excess 2,000.
    let mut i = annual(igst(1_000_000));
    i.year.common_partly_non_business = true;
    let Outcome::Value(out) = rule42_annual_recomputation(&i).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(out.final_credit.reversal, igst(1_200_000));
    assert_eq!(out.additional_reversal, igst(200_000));
}

#[test]
fn each_head_is_compared_on_its_own() {
    // provenance: derived — Rule 42(1)(l): each head separately. CGST and SGST T 20,000 each, no
    // exclusions, E/F = 1/4: D1 = 5,000 each. Months reversed CGST 6,000, SGST 4,000: CGST 1,000
    // to claim, SGST 1,000 to reverse; the heads are not netted.
    let mut i = annual(Gstr3bTaxAmounts {
        central: Paise::new(600_000),
        state_ut: Paise::new(400_000),
        ..Gstr3bTaxAmounts::default()
    });
    i.year.total = cgst_sgst(2_000_000);
    i.year.exempt = Gstr3bTaxAmounts::default();
    i.year.taxable_only = Gstr3bTaxAmounts::default();
    let Outcome::Value(out) = rule42_annual_recomputation(&i).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(
        out.additional_reversal,
        Gstr3bTaxAmounts {
            state_ut: Paise::new(100_000),
            ..Gstr3bTaxAmounts::default()
        }
    );
    assert_eq!(
        out.credit_to_reclaim,
        Gstr3bTaxAmounts {
            central: Paise::new(100_000),
            ..Gstr3bTaxAmounts::default()
        }
    );
}

#[test]
fn a_quarterly_filer_has_the_july_to_september_return_as_the_last() {
    // provenance: derived — the return that holds the month of September 2025 is the quarter
    // July-September 2025.
    let mut i = annual(igst(800_000));
    i.cycle = ReturnCycle::Quarterly;
    let Outcome::Value(out) = rule42_annual_recomputation(&i).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(
        out.last_return_period,
        period(date!(2025 - 07 - 01), date!(2025 - 09 - 30))
    );
}

#[test]
fn a_year_before_1_april_2019_para_5b_services_and_odd_paise_are_unsupported() {
    // provenance: derived — the text read is in force from 1.4.2019 (2019-20 on); Rule 42(2)
    // leaves out para 5(b) services (Rule 42(3) governs); D1 = 1/4 of C2 of 10,000.01 is not a
    // whole number of paise and the rule gives no rounding.
    let mut old = annual(igst(0));
    old.financial_year = FinancialYear::april(2018).unwrap();
    assert!(matches!(
        rule42_annual_recomputation(&old).unwrap(),
        Outcome::Unsupported(_)
    ));
    let mut first = annual(igst(1_000_000));
    first.financial_year = FinancialYear::april(2019).unwrap();
    assert!(matches!(
        rule42_annual_recomputation(&first).unwrap(),
        Outcome::Value(_)
    ));

    let mut para = annual(igst(0));
    para.construction_services_para_5b = true;
    assert!(matches!(
        rule42_annual_recomputation(&para).unwrap(),
        Outcome::Unsupported(_)
    ));

    let mut odd = annual(igst(0));
    odd.year.total = igst(1_000_001);
    odd.year.exempt = Gstr3bTaxAmounts::default();
    odd.year.taxable_only = Gstr3bTaxAmounts::default();
    assert!(matches!(
        rule42_annual_recomputation(&odd).unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_negative_monthly_total_or_a_year_not_starting_in_april_is_an_error() {
    // provenance: derived — a reversal cannot be negative; a financial year starts on 1 April.
    let negative = annual(igst(-1));
    assert!(matches!(
        rule42_annual_recomputation(&negative),
        Err(GstError::Invalid { .. })
    ));
    let mut odd_year = annual(igst(0));
    odd_year.financial_year = FinancialYear {
        start: date!(2024 - 05 - 01),
    };
    assert!(matches!(
        rule42_annual_recomputation(&odd_year),
        Err(GstError::Invalid { .. })
    ));
}
