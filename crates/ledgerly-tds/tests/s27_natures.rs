//! Natures of payment added in S27, against hand working from the Acts.
//!
//! Sources, read 2026-11-30 in the built-in browser: the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in/income-tax-act: s.194Q, 194R, 194S, 206AA) and the Income-tax Act 2025 as amended
//! by the Finance Act 2026 (incometaxindia.gov.in/income-tax-act-2025: s.393(1) Table, 397(2),
//! 393(4) Table Sl. 12, 397(2), 402(6), 402(37)). Section codes: Protean's file-format sheets for Form 26Q version 7.8
//! (`File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls`) and Form 140 version 1.1
//! (`Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`), Annexure 2,
//! <https://tinpan.proteantech.in/downloads/e-tds/>, read 2026-11-30.
//!
//! Seen failing: the perquisite tests ran against a `Perquisite` nature with no rule versions
//! (every working Unsupported) and a section code stub, and failed; they pass with the rules.
//! The virtual digital asset tests failed the same way against a `VirtualDigitalAsset` nature
//! with no rule versions and a stub code, before the payer-dependent threshold was built.
//! `a_small_individual_paying_for_a_vda_under_the_2025_act_is_unsupported` passed against that
//! stub, so it was checked by giving the 2025 version a Rs 50,000 limit for that payer: it
//! failed, and passes with the refusal restored. The purchase-of-goods tests failed against a
//! `PurchaseOfGoods` nature with no rule versions, a stub code and a `buyer` input the engine
//! ignored. Three interest tests failed against an `Interest` nature with no rule versions and
//! a stub code; `interest_outside_the_2026_27_tax_year_is_unsupported` passed against that stub
//! (no rule is Unsupported), so it was checked by leaving the rule open-ended (`to: None`): the
//! 1-4-2027 case failed, and passes with the end date restored. Interest's rate is the Finance
//! Act 2026 First Schedule Part II (incometaxindia.gov.in/finance-acts, read 2026-11-30).
//!
//! Interest under the 1961 Act (s.194A, 2024-25 and 2025-26) and from a bank: the earlier
//! `interest_outside_the_2026_27_tax_year_is_unsupported` (2026-03-31 refused) and
//! `interest_is_form_140_code_1022_and_has_no_form_26q_code` (26Q refused) changed expectation
//! once s.194A was built, and are now `interest_outside_the_years_read_is_unsupported` and
//! `interest_rows_take_94a_and_1020_1021_or_1022_by_provision`. Seven tests failed against a
//! stub with `bank_payer` and `senior_citizen` inputs the engine ignored, no 1961 rule versions
//! and no 94A/1020/1021 codes. `interest_outside_the_years_read_is_unsupported` and
//! `a_bank_within_the_individual_turnover_limit_is_refused` passed against that stub; they were
//! checked by leaving the 2025 rule open-ended and by skipping the bank-within-limit refusal:
//! each failed, and passes with the code restored. Only the 1-4-2027 half of the first was
//! break-checked: its 2024-03-31 half is refused by `regime_for` (rules start 1-4-2024), and
//! starting the 2024-25 interest rule on 1-4-2023 did not fail it. Rates in force for 2024-25 and 2025-26: the
//! Finance Act 2024 (No. 1) and (No. 2) and Finance Act 2025 First Schedule Part II
//! (incometaxindia.gov.in/finance-acts, read 2026-11-30); s.194A(3)(i) before and after its
//! substitution by Act No. 7 of 2025 (incometaxindia.gov.in/income-tax-act, read 2026-11-30).

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{StatementForm, tds_section_code};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, DeductorStatus, EarlierCredit, Regime, TdsInput, TdsNature,
    TdsWorking, deduct_tds,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn input(date: time::Date, nature: TdsNature, deductee: DeducteeType, amount: Paise) -> TdsInput {
    TdsInput {
        date,
        nature,
        deductor: DeductorStatus::NotIndividualHuf,
        deductee,
        pan_furnished: true,
        certificate: None,
        amount,
        earlier: Vec::new(),
        buyer: None,
        bank_payer: false,
        senior_citizen: None,
        non_filer: Some(false),
    }
}

fn earlier(id: &str, date: time::Date, nature: TdsNature, amount: Paise) -> EarlierCredit {
    EarlierCredit {
        id: id.to_owned(),
        date,
        nature,
        amount,
        tds_deducted: false,
    }
}

fn worked(input: &TdsInput) -> TdsWorking {
    match deduct_tds(input) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

fn code(form: StatementForm, nature: TdsNature, deductee: DeducteeType) -> &'static str {
    code_by(form, nature, deductee, DeductorStatus::NotIndividualHuf)
}

fn code_by(
    form: StatementForm,
    nature: TdsNature,
    deductee: DeducteeType,
    deductor: DeductorStatus,
) -> &'static str {
    // The provision only picks the code for interest, which its own test covers.
    match tds_section_code(form, nature, deductee, deductor, "") {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("{form:?} {nature:?}: {u:?}"),
    }
}

#[test]
fn a_perquisite_crossing_rs_20000_in_the_year_is_taxed_at_10_percent_with_catch_up() {
    // provenance: derived — 1961 s.194R(1): "ten per cent of the value or aggregate of value";
    // second proviso: not where the year's value "does not exceed twenty thousand rupees".
    // Year's value 8,000 + 15,000 = 23,000 > 20,000: this bill 15,000 x 10% = 1,500.00; the
    // earlier 8,000 x 10% = 800.00; total 2,300.00.
    let mut i = input(
        date!(2025 - 08 - 05),
        TdsNature::Perquisite,
        DeducteeType::Company,
        rs(15_000),
    );
    i.earlier.push(earlier(
        "V1",
        date!(2025 - 06 - 01),
        TdsNature::Perquisite,
        rs(8_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.section, "194R");
    assert_eq!(w.regime, Regime::Act1961);
    assert_eq!(w.rate, Rate(Decimal::from(10)));
    assert_eq!(w.tax_on_bill, rs(1_500));
    assert_eq!(w.catch_up.len(), 1);
    assert_eq!(w.catch_up[0].tax, rs(800));
    assert_eq!(w.total_tax, rs(2_300));
}

#[test]
fn a_perquisite_of_exactly_rs_20000_is_below_the_limit() {
    // provenance: derived — 1961 s.194R second proviso: "does not exceed twenty thousand".
    let w = worked(&input(
        date!(2024 - 09 - 01),
        TdsNature::Perquisite,
        DeducteeType::IndividualHuf,
        rs(20_000),
    ));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.total_tax, Paise::ZERO);
}

#[test]
fn a_perquisite_from_a_small_individual_needs_no_deduction() {
    // provenance: derived — 1961 s.194R third proviso: not for an individual or HUF whose
    // turnover did not exceed one crore (business) or fifty lakh (profession) the year before.
    let mut i = input(
        date!(2025 - 08 - 05),
        TdsNature::Perquisite,
        DeducteeType::Company,
        rs(50_000),
    );
    i.deductor = DeductorStatus::IndividualHufWithinLimit;
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::NotRequired);
    assert_eq!(w.total_tax, Paise::ZERO);
}

#[test]
fn a_perquisite_under_the_2025_act_is_sl_8_iv_at_10_percent() {
    // provenance: derived — 2025 s.393(1) Table Sl. 8(iv): specified person, "10% of value or
    // aggregate of values", threshold Rs 20,000. 25,000 x 10% = 2,500.00; without a PAN
    // s.397(2)(b)(i)(C): 20%, so 5,000.00.
    let i = input(
        date!(2026 - 07 - 01),
        TdsNature::Perquisite,
        DeducteeType::IndividualHuf,
        rs(25_000),
    );
    let w = worked(&i);
    assert_eq!(w.regime, Regime::Act2025);
    assert_eq!(w.section, "393(1) Sl. 8(iv)");
    assert_eq!(w.total_tax, rs(2_500));
    let mut no_pan = i;
    no_pan.pan_furnished = false;
    assert_eq!(worked(&no_pan).total_tax, rs(5_000));
}

#[test]
fn perquisite_rows_take_94r_and_1033() {
    // provenance: derived — F26Q v7.8 Annexure 2: "194R - Benefits or perquisites of business or
    // profession" 94R; F140 v1.1 Annexure 2: "Any benefit or perquisite ... 393(1) [Table: Sl.
    // No. 8(iv)]" 1033.
    assert_eq!(
        code(
            StatementForm::Form26Q,
            TdsNature::Perquisite,
            DeducteeType::Company
        ),
        "94R"
    );
    assert_eq!(
        code(
            StatementForm::Form140,
            TdsNature::Perquisite,
            DeducteeType::IndividualHuf
        ),
        "1033"
    );
}

#[test]
fn a_vda_payment_by_a_company_crosses_rs_10000_and_is_taxed_at_1_percent() {
    // provenance: derived — 1961 s.194S(1): "one per cent of such sum"; (3)(b): none where a
    // person other than a specified person pays not more than ten thousand rupees in the year.
    // 6,000 + 5,000 = 11,000 > 10,000: this bill 5,000 x 1% = 50.00, the earlier 6,000 x 1% =
    // 60.00, total 110.00.
    let mut i = input(
        date!(2025 - 07 - 10),
        TdsNature::VirtualDigitalAsset,
        DeducteeType::IndividualHuf,
        rs(5_000),
    );
    i.earlier.push(earlier(
        "V1",
        date!(2025 - 05 - 02),
        TdsNature::VirtualDigitalAsset,
        rs(6_000),
    ));
    let w = worked(&i);
    assert_eq!(w.section, "194S");
    assert_eq!(w.rate, Rate(Decimal::from(1)));
    assert_eq!(w.tax_on_bill, rs(50));
    assert_eq!(w.total_tax, rs(110));
}

#[test]
fn a_small_individual_paying_for_a_vda_deducts_above_rs_50000() {
    // provenance: derived — 1961 s.194S(3)(a): a specified person (an individual or HUF within
    // the one crore / fifty lakh turnover limit) deducts once the year's consideration exceeds
    // fifty thousand rupees; unlike ss.194C to 194J it is not excused. 40,000 + 15,000 =
    // 55,000 > 50,000: 15,000 x 1% = 150.00 plus 40,000 x 1% = 400.00, total 550.00; 45,000
    // alone does not exceed it.
    let mut i = input(
        date!(2025 - 07 - 10),
        TdsNature::VirtualDigitalAsset,
        DeducteeType::Company,
        rs(15_000),
    );
    i.deductor = DeductorStatus::IndividualHufWithinLimit;
    i.earlier.push(earlier(
        "V1",
        date!(2025 - 05 - 02),
        TdsNature::VirtualDigitalAsset,
        rs(40_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.total_tax, rs(550));
    let mut below = i;
    below.amount = rs(45_000);
    below.earlier.clear();
    assert_eq!(worked(&below).status, DeductionStatus::BelowThreshold);
}

#[test]
fn a_vda_payment_under_the_2025_act_is_sl_8_vi() {
    // provenance: derived — 2025 s.393(1) Sl. 8(vi): 1%; s.393(4) Sl. 12(b): none where the
    // year's value does not exceed Rs 10,000 for a payer other than in (a). 12,000 x 1% = 120.00.
    let w = worked(&input(
        date!(2026 - 05 - 01),
        TdsNature::VirtualDigitalAsset,
        DeducteeType::Firm,
        rs(12_000),
    ));
    assert_eq!(w.regime, Regime::Act2025);
    assert_eq!(w.section, "393(1) Sl. 8(vi)");
    assert_eq!(w.total_tax, rs(120));
}

#[test]
fn a_small_individual_paying_for_a_vda_under_the_2025_act_is_unsupported() {
    // provenance: derived — 2025 s.393(4) Sl. 12(a) gives Rs 50,000 for an individual or HUF
    // "(i) whose total sales ... does not exceed one crore ... (ii) not having any income under
    // the head Profits and gains of business or profession" with neither "and" nor "or" between
    // (i) and (ii); a business within the limit may be either limit, so it is refused.
    let mut i = input(
        date!(2026 - 05 - 01),
        TdsNature::VirtualDigitalAsset,
        DeducteeType::Firm,
        rs(30_000),
    );
    i.deductor = DeductorStatus::IndividualHufWithinLimit;
    assert!(matches!(deduct_tds(&i), Ok(Outcome::Unsupported(_))));
}

#[test]
fn vda_rows_take_94s_and_1037_by_the_payer() {
    // provenance: derived — F26Q v7.8 Annexure 2: "194S - Payment of consideration for transfer
    // of virtual digital asset by persons other than specified persons" 94S; F140 v1.1 Annexure
    // 2: "consideration for transfer of a virtual digital asset by other than Individual or
    // Hindu Undivided Family" 1037. Neither lists a code for the other payers.
    use DeductorStatus::{IndividualHufAboveLimit, IndividualHufWithinLimit, NotIndividualHuf};
    use StatementForm::{Form26Q, Form140};
    let vda = TdsNature::VirtualDigitalAsset;
    let party = DeducteeType::IndividualHuf;
    assert_eq!(code_by(Form26Q, vda, party, NotIndividualHuf), "94S");
    assert_eq!(code_by(Form26Q, vda, party, IndividualHufAboveLimit), "94S");
    assert_eq!(code_by(Form140, vda, party, NotIndividualHuf), "1037");
    for (form, deductor) in [
        (Form26Q, IndividualHufWithinLimit),
        (Form140, IndividualHufAboveLimit),
        (Form140, IndividualHufWithinLimit),
    ] {
        assert!(
            matches!(
                tds_section_code(form, vda, party, deductor, ""),
                Outcome::Unsupported(_)
            ),
            "{form:?} {deductor:?}"
        );
    }
}

fn goods(date: time::Date, amount: Paise) -> TdsInput {
    let mut i = input(
        date,
        TdsNature::PurchaseOfGoods,
        DeducteeType::Company,
        amount,
    );
    i.buyer = Some(true);
    i
}

#[test]
fn goods_bought_past_fifty_lakh_are_taxed_on_the_excess_only() {
    // provenance: derived — 1961 s.194Q(1): a buyer paying a resident seller for goods of value
    // "exceeding fifty lakh rupees in any previous year" deducts "0.1 per cent of such sum
    // exceeding fifty lakh rupees". 45,00,000 earlier + 8,00,000 now = 53,00,000: the sum over
    // fifty lakh in this bill is 3,00,000, x 0.1% = 300.00; the earlier bill is not taxed.
    let mut i = goods(date!(2025 - 08 - 01), rs(800_000));
    i.earlier.push(earlier(
        "V1",
        date!(2025 - 05 - 10),
        TdsNature::PurchaseOfGoods,
        rs(4_500_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.section, "194Q");
    assert_eq!(w.rate, Rate(Decimal::new(1, 1)));
    assert_eq!(w.tax_on_bill, rs(300));
    assert_eq!(w.catch_up, Vec::new());
    assert_eq!(w.total_tax, rs(300));
    // Without a PAN, s.206AA second proviso: five per cent. 3,00,000 x 5% = 15,000.00.
    let mut no_pan = i.clone();
    no_pan.pan_furnished = false;
    assert_eq!(worked(&no_pan).total_tax, rs(15_000));
    // Once past fifty lakh, the whole of a later bill is over it: 2,00,000 x 0.1% = 200.00.
    let mut later = goods(date!(2025 - 09 - 01), rs(200_000));
    later.earlier = i.earlier.clone();
    later.earlier.push(EarlierCredit {
        tds_deducted: true,
        ..earlier(
            "V2",
            date!(2025 - 08 - 01),
            TdsNature::PurchaseOfGoods,
            rs(800_000),
        )
    });
    assert_eq!(worked(&later).total_tax, rs(200));
}

#[test]
fn goods_of_exactly_fifty_lakh_are_below_the_limit() {
    // provenance: derived — 1961 s.194Q(1): only the sum "exceeding fifty lakh rupees".
    let w = worked(&goods(date!(2025 - 08 - 01), rs(5_000_000)));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.total_tax, Paise::ZERO);
}

#[test]
fn only_a_buyer_deducts_on_goods_and_an_unanswered_buyer_is_refused() {
    // provenance: derived — 1961 s.194Q Explanation: "buyer" means a person whose turnover
    // exceeded ten crore rupees in the preceding year; others do not deduct under it. The books
    // do not hold that turnover, so an unanswered company is refused.
    let mut not_buyer = goods(date!(2025 - 08 - 01), rs(6_000_000));
    not_buyer.buyer = Some(false);
    assert_eq!(worked(&not_buyer).status, DeductionStatus::NotRequired);
    let mut unanswered = not_buyer;
    unanswered.buyer = None;
    assert!(matches!(
        deduct_tds(&unanswered),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn goods_under_the_2025_act_are_sl_8_ii_with_five_percent_without_pan() {
    // provenance: derived — 2025 s.393(1) Sl. 8(ii): 0.1%, Note 1(b): "on the sum exceeding fifty
    // lakh rupees"; s.397(2)(b)(i)(C): 5% for Sl. 8(ii) without a PAN. One bill of 60,00,000:
    // 10,00,000 x 0.1% = 1,000.00; without a PAN 10,00,000 x 5% = 50,000.00.
    let i = goods(date!(2026 - 06 - 01), rs(6_000_000));
    let w = worked(&i);
    assert_eq!(w.regime, Regime::Act2025);
    assert_eq!(w.section, "393(1) Sl. 8(ii)");
    assert_eq!(w.total_tax, rs(1_000));
    let mut no_pan = i;
    no_pan.pan_furnished = false;
    assert_eq!(worked(&no_pan).total_tax, rs(50_000));
}

#[test]
fn goods_rows_take_94q_and_1031() {
    // provenance: derived — F26Q v7.8 Annexure 2: "194Q - Payment of certain sums for purchase
    // of goods" 94Q; F140 v1.1 Annexure 2: "Any sum for purchase of any goods" 1031.
    let n = TdsNature::PurchaseOfGoods;
    assert_eq!(code(StatementForm::Form26Q, n, DeducteeType::Firm), "94Q");
    assert_eq!(
        code(StatementForm::Form140, n, DeducteeType::Company),
        "1031"
    );
}

#[test]
fn interest_crossing_rs_10000_in_the_2026_27_tax_year_is_taxed_at_10_percent() {
    // provenance: derived — 2025 s.393(1) Table Sl. 5(iii): interest other than interest on
    // securities, specified person other than Sl. 5(ii) (bank, co-operative bank, post office);
    // rate "Rates in force", threshold Rs 10,000. Finance Act 2026 First Schedule Part II item
    // 2(a)(i): domestic company, interest other than "Interest on securities", 10%. Year's
    // interest 6,000 + 7,000 = 13,000 > 10,000: this credit 7,000 x 10% = 700.00; the earlier
    // 6,000 x 10% = 600.00; total 1,300.00.
    let mut i = input(
        date!(2026 - 09 - 30),
        TdsNature::Interest,
        DeducteeType::Company,
        rs(7_000),
    );
    i.earlier.push(earlier(
        "V1",
        date!(2026 - 06 - 30),
        TdsNature::Interest,
        rs(6_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.regime, Regime::Act2025);
    assert_eq!(w.section, "393(1) Sl. 5(iii)");
    assert_eq!(w.rate, Rate(Decimal::from(10)));
    assert_eq!(w.tax_on_bill, rs(700));
    assert_eq!(w.catch_up.len(), 1);
    assert_eq!(w.catch_up[0].tax, rs(600));
    assert_eq!(w.total_tax, rs(1_300));
}

#[test]
fn interest_to_an_individual_is_taxed_at_10_percent_and_rs_10000_is_below_the_limit() {
    // provenance: derived — Finance Act 2026 First Schedule Part II item 1(a)(i): a resident
    // person other than a company, interest other than "Interest on securities", 10%;
    // Sl. 5(iii) threshold "Rs. 10,000": a year's interest of exactly 10,000 does not exceed it.
    let w = worked(&input(
        date!(2026 - 05 - 01),
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(10_000),
    ));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    let w = worked(&input(
        date!(2026 - 05 - 01),
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(10_001),
    ));
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.total_tax, Paise::new(100_010));
}

#[test]
fn interest_outside_the_years_read_is_unsupported() {
    // provenance: derived — the rate is "rates in force", set by each year's Finance Act. Read:
    // Finance Act 2023 for 2023-24 (round s60; this test used 31-3-2024 before), Finance Act 2024
    // (No. 1) and (No. 2) for 2024-25, Finance Act 2025 for 2025-26 and Finance Act 2026 for
    // 2026-27. Before 1-4-2023 and from 1-4-2027 none was read.
    for date in [date!(2023 - 03 - 31), date!(2027 - 04 - 01)] {
        let out = deduct_tds(&input(
            date,
            TdsNature::Interest,
            DeducteeType::Company,
            rs(50_000),
        ));
        assert!(
            matches!(out, Ok(Outcome::Unsupported(_))),
            "{date}: {out:?}"
        );
    }
}

fn bank(date: time::Date, deductee: DeducteeType, senior: Option<bool>, amount: Paise) -> TdsInput {
    let mut i = input(date, TdsNature::Interest, deductee, amount);
    i.bank_payer = true;
    i.senior_citizen = senior;
    i
}

#[test]
fn interest_in_2024_25_from_a_payer_other_than_a_bank_crosses_rs_5000() {
    // provenance: derived — 1961 s.194A(1): rates in force; (3)(i)(b) before its substitution
    // by Act No. 7 of 2025 w.e.f. 1-4-2025 (footnotes 24-27): Rs 5,000 where the payer is not a
    // bank, co-operative bank or post office. Finance Act 2024 (No. 1) s.2(b)(i), First
    // Schedule Part II item 2(a)(i): domestic company, interest other than "Interest on
    // securities", 10 per cent. Year's interest 3,000 + 2,500 = 5,500 > 5,000: this credit
    // 2,500 x 10% = 250.00; the earlier 3,000 x 10% = 300.00; total 550.00.
    let mut i = input(
        date!(2024 - 06 - 30),
        TdsNature::Interest,
        DeducteeType::Company,
        rs(2_500),
    );
    i.earlier.push(earlier(
        "V1",
        date!(2024 - 05 - 31),
        TdsNature::Interest,
        rs(3_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.regime, Regime::Act1961);
    assert_eq!(w.section, "194A");
    assert_eq!(w.rate, Rate(Decimal::from(10)));
    assert_eq!(w.tax_on_bill, rs(250));
    assert_eq!(w.catch_up.len(), 1);
    assert_eq!(w.catch_up[0].tax, rs(300));
    assert_eq!(w.total_tax, rs(550));
    let w = worked(&input(
        date!(2025 - 03 - 31),
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(5_000),
    ));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
}

#[test]
fn interest_in_2025_26_from_a_payer_other_than_a_bank_crosses_rs_10000() {
    // provenance: derived — 1961 s.194A(3)(i)(b) as substituted by Act No. 7 of 2025 w.e.f.
    // 1-4-2025: Rs 10,000. Finance Act 2025 First Schedule Part II item 1(a)(i): resident
    // person other than a company, 10 per cent. 10,001 x 10% = 1,000.10.
    let w = worked(&input(
        date!(2025 - 04 - 01),
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(10_000),
    ));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    let w = worked(&input(
        date!(2026 - 03 - 31),
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(10_001),
    ));
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.section, "194A");
    assert_eq!(w.total_tax, Paise::new(100_010));
}

#[test]
fn bank_interest_in_2024_25_is_limited_at_rs_40000_or_rs_50000_for_a_senior_citizen() {
    // provenance: derived — 1961 s.194A(3)(i)(a) before 1-4-2025: Rs 40,000 where the payer is
    // a banking company, co-operative bank or post office, and Rs 50,000 where the payee is a
    // senior citizen (Explanation: resident, sixty or more at any time in the year). 10 per
    // cent (Finance Act 2024 (No. 1) Part II item 1(a)(i)). 40,001 x 10% = 4,000.10;
    // 50,001 x 10% = 5,000.10.
    let d = date!(2024 - 09 - 30);
    let other = DeducteeType::IndividualHuf;
    assert_eq!(
        worked(&bank(d, other, Some(false), rs(40_000))).status,
        DeductionStatus::BelowThreshold
    );
    assert_eq!(
        worked(&bank(d, other, Some(false), rs(40_001))).total_tax,
        Paise::new(400_010)
    );
    assert_eq!(
        worked(&bank(d, other, Some(true), rs(50_000))).status,
        DeductionStatus::BelowThreshold
    );
    let w = worked(&bank(d, other, Some(true), rs(50_001)));
    assert_eq!(w.total_tax, Paise::new(500_010));
    assert_eq!(w.section, "194A");
    let w = worked(&bank(d, DeducteeType::Firm, None, rs(40_001)));
    assert_eq!(w.total_tax, Paise::new(400_010));
}

#[test]
fn bank_interest_in_2025_26_is_limited_at_rs_50000_or_rs_100000_for_a_senior_citizen() {
    // provenance: derived — 1961 s.194A(3)(i)(a) as substituted by Act No. 7 of 2025 w.e.f.
    // 1-4-2025: Rs 1,00,000 for a senior citizen payee and Rs 50,000 in any other case, where
    // the payer is a banking company, co-operative bank or post office; 10 per cent (Finance Act
    // 2025 Part II items 1(a)(i), 2(a)(i)). 50,001 x 10% = 5,000.10; 1,00,001 x 10% =
    // 10,000.10.
    let d = date!(2025 - 12 - 31);
    let ind = DeducteeType::IndividualHuf;
    assert_eq!(
        worked(&bank(d, ind, Some(false), rs(50_000))).status,
        DeductionStatus::BelowThreshold
    );
    assert_eq!(
        worked(&bank(d, ind, Some(false), rs(50_001))).total_tax,
        Paise::new(500_010)
    );
    assert_eq!(
        worked(&bank(d, ind, Some(true), rs(100_000))).status,
        DeductionStatus::BelowThreshold
    );
    assert_eq!(
        worked(&bank(d, ind, Some(true), rs(100_001))).total_tax,
        Paise::new(1_000_010)
    );
    assert_eq!(
        worked(&bank(d, DeducteeType::Company, None, rs(50_001))).total_tax,
        Paise::new(500_010)
    );
}

#[test]
fn bank_interest_in_2026_27_is_sl_5_ii_with_its_own_limits() {
    // provenance: derived — 2025 s.393(1) Table Sl. 5(ii): interest other than interest on
    // securities by a banking company, co-operative society engaged in banking or post office;
    // rates in force (Finance Act 2026 Part II items 1(a)(i), 2(a)(i): 10 per cent); threshold
    // D(a) Rs 1,00,000 for a senior citizen, D(b) Rs 50,000 in any other case.
    let d = date!(2026 - 07 - 31);
    let ind = DeducteeType::IndividualHuf;
    let w = worked(&bank(d, ind, Some(true), rs(100_000)));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.section, "393(1) Sl. 5(ii) D(a)");
    let w = worked(&bank(d, ind, Some(true), rs(100_001)));
    assert_eq!(w.total_tax, Paise::new(1_000_010));
    let w = worked(&bank(d, ind, Some(false), rs(50_001)));
    assert_eq!(w.section, "393(1) Sl. 5(ii) D(b)");
    assert_eq!(w.total_tax, Paise::new(500_010));
    let w = worked(&bank(d, DeducteeType::Other, None, rs(50_000)));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.section, "393(1) Sl. 5(ii) D(b)");
}

#[test]
fn bank_interest_to_an_individual_or_huf_whose_age_is_not_recorded_is_unsupported() {
    // provenance: derived — the bank limit turns on whether the payee is a senior citizen
    // (1961 s.194A(3)(i)(a) and its Explanation; 2025 Sl. 5(ii) D(a)/(b)); for an individual or
    // HUF the books must say so.
    for d in [
        date!(2024 - 09 - 30),
        date!(2025 - 09 - 30),
        date!(2026 - 09 - 30),
    ] {
        let out = deduct_tds(&bank(d, DeducteeType::IndividualHuf, None, rs(60_000)));
        assert!(matches!(out, Ok(Outcome::Unsupported(_))), "{d}: {out:?}");
    }
}

#[test]
fn a_bank_within_the_individual_turnover_limit_is_refused() {
    // provenance: derived — a banking company, co-operative bank or post office is not an
    // individual or HUF, so the two answers in the TDS details contradict each other.
    let mut i = bank(
        date!(2025 - 09 - 30),
        DeducteeType::Company,
        None,
        rs(60_000),
    );
    i.deductor = DeductorStatus::IndividualHufWithinLimit;
    assert!(matches!(deduct_tds(&i), Ok(Outcome::Unsupported(_))));
}

#[test]
fn interest_rows_take_94a_and_1020_1021_or_1022_by_provision() {
    // provenance: observed — Form 26Q version 7.8 Annexure 2: 94A, section 194A. Form 140
    // version 1.1 Annexure 2: 1020 "393(1) [Table: Sl. No. 5(ii).D(a)]", 1021 "[Table: Sl. No.
    // 5(ii).D(b)]", 1022 "[Table: Sl. No. 5(iii)]".
    let by = DeductorStatus::NotIndividualHuf;
    let at = |form, section| match tds_section_code(
        form,
        TdsNature::Interest,
        DeducteeType::Firm,
        by,
        section,
    ) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("{form:?} {section}: {u:?}"),
    };
    assert_eq!(at(StatementForm::Form26Q, "194A"), "94A");
    assert_eq!(at(StatementForm::Form140, "393(1) Sl. 5(ii) D(a)"), "1020");
    assert_eq!(at(StatementForm::Form140, "393(1) Sl. 5(ii) D(b)"), "1021");
    assert_eq!(at(StatementForm::Form140, "393(1) Sl. 5(iii)"), "1022");
    for (form, section) in [
        (StatementForm::Form140, "194A"),
        (StatementForm::Form26Q, "393(1) Sl. 5(iii)"),
    ] {
        assert!(
            matches!(
                tds_section_code(form, TdsNature::Interest, DeducteeType::Firm, by, section),
                Outcome::Unsupported(_)
            ),
            "{form:?} {section}"
        );
    }
}

#[test]
fn a_payee_sixty_by_the_last_day_of_the_year_is_a_senior_citizen() {
    // provenance: derived — 1961 s.194A(3) Explanation: "of the age of sixty years or more at
    // any time during the relevant previous year". For 2025-26 (1-4-2025 to 31-3-2026), one
    // born 31-3-1966 is sixty on 31-3-2026; one born 2-4-1966 is sixty on 2-4-2026, after the
    // year.
    use ledgerly_tds::PayeeAge;
    let on = date!(2025 - 10 - 01);
    let senior = |born| match PayeeAge::BornOn(born).senior_citizen(on) {
        Ok(v) => v,
        other => panic!("{born}: {other:?}"),
    };
    assert_eq!(senior(date!(1966 - 03 - 31)), Some(true));
    assert_eq!(senior(date!(1950 - 07 - 15)), Some(true));
    assert_eq!(senior(date!(1966 - 04 - 02)), Some(false));
    assert_eq!(senior(date!(1990 - 01 - 01)), Some(false));
    assert!(matches!(
        PayeeAge::NotAnIndividual.senior_citizen(on),
        Ok(Some(false))
    ));
    assert!(matches!(PayeeAge::NotRecorded.senior_citizen(on), Ok(None)));
}

#[test]
fn a_payee_born_on_1_april_is_sixty_on_the_31_march_before() {
    // provenance: derived — CBDT Circular 28/2016 of 27-7-2016: a person born on 1 April attains
    // an age on 31 March, "the day preceding" the birthday; ICAI's chapter 1 for tax year 2026-27
    // (resource.cdn.icai.org/93394bos-aps5909-ch1.pdf, read 2026-12-21) gives one whose sixtieth
    // birthday is 1-4-2027 as sixty in 2026-27. So born 1-4-1966 is a senior citizen in 2025-26
    // and born 1-4-1967 is not. Until round s110 the first was refused, no source having been
    // read.
    use ledgerly_tds::PayeeAge;
    let on = date!(2025 - 10 - 01);
    let senior = |born| PayeeAge::BornOn(born).senior_citizen(on);
    assert!(matches!(senior(date!(1966 - 04 - 01)), Ok(Some(true))));
    assert!(matches!(senior(date!(1967 - 04 - 01)), Ok(Some(false))));
}

#[test]
fn every_nature_in_2023_24_takes_the_2023_text_never_a_2024_25_one() {
    // provenance: derived — a date in 2023-24 must never take 2024-25 figures. Until round s60
    // every nature was refused in 2023-24 (coordinator ruling of 2026-12-06: 2023-24 is built
    // last); round s60 built TDS on the resident natures from each section's 2023 text, so the
    // TDS half asserts that each 2023-24 rule cites a 2023 source. Round s61 built TCS for 2023-24
    // from s.206C as it stood in 2023, so the TCS half, which asserted a refusal naming 2024-25,
    // now asserts the same as the TDS half.
    // Round s110 added rent from 1-4-2026 only, so in 2023-24 it must be refused by name.
    for nature in TdsNature::ALL {
        for date in [date!(2023 - 04 - 01), date!(2024 - 03 - 31)] {
            match ledgerly_tds::pack::tds_rule(nature, date) {
                Outcome::Unsupported(u) if nature.limited_by_month() => {
                    assert!(u.reason.contains("194-I"), "{nature:?} on {date}: {u:?}");
                }
                Outcome::Value(rule) => assert!(
                    rule.citation.contains("2023") && rule.to == Some(date!(2024 - 03 - 31)),
                    "{nature:?} on {date}: {}",
                    rule.citation
                ),
                Outcome::Unsupported(u) => panic!("{nature:?} on {date}: {u:?}"),
            }
        }
    }
    for nature in ledgerly_tds::TcsNature::ALL {
        for date in [date!(2023 - 04 - 01), date!(2024 - 03 - 31)] {
            match ledgerly_tds::pack::tcs_rule(nature, date) {
                Outcome::Value(rule) => assert!(
                    rule.citation.contains("2023") && rule.to == Some(date!(2024 - 03 - 31)),
                    "{nature:?} on {date}: {}",
                    rule.citation
                ),
                Outcome::Unsupported(u) => panic!("{nature:?} on {date}: {u:?}"),
            }
        }
    }
}
