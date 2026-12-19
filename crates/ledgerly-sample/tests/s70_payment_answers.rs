//! Round s70: the answers GSTR-3B's payment of tax needs (the electronic credit ledger's opening
//! balance and the exceptions of Rule 86B) are stored in the company file and used by
//! `Api::gstr3b_payment`. Not built or run when written.
//!
//! Provenance of the figures is `derived`, by hand, from the sample's November 2026 vouchers and
//! 2B file as `s16_payment.rs` derives them, and CGST Act s.49(5), s.49A, s.170 and Rule 88A
//! (Circular 98/17/2019-GST). The amounts typed into the answers are inputs, not expected values:
//! the tests check that they come back as typed. Which answer is kept for a month and which for a
//! financial year follows the clause's own words (Rule 86B of the CGST Rules, 2017, CBIC tax
//! information portal, read 2026-12-18): (a) looks at "the last two financial years", (b) and (c)
//! at "the preceding financial year", (d) at figures "applied cumulatively, upto the said month".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests stop on any failure"
)]

use ledgerly_api::{
    Api, ApiError, Gstr3bPaymentAnswers, Gstr3bTaxAmounts, Rule86bAnswers, Rule86bEarlierMonths,
    Rule86bStatus,
};
use ledgerly_core::{Clock, Gstin, Outcome, Paise, Period};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    (dir, ledgerly_sample::create(&path, clock).unwrap())
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn other_gstin() -> Gstin {
    Gstin::parse("29ZZZZZ0001Z1ZL").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn december() -> Period {
    Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn paise(rupees: i64, p: i64) -> Paise {
    Paise::new(rupees * 100 + p)
}

fn opening() -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: rs(5_000),
        central: rs(200),
        state_ut: rs(100),
        cess: Paise::ZERO,
    }
}

fn answers() -> Gstr3bPaymentAnswers {
    Gstr3bPaymentAnswers {
        opening_credit: Some(opening()),
        rule_86b: Rule86bAnswers {
            income_tax_over_one_lakh_two_years: Some(false),
            refund_over_one_lakh_clause_i: Some(false),
            refund_over_one_lakh_clause_ii: Some(true),
            earlier_months: Some(Rule86bEarlierMonths {
                cash_paid: rs(20_000),
                output_tax: rs(1_000_000),
            }),
            public_body: Some(false),
            removed_by_commissioner: Some(false),
            non_manufacturer_of_rule_31d_goods: Some(false),
        },
    }
}

fn save(api: &mut Api, g: &Gstin, period: Period, a: &Gstr3bPaymentAnswers) {
    assert_eq!(
        api.set_gstr3b_payment_answers(g, period, a).unwrap(),
        Outcome::Value(())
    );
}

#[test]
fn nothing_stored_leaves_the_payment_as_it_was() {
    // provenance: derived, as s16_payment.rs: November's cash is IGST 8,850.00 + CGST 15,324.00 +
    // SGST 15,324.00 = 39,498.00 with no balance given. The month's taxable sales are far under
    // fifty lakh rupees, so Rule 86B does not apply.
    let (_d, api) = company();
    assert_eq!(
        api.gstr3b_payment_answers(&gstin(), november()).unwrap(),
        Gstr3bPaymentAnswers::default()
    );
    let Outcome::Value(p) = api.gstr3b_payment(&gstin(), november()).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(p.opening_credit, None);
    assert_eq!(p.credit_closing, None);
    assert_eq!(p.rule_86b, Rule86bStatus::TurnoverNotOverLimit);
    assert_eq!(p.set_off.cash_total().unwrap(), rs(39_498));
}

#[test]
fn answers_are_stored_and_read_back_as_typed() {
    // provenance: the amounts and answers are inputs; nothing is computed.
    let (_d, mut api) = company();
    save(&mut api, &gstin(), november(), &answers());
    assert_eq!(
        api.gstr3b_payment_answers(&gstin(), november()).unwrap(),
        answers()
    );
}

#[test]
fn a_cleared_answer_is_gone() {
    let (_d, mut api) = company();
    save(&mut api, &gstin(), november(), &answers());
    save(
        &mut api,
        &gstin(),
        november(),
        &Gstr3bPaymentAnswers::default(),
    );
    assert_eq!(
        api.gstr3b_payment_answers(&gstin(), november()).unwrap(),
        Gstr3bPaymentAnswers::default()
    );
}

#[test]
fn the_balance_and_the_months_facts_stay_in_their_month() {
    // Opening balance, (d), (e), the Commissioner's order and (f) are kept per month: December,
    // October (an earlier month of the same year) and another registration read nothing of
    // November's.
    let (_d, mut api) = company();
    save(&mut api, &gstin(), november(), &answers());
    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    for (g, period) in [
        (gstin(), december()),
        (gstin(), october),
        (other_gstin(), november()),
    ] {
        let read = api.gstr3b_payment_answers(&g, period).unwrap();
        assert_eq!(read.opening_credit, None);
        assert_eq!(read.rule_86b.earlier_months, None);
        assert_eq!(read.rule_86b.public_body, None);
        assert_eq!(read.rule_86b.removed_by_commissioner, None);
        assert_eq!(read.rule_86b.non_manufacturer_of_rule_31d_goods, None);
    }
}

#[test]
fn clauses_a_b_and_c_hold_for_the_financial_year_of_one_registration() {
    // Financial year 2026-27 is April 2026 to March 2027: November and December 2026 and March
    // 2027 share it; March 2026 is in 2025-26 and April 2027 in 2027-28. Another registration has
    // its own.
    let (_d, mut api) = company();
    save(&mut api, &gstin(), november(), &answers());
    let march_2027 = Period::new(date!(2027 - 03 - 01), date!(2027 - 03 - 31)).unwrap();
    for period in [december(), march_2027] {
        let read = api.gstr3b_payment_answers(&gstin(), period).unwrap();
        assert_eq!(
            read.rule_86b.income_tax_over_one_lakh_two_years,
            Some(false)
        );
        assert_eq!(read.rule_86b.refund_over_one_lakh_clause_i, Some(false));
        assert_eq!(read.rule_86b.refund_over_one_lakh_clause_ii, Some(true));
    }
    let march_2026 = Period::new(date!(2026 - 03 - 01), date!(2026 - 03 - 31)).unwrap();
    let april_2027 = Period::new(date!(2027 - 04 - 01), date!(2027 - 04 - 30)).unwrap();
    for (g, period) in [
        (gstin(), march_2026),
        (gstin(), april_2027),
        (other_gstin(), november()),
    ] {
        let read = api.gstr3b_payment_answers(&g, period).unwrap();
        assert_eq!(read.rule_86b.income_tax_over_one_lakh_two_years, None);
        assert_eq!(read.rule_86b.refund_over_one_lakh_clause_i, None);
        assert_eq!(read.rule_86b.refund_over_one_lakh_clause_ii, None);
    }
}

#[test]
fn the_payment_uses_the_stored_opening_balance() {
    // provenance: derived. November's output tax is IGST 20,370.00, CGST and SGST 15,323.65 each;
    // the credit accepted in IMS is IGST 11,520.00 (s16_payment.rs). A stored opening balance of
    // IGST 5,000.00, CGST 200.00 and SGST 100.00 joins the credit (Rule 88A and s.49(5)): IGST
    // credit 16,520.00 pays IGST 20,370.00 as far as it goes, leaving IGST 3,850.00. CGST credit
    // 200.00 pays CGST 15,323.65, leaving 15,123.65; SGST credit 100.00 pays SGST, leaving
    // 15,223.65. s.170 rounds the cash to IGST 3,850.00, CGST 15,124.00, SGST 15,224.00: total
    // 34,198.00. All the credit is used, so the closing balance is nil in every head.
    let (_d, mut api) = company();
    save(
        &mut api,
        &gstin(),
        november(),
        &Gstr3bPaymentAnswers {
            opening_credit: Some(opening()),
            rule_86b: Rule86bAnswers::default(),
        },
    );
    let Outcome::Value(p) = api.gstr3b_payment(&gstin(), november()).unwrap() else {
        panic!("expected a value");
    };
    assert_eq!(p.opening_credit, Some(opening()));
    assert_eq!(p.credit_closing, Some(Gstr3bTaxAmounts::default()));
    assert_eq!(p.set_off.cash_payable.integrated, paise(3_850, 0));
    assert_eq!(p.set_off.cash_payable.central, paise(15_124, 0));
    assert_eq!(p.set_off.cash_payable.state_ut, paise(15_224, 0));
    assert_eq!(p.set_off.cash_total().unwrap(), rs(34_198));
    // Home's tile reads the same payment.
    let home = api.home_gst(date!(2026 - 11 - 21)).unwrap();
    assert_eq!(home.cash_payable, Outcome::Value(rs(34_198)));
}

#[test]
fn the_payment_works_with_the_stored_rule_86b_answers() {
    // The inputs the payment is worked out with are exactly the stored answers.
    let (_d, mut api) = company();
    save(&mut api, &gstin(), november(), &answers());
    let inputs = api.gstr3b_payment_inputs(&gstin(), november()).unwrap();
    assert_eq!(inputs.opening_credit, Some(opening()));
    assert_eq!(inputs.rule_86b, answers().rule_86b);
    let none = api.gstr3b_payment_inputs(&gstin(), december()).unwrap();
    assert_eq!(none.opening_credit, None);
}

#[test]
fn a_negative_amount_is_refused_and_nothing_is_stored() {
    let (_d, mut api) = company();
    let mut bad = answers();
    bad.opening_credit = Some(Gstr3bTaxAmounts {
        central: Paise::new(-1),
        ..opening()
    });
    assert!(matches!(
        api.set_gstr3b_payment_answers(&gstin(), november(), &bad),
        Err(ApiError::Gst(_))
    ));
    let mut bad = answers();
    bad.rule_86b.earlier_months = Some(Rule86bEarlierMonths {
        cash_paid: rs(1),
        output_tax: Paise::new(-100),
    });
    assert!(matches!(
        api.set_gstr3b_payment_answers(&gstin(), november(), &bad),
        Err(ApiError::Gst(_))
    ));
    assert_eq!(
        api.gstr3b_payment_answers(&gstin(), november()).unwrap(),
        Gstr3bPaymentAnswers::default()
    );
}

#[test]
fn a_quarter_and_clause_f_before_february_2026_are_refused() {
    // A quarter is not a month; clause (f) exists from 1 February 2026 (notification
    // 20/2025-Central Tax), so January 2026 is refused and February 2026 is not.
    let (_d, mut api) = company();
    let quarter = Period::new(date!(2026 - 10 - 01), date!(2026 - 12 - 31)).unwrap();
    assert!(matches!(
        api.set_gstr3b_payment_answers(&gstin(), quarter, &answers())
            .unwrap(),
        Outcome::Unsupported(_)
    ));
    let january = Period::new(date!(2026 - 01 - 01), date!(2026 - 01 - 31)).unwrap();
    assert!(matches!(
        api.set_gstr3b_payment_answers(&gstin(), january, &answers())
            .unwrap(),
        Outcome::Unsupported(_)
    ));
    let february = Period::new(date!(2026 - 02 - 01), date!(2026 - 02 - 28)).unwrap();
    save(&mut api, &gstin(), february, &answers());
}
