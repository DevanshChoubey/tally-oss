//! Opening credit balance and Rule 86B in the set-off (round s68). Not built or run when written.
//!
//! Provenance of every expected value is `derived`: worked by hand from CGST Act s.49(5), s.49A,
//! Rule 88A (Circular 98/17/2019-GST, para 5), s.170, and the text of Rule 86B of the CGST Rules,
//! 2017 (notification 94/2020-Central Tax, 22 December 2020, in force 1 January 2021; clause (f)
//! by notification 20/2025-Central Tax, 31 December 2025, in force 1 February 2026), read on
//! 2026-12-18 on CBIC's tax information portal (taxinformation.cbic.gov.in, "Rule 86B").

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Outcome, Paise, Period};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::setoff::{
    Rule86bAnswers, Rule86bEarlierMonths, Rule86bException, Rule86bResult, Rule86bStatus,
    rule_86b_clause_f_in_force, rule_86b_in_force, set_off, set_off_rule_86b, set_off_with_opening,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn rupees(i: i64, c: i64, s: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: rs(i),
        central: rs(c),
        state_ut: rs(s),
        cess: Paise::ZERO,
    }
}

fn month(from: time::Date, to: time::Date) -> Period {
    Period::new(from, to).unwrap()
}

/// Every exception answered "no", the earlier months at nil, clause (f) answered "no".
fn all_no() -> Rule86bAnswers {
    Rule86bAnswers {
        income_tax_over_one_lakh_two_years: Some(false),
        refund_over_one_lakh_clause_i: Some(false),
        refund_over_one_lakh_clause_ii: Some(false),
        earlier_months: Some(Rule86bEarlierMonths::default()),
        public_body: Some(false),
        removed_by_commissioner: Some(false),
        non_manufacturer_of_rule_31d_goods: Some(false),
    }
}

fn value(o: Outcome<Rule86bResult>) -> Rule86bResult {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {} / {}", u.what, u.reason),
    }
}

fn reason(o: Outcome<Rule86bResult>) -> String {
    match o {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("expected Unsupported, got {:?}", v.status),
    }
}

// Liability CGST 90,000 and SGST 90,000 (output tax 1,80,000); the credit pays all of it.
fn all_credit_case() -> (Gstr3bTaxAmounts, Gstr3bTaxAmounts) {
    (rupees(0, 90_000, 90_000), rupees(0, 90_000, 90_000))
}

const SIXTY_LAKH: i64 = 6_000_000;

#[test]
fn opening_balance_is_added_to_the_months_credit() {
    // provenance: derived. Circular 98/17/2019-GST para 5: liability IGST 1000, CGST 300, SGST
    // 300; credit IGST 1300, CGST 200, SGST 200 pays everything and leaves 100 of central credit.
    // Month's credit IGST 500 plus a portal balance IGST 800, CGST 200, SGST 200 is that credit.
    let r = set_off_with_opening(
        rupees(1000, 300, 300),
        rupees(500, 0, 0),
        Some(rupees(800, 200, 200)),
    )
    .unwrap();
    assert_eq!(r.cash_payable, rupees(0, 0, 0));
    assert_eq!(r.credit_unused, rupees(0, 100, 0));
}

#[test]
fn no_opening_balance_is_exactly_the_plain_set_off() {
    // provenance: derived. Nothing is added, so the result is the plain set-off of the same
    // arguments (s.49(5)(a): IGST credit 100 pays IGST 100 first; 200 of CGST tax is cash).
    let plain = set_off(rupees(100, 200, 0), rupees(100, 0, 0)).unwrap();
    let r = set_off_with_opening(rupees(100, 200, 0), rupees(100, 0, 0), None).unwrap();
    assert_eq!(r, plain);
    assert_eq!(r.cash_payable, rupees(0, 200, 0));
}

#[test]
fn a_negative_opening_balance_is_refused() {
    // provenance: derived. A credit ledger balance is not negative; -50 would hide behind 100 of
    // month credit if it were only added.
    let opening = Gstr3bTaxAmounts {
        integrated: Paise::new(-5000),
        ..Gstr3bTaxAmounts::default()
    };
    let e = set_off_with_opening(rupees(10, 0, 0), rupees(100, 0, 0), Some(opening)).unwrap_err();
    assert!(matches!(e, GstError::Invalid { .. }));
}

#[test]
fn rule_86b_dates() {
    // provenance: derived. In force from 1 January 2021 (94/2020-CT); clause (f) from 1 February
    // 2026 (20/2025-CT).
    assert!(!rule_86b_in_force(date!(2020 - 12 - 31)));
    assert!(rule_86b_in_force(date!(2021 - 01 - 01)));
    assert!(!rule_86b_clause_f_in_force(date!(2026 - 01 - 31)));
    assert!(rule_86b_clause_f_in_force(date!(2026 - 02 - 01)));
}

#[test]
fn before_1_january_2021_the_rule_does_not_apply() {
    // provenance: derived. December 2020 ends before the rule exists, so the plain set-off (no
    // cash at all here) stands whatever the turnover.
    let (l, c) = all_credit_case();
    let r = value(
        set_off_rule_86b(
            month(date!(2020 - 12 - 01), date!(2020 - 12 - 31)),
            rs(SIXTY_LAKH),
            l,
            c,
            &Rule86bAnswers::default(),
        )
        .unwrap(),
    );
    assert_eq!(r.status, Rule86bStatus::NotInForce);
    assert_eq!(r.set_off.cash_payable, rupees(0, 0, 0));
}

#[test]
fn turnover_of_exactly_fifty_lakh_is_not_over_the_limit() {
    // provenance: derived. The rule applies where the value "exceeds fifty lakh rupees":
    // 50,00,000.00 does not exceed it; 50,00,000.01 does.
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let at = value(set_off_rule_86b(p, rs(5_000_000), l, c, &Rule86bAnswers::default()).unwrap());
    assert_eq!(at.status, Rule86bStatus::TurnoverNotOverLimit);
    let over =
        set_off_rule_86b(p, Paise::new(500_000_001), l, c, &Rule86bAnswers::default()).unwrap();
    assert!(over.is_unsupported());
}

#[test]
fn credit_use_within_ninety_nine_percent_needs_no_answers() {
    // provenance: derived. Output tax CGST 1,00,000 + SGST 1,00,000 = 2,00,000. Credit CGST
    // 50,000 pays half of the central tax: cash is 50,000 + 1,00,000 = 1,50,000, far over 1% of
    // 2,00,000 (2,000), so the cap changes nothing and no exception matters.
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let r = value(
        set_off_rule_86b(
            p,
            rs(SIXTY_LAKH),
            rupees(0, 100_000, 100_000),
            rupees(0, 50_000, 0),
            &Rule86bAnswers::default(),
        )
        .unwrap(),
    );
    assert_eq!(r.status, Rule86bStatus::CreditUseWithinNinetyNinePercent);
    assert_eq!(r.set_off.cash_payable, rupees(0, 50_000, 100_000));
}

#[test]
fn an_unanswered_exception_that_could_change_the_result_is_unsupported() {
    // provenance: derived. All credit pays all of the 1,80,000 tax: cash 0 is under 1%, so the
    // cap bites unless an exception holds, and none is answered.
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let why =
        reason(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &Rule86bAnswers::default()).unwrap());
    assert!(why.contains("not answered"), "{why}");
    assert!(why.contains("clause (a)"), "{why}");
}

#[test]
fn an_exception_answered_yes_leaves_the_plain_set_off_even_with_others_unanswered() {
    // provenance: derived. Clause (e): a public body is outside the rule, so all credit still
    // pays all tax (cash 0) and nothing else needs answering.
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let answers = Rule86bAnswers {
        public_body: Some(true),
        ..Rule86bAnswers::default()
    };
    let r = value(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &answers).unwrap());
    assert_eq!(
        r.status,
        Rule86bStatus::Exempt(Rule86bException::PublicBody)
    );
    assert_eq!(r.set_off.cash_payable, rupees(0, 0, 0));
}

#[test]
fn with_every_exception_answered_no_one_percent_is_paid_in_cash() {
    // provenance: derived. Output tax 1,80,000 (CGST 90,000 + SGST 90,000); 1% is 1,800.00.
    // Credit CGST 90,000 and SGST 90,000. Earlier months nil: clause (d) fails both ways
    // (100 x 0 is not more than 0 + 1,80,000). The cap needs 1,800.00 in cash, taken first on
    // integrated tax (no liability there), then central tax: central liability 90,000 - 1,800 =
    // 88,200 is paid by central credit, leaving 1,800 of central credit; SGST is paid in full by
    // State credit. Cash central 1,800.00 (already whole rupees under s.170).
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let r = value(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &all_no()).unwrap());
    assert_eq!(r.status, Rule86bStatus::Capped);
    assert_eq!(r.set_off.left_to_pay, rupees(0, 1_800, 0));
    assert_eq!(r.set_off.cash_payable, rupees(0, 1_800, 0));
    assert_eq!(r.set_off.credit_unused, rupees(0, 1_800, 0));
}

#[test]
fn clause_d_cash_paid_over_one_percent_cumulatively_lifts_the_cap() {
    // provenance: derived. Earlier months: cash 10,000 of output tax 5,00,000 (1% is 5,000), and
    // the month adds no cash and 1,80,000 tax: 100 x 10,000 = 10,00,000 is more than
    // 5,00,000 + 1,80,000 = 6,80,000 under both readings, so clause (d) holds.
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let answers = Rule86bAnswers {
        earlier_months: Some(Rule86bEarlierMonths {
            cash_paid: rs(10_000),
            output_tax: rs(500_000),
        }),
        ..all_no()
    };
    let r = value(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &answers).unwrap());
    assert_eq!(
        r.status,
        Rule86bStatus::Exempt(Rule86bException::CashPaidOverOnePercent)
    );
    assert_eq!(r.set_off.cash_payable, rupees(0, 0, 0));
}

#[test]
fn clause_d_that_depends_on_the_reading_is_unsupported() {
    // provenance: derived. Earlier months: cash 101.00 of tax 10,000.00: 100 x 101.00 = 10,100
    // is more than 10,000, so clause (d) holds on the earlier months alone. With the month's
    // 1,80,000 tax counted and no cash from it, 10,100 is not more than 1,90,000, so it does not
    // hold. The two readings differ and the rule's words do not settle which is meant.
    let (l, c) = all_credit_case();
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let answers = Rule86bAnswers {
        earlier_months: Some(Rule86bEarlierMonths {
            cash_paid: rs(101),
            output_tax: rs(10_000),
        }),
        ..all_no()
    };
    let why = reason(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &answers).unwrap());
    assert!(why.contains("clause (d)"), "{why}");
}

#[test]
fn clause_f_is_asked_only_from_1_february_2026() {
    // provenance: derived. 20/2025-CT inserts clause (f) from 1 February 2026. March 2026 with
    // clause (f) unanswered is Unsupported; "no" gives the capped result of the test above;
    // "yes" exempts only some goods, which is not split here.
    let (l, c) = all_credit_case();
    let p = month(date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let unanswered = Rule86bAnswers {
        non_manufacturer_of_rule_31d_goods: None,
        ..all_no()
    };
    let why = reason(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &unanswered).unwrap());
    assert!(why.contains("clause (f)"), "{why}");
    let yes = Rule86bAnswers {
        non_manufacturer_of_rule_31d_goods: Some(true),
        ..all_no()
    };
    assert!(
        set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &yes)
            .unwrap()
            .is_unsupported()
    );
    let r = value(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &all_no()).unwrap());
    assert_eq!(r.status, Rule86bStatus::Capped);
    assert_eq!(r.set_off.cash_payable, rupees(0, 1_800, 0));
}

#[test]
fn a_quarter_over_the_limit_is_unsupported_because_the_test_is_monthly() {
    // provenance: derived. Rule 86B tests "in a month"; a quarter's total over 50 lakh does not
    // say which month was over.
    let (l, c) = all_credit_case();
    let p = month(date!(2026 - 10 - 01), date!(2026 - 12 - 31));
    let why = reason(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &all_no()).unwrap());
    assert!(why.contains("longer than a month"), "{why}");
}

#[test]
fn cess_liability_with_a_cap_to_work_out_is_unsupported() {
    // provenance: derived. Cess 1,000 paid by cess credit 1,000 as well: cash is nil on all four
    // heads, so the cap bites; whether cess is "output tax" for the one per cent is not settled.
    let (mut l, mut c) = all_credit_case();
    l.cess = rs(1_000);
    c.cess = rs(1_000);
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let why = reason(set_off_rule_86b(p, rs(SIXTY_LAKH), l, c, &all_no()).unwrap());
    assert!(why.contains("cess"), "{why}");
}

#[test]
fn a_month_that_passes_on_paise_but_fails_once_the_cells_are_rounded_is_capped() {
    // provenance: derived. Rule 86B: credit use of at most 99 per cent of the output tax.
    // Liability CGST 90,000.00 + SGST 89,998.00 = 1,79,998.00, 1% = 1,799.98. Central credit
    // 89,099.51 and State credit 89,098.51 leave CGST 900.49 and SGST 899.49 to pay: 1,799.98 in
    // paise, exactly 1%, so the unrounded test passes. s.170 rounds the cells to 900.00 and
    // 899.00, cash 1,799.00, under 1,799.98, so the month goes on to the exceptions (all "no",
    // January 2021). The cap takes central cash first: central cash 900.49 + 0.98 = 901.47 (the
    // exact shortfall of 0.98 on top of what the head already pays) rounds to 901.00, and with
    // 899.00 the cash is 1,800.00, which is at least 1,799.98. Central credit left unused: the
    // liability 90,000.00 - 901.47 = 89,098.53 is paid from 89,099.51, leaving 0.98.
    let liability = Gstr3bTaxAmounts {
        integrated: Paise::ZERO,
        central: Paise::new(9_000_000),
        state_ut: Paise::new(8_999_800),
        cess: Paise::ZERO,
    };
    let credit = Gstr3bTaxAmounts {
        integrated: Paise::ZERO,
        central: Paise::new(8_909_951),
        state_ut: Paise::new(8_909_851),
        cess: Paise::ZERO,
    };
    let p = month(date!(2021 - 01 - 01), date!(2021 - 01 - 31));
    let plain = set_off(liability, credit).unwrap();
    assert_eq!(plain.left_to_pay.central, Paise::new(90_049));
    assert_eq!(plain.left_to_pay.state_ut, Paise::new(89_949));
    let without = reason(
        set_off_rule_86b(
            p,
            rs(SIXTY_LAKH),
            liability,
            credit,
            &Rule86bAnswers::default(),
        )
        .unwrap(),
    );
    assert!(without.contains("not answered"), "{without}");
    let r = value(set_off_rule_86b(p, rs(SIXTY_LAKH), liability, credit, &all_no()).unwrap());
    assert_eq!(r.status, Rule86bStatus::Capped);
    assert_eq!(r.set_off.left_to_pay.central, Paise::new(90_147));
    assert_eq!(r.set_off.cash_payable.central, Paise::new(90_100));
    assert_eq!(r.set_off.cash_payable.state_ut, Paise::new(89_900));
    assert_eq!(r.set_off.credit_unused.central, Paise::new(98));
}
