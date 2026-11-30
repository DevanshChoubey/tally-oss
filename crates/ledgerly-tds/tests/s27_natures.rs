//! Natures of payment added in S27, against hand working from the Acts.
//!
//! Sources, read 2026-11-30 in the built-in browser: the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in/income-tax-act: s.194R, 194S, 206AA) and the Income-tax Act 2025 as amended
//! by the Finance Act 2026 (incometaxindia.gov.in/income-tax-act-2025: s.393(1) Table, 397(2),
//! 393(4) Table Sl. 12, 397(2), 402(37)). Section codes: Protean's file-format sheets for Form 26Q version 7.8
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
//! failed, and passes with the refusal restored.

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
    match tds_section_code(form, nature, deductee, deductor) {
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
                tds_section_code(form, vda, party, deductor),
                Outcome::Unsupported(_)
            ),
            "{form:?} {deductor:?}"
        );
    }
}
