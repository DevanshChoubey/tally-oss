//! Natures of payment added in S27, against hand working from the Acts.
//!
//! Sources, read 2026-11-30 in the built-in browser: the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in/income-tax-act: s.194R, 206AA) and the Income-tax Act 2025 as amended
//! by the Finance Act 2026 (incometaxindia.gov.in/income-tax-act-2025: s.393(1) Table, 397(2),
//! 402(37)). Section codes: Protean's file-format sheets for Form 26Q version 7.8
//! (`File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls`) and Form 140 version 1.1
//! (`Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`), Annexure 2,
//! <https://tinpan.proteantech.in/downloads/e-tds/>, read 2026-11-30.
//!
//! Seen failing: the perquisite tests ran against a `Perquisite` nature with no rule versions
//! (every working Unsupported) and a section code stub, and failed; they pass with the rules.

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
    match tds_section_code(form, nature, deductee) {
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
