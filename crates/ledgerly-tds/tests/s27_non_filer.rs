//! S27: the higher rate for a specified person who has not filed returns, before 1-4-2025:
//! TDS under 1961 s.206AB and TCS on sales under s.206CCA.
//!
//! Provenance: `derived` from the Income-tax Act 1961 on incometaxindia.gov.in/income-tax-act,
//! read 2026-12-01 in the built-in browser:
//! - s.206AB as amended by the Finance Act 2024 (No. 2): tax deducted under Chapter XVII-B
//!   (other than ss.192, 192A, 194B, 194BA, 194BB, 194-IA, 194-IB, 194LBC, 194M and 194N) from a
//!   specified person is at the higher of twice the rate in the provision, twice the rates in
//!   force, or five per cent; where s.206AA also applies, the higher of the two (sub-section (2)).
//!   No cap.
//! - s.206CCA as amended by the same Act: tax collected under Chapter XVII-BB from a specified
//!   person is at the higher of twice the rate or five per cent, at most twenty per cent; with
//!   s.206CC, the higher of the two.
//! - Both "Omitted by the Finance Act, 2025, w.e.f. 1-4-2025" (as amended by the Finance Act
//!   2026).
//!
//! Seen failing: each test failed with `non_filer` read by nothing (the normal rate, and no
//! refusal for an unanswered year), except `from_1_april_2025_the_answer_is_not_needed`, which
//! passed against that and was checked by moving the omission date to 2025-04-02 (it failed),
//! and `without_a_pan_the_higher_of_206ab_and_206aa_applies`, which passed against it (the
//! no-PAN 20% already won) and was checked by never letting the no-PAN rate win (it failed).
//! `one_text_applies_through_2024_25_on_either_side_of_1_october_2024` pins what was read (no
//! commencement inside the year); it passed as written and was checked by ending both sections
//! at 1-10-2024 (it failed).

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, DeductorStatus, LowerCertificate, RateBasis, TcsInput,
    TcsNature, TcsStatus, TdsInput, TdsNature, collect_tcs, deduct_tds,
};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

/// A contractor bill of `rupees` to a company with a PAN, on `date`.
fn contractor(date: time::Date, rupees: i64, non_filer: Option<bool>) -> TdsInput {
    TdsInput {
        date,
        nature: TdsNature::Contractor,
        deductor: DeductorStatus::NotIndividualHuf,
        deductee: DeducteeType::Company,
        pan_furnished: true,
        certificate: None,
        amount: rs(rupees),
        earlier: Vec::new(),
        buyer: None,
        bank_payer: false,
        senior_citizen: None,
        non_filer,
    }
}

/// A scrap sale of `rupees` to a company with a PAN, on `date`.
fn scrap(date: time::Date, rupees: i64, non_filer: Option<bool>) -> TcsInput {
    TcsInput {
        date,
        nature: TcsNature::Scrap,
        buyer: DeducteeType::Company,
        pan_furnished: true,
        manufacturing_declaration: false,
        certificate: None,
        amount: rs(rupees),
        non_filer,
    }
}

fn certificate() -> LowerCertificate {
    LowerCertificate {
        number: "CERT0000001".to_owned(),
        rate: Rate(Decimal::new(5, 1)),
        from: date!(2024 - 04 - 01),
        to: date!(2025 - 03 - 31),
    }
}

#[test]
fn a_specified_contractor_is_deducted_at_five_per_cent() {
    // provenance: derived — s.194C 2% for a company; s.206AB: higher of 4% or 5%: 5%;
    // 1,00,000 x 5% = 5,000.00.
    let Ok(Outcome::Value(w)) = deduct_tds(&contractor(date!(2024 - 08 - 01), 100_000, Some(true)))
    else {
        panic!("expected a working");
    };
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(5), RateBasis::NonFiler)
    );
    assert_eq!(w.total_tax, rs(5_000));
}

#[test]
fn without_a_pan_the_higher_of_206ab_and_206aa_applies() {
    // provenance: derived — s.206AB(2): the higher of 5% (s.206AB) and 20% (s.206AA): 20%,
    // the no-PAN rate; 1,00,000 x 20% = 20,000.00.
    let mut input = contractor(date!(2024 - 08 - 01), 100_000, Some(true));
    input.pan_furnished = false;
    let Ok(Outcome::Value(w)) = deduct_tds(&input) else {
        panic!("expected a working");
    };
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(20), RateBasis::NoPan)
    );
    assert_eq!(w.total_tax, rs(20_000));
}

#[test]
fn an_unanswered_year_is_refused_for_tds_and_tcs() {
    assert!(matches!(
        deduct_tds(&contractor(date!(2024 - 08 - 01), 100_000, None)),
        Ok(Outcome::Unsupported(_))
    ));
    assert!(matches!(
        collect_tcs(&scrap(date!(2024 - 08 - 01), 100_000, None)),
        Ok(Outcome::Unsupported(_))
    ));
}

#[test]
fn a_certificate_for_a_specified_person_is_refused() {
    // Both sections apply "notwithstanding anything contained in any other provisions": which
    // of them and a certificate governs is not worked out.
    let mut tds = contractor(date!(2024 - 08 - 01), 100_000, Some(true));
    tds.certificate = Some(certificate());
    assert!(matches!(deduct_tds(&tds), Ok(Outcome::Unsupported(_))));
    let mut tcs = scrap(date!(2024 - 08 - 01), 100_000, Some(true));
    tcs.certificate = Some(certificate());
    assert!(matches!(collect_tcs(&tcs), Ok(Outcome::Unsupported(_))));
}

#[test]
fn a_specified_buyer_of_scrap_pays_five_per_cent() {
    // provenance: derived — s.206C(1) scrap 1%; s.206CCA: higher of 2% or 5%: 5%; 1,00,000 x 5%
    // = 5,000.00. Without a PAN s.206CC gives the higher of 2% or 5%, also 5%: the s.206CCA
    // basis is kept.
    let Ok(Outcome::Value(w)) = collect_tcs(&scrap(date!(2024 - 08 - 01), 100_000, Some(true)))
    else {
        panic!("expected a working");
    };
    assert_eq!(w.status, TcsStatus::Collected);
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(5), RateBasis::NonFiler)
    );
    assert_eq!(w.tax, rs(5_000));
    let mut no_pan = scrap(date!(2024 - 08 - 01), 100_000, Some(true));
    no_pan.pan_furnished = false;
    let Ok(Outcome::Value(w)) = collect_tcs(&no_pan) else {
        panic!("expected a working");
    };
    assert_eq!(
        (w.rate.0, w.rate_basis),
        (Decimal::from(5), RateBasis::NonFiler)
    );
}

#[test]
fn one_text_applies_through_2024_25_on_either_side_of_1_october_2024() {
    // provenance: derived — incometaxindia.gov.in/income-tax-act, "As amended by Finance Act
    // 2024 (No. 2)", read 2026-12-01: s.206AB's footnotes end at Act No. 8 of 2023 (w.e.f.
    // 1-4-2023) and s.206CCA's at Act No. 8 of 2023 (the 20% cap, w.e.f. 1-7-2023); neither
    // carries an amendment by Act No. 15 of 2024, which that version shows on s.206C with its
    // later dates (1-10-2024, 1-1-2025). So 30-9-2024 and 1-10-2024 take the same rate: s.194C
    // 2% doubled or 5%: 5,000.00; s.206C(1) scrap 1% doubled or 5%: 5,000.00.
    for day in [
        date!(2024 - 04 - 01),
        date!(2024 - 09 - 30),
        date!(2024 - 10 - 01),
        date!(2025 - 03 - 31),
    ] {
        let Ok(Outcome::Value(w)) = deduct_tds(&contractor(day, 100_000, Some(true))) else {
            panic!("expected a working on {day}");
        };
        assert_eq!(
            (w.rate_basis, w.total_tax),
            (RateBasis::NonFiler, rs(5_000)),
            "{day}"
        );
        let Ok(Outcome::Value(w)) = collect_tcs(&scrap(day, 100_000, Some(true))) else {
            panic!("expected a working on {day}");
        };
        assert_eq!(
            (w.rate_basis, w.tax),
            (RateBasis::NonFiler, rs(5_000)),
            "{day}"
        );
    }
}

#[test]
fn from_1_april_2025_the_answer_is_not_needed() {
    // provenance: derived — both sections omitted w.e.f. 1-4-2025: s.194C 2%, 2,000.00;
    // s.206C(1) scrap 1%, 1,000.00.
    let Ok(Outcome::Value(w)) = deduct_tds(&contractor(date!(2025 - 04 - 01), 100_000, None))
    else {
        panic!("expected a working");
    };
    assert_eq!((w.rate_basis, w.total_tax), (RateBasis::Normal, rs(2_000)));
    let Ok(Outcome::Value(w)) = collect_tcs(&scrap(date!(2025 - 04 - 01), 100_000, None)) else {
        panic!("expected a working");
    };
    assert_eq!((w.rate_basis, w.tax), (RateBasis::Normal, rs(1_000)));
}
