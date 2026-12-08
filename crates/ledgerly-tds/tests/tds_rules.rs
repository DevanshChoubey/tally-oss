//! TDS, TCS and deposit due dates against hand working from the Acts and Rules.
//!
//! Sources (read 2026-11-29) are cited in `src/pack.rs` and `src/due.rs`: the Income-tax Act 1961
//! (incometaxindia.gov.in/income-tax-act), the Income-tax Act 2025 as amended by the Finance Act
//! 2026 (incometaxindia.gov.in/income-tax-act-2025), Income-tax Rules 1962 r.30 and Income-tax
//! Rules 2026 r.218.
//!
//! Seen failing (round s25): 23 tests failed against stubs first; the five refusals below were
//! checked by breaking the code one way each, watching the test fail, and restoring it:
//! - C1 catch-up rule-version check off: `catch_up_across_a_rate_change_is_unsupported`.
//! - C2 certificate used without a PAN: `certificate_without_pan_is_unsupported`.
//! - C3 shared Sl. 6(iii) threshold check off:
//!   `professional_and_technical_together_over_the_2025_limit_is_unsupported`.
//! - C4 regime guard off, versions from 2023-04-01: `dates_before_2024_25_are_unsupported`
//!   (round s60: 2023-24 is built, so its date moved to 31-3-2023, before the first version).
//! - C5 other forest produce under 1961 from 2024-04-01: `other_forest_produce_before_2025_26_is_unsupported`.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, DeductorOffice, DeductorStatus, EarlierCredit, LowerCertificate,
    RateBasis, Regime, TcsInput, TcsNature, TcsStatus, TdsError, TdsInput, TdsNature, TdsWorking,
    collect_tcs, deduct_tds, deposit_due_date,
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

fn unsupported(input: &TdsInput) -> bool {
    matches!(deduct_tds(input), Ok(Outcome::Unsupported(_)))
}

#[test]
fn commission_2025_26_crosses_the_rs_20000_year_limit_and_catches_up() {
    // provenance: derived — 1961 s.194H: 2%; proviso limit Rs 20,000 from 1-4-2025 (Act 7 of
    // 2025). Year's sums 6,000 + 15,000 = 21,000 > 20,000, so tax on the entire amount:
    // this bill 15,000 x 2% = 300.00; earlier bill 6,000 x 2% = 120.00; total 420.00.
    let mut i = input(
        date!(2025 - 06 - 10),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(15_000),
    );
    i.earlier.push(earlier(
        "V1",
        date!(2025 - 05 - 02),
        TdsNature::Commission,
        rs(6_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::Deducted);
    assert_eq!(w.section, "194H");
    assert_eq!(w.regime, Regime::Act1961);
    assert_eq!(w.rate, Rate(Decimal::from(2)));
    assert_eq!(w.year_total, rs(21_000));
    assert_eq!(w.tax_on_bill, rs(300));
    assert_eq!(w.catch_up.len(), 1);
    assert_eq!(w.catch_up[0].id, "V1");
    assert_eq!(w.catch_up[0].tax, rs(120));
    assert_eq!(w.total_tax, rs(420));
}

#[test]
fn commission_rs_18000_is_below_the_2025_26_limit() {
    // provenance: derived — 1961 s.194H proviso, Rs 20,000 from 1-4-2025: 18,000 does not exceed it.
    let i = input(
        date!(2025 - 07 - 01),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(18_000),
    );
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.total_tax, Paise::ZERO);
}

#[test]
fn commission_2024_25_uses_the_old_limit_and_the_dated_rate() {
    // provenance: derived — 1961 s.194H: limit Rs 15,000 until 31-3-2025; rate 5% until
    // 30-9-2024, 2% from 1-10-2024 (Act 15 of 2024). 16,000 > 15,000.
    // 5 Nov 2024: 16,000 x 2% = 320.00. 1 Jul 2024: 16,000 x 5% = 800.00.
    let w = worked(&input(
        date!(2024 - 11 - 05),
        TdsNature::Commission,
        DeducteeType::Firm,
        rs(16_000),
    ));
    assert_eq!(w.total_tax, rs(320));
    let w = worked(&input(
        date!(2024 - 07 - 01),
        TdsNature::Commission,
        DeducteeType::Firm,
        rs(16_000),
    ));
    assert_eq!(w.total_tax, rs(800));
}

#[test]
fn catch_up_across_a_rate_change_is_unsupported() {
    // provenance: derived — 1961 s.194H: the 6,000 of 20 Sep 2024 fell under the 5% version and
    // this bill under the 2% version; which rate the catch-up takes is not settled by the text.
    let mut i = input(
        date!(2024 - 10 - 05),
        TdsNature::Commission,
        DeducteeType::Firm,
        rs(10_000),
    );
    i.earlier.push(earlier(
        "V0",
        date!(2024 - 09 - 20),
        TdsNature::Commission,
        rs(6_000),
    ));
    assert!(unsupported(&i));
}

#[test]
fn earlier_bills_of_another_year_do_not_count() {
    // provenance: derived — the limit is on sums "during the financial year" (s.194H proviso):
    // the 20 Mar 2025 bill is in 2024-25, so 2025-26 has only 15,000 <= 20,000.
    let mut i = input(
        date!(2025 - 04 - 10),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(15_000),
    );
    i.earlier.push(earlier(
        "V9",
        date!(2025 - 03 - 20),
        TdsNature::Commission,
        rs(10_000),
    ));
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.year_total, rs(15_000));
}

#[test]
fn contractor_single_sum_over_rs_30000_is_taxed_alone() {
    // provenance: derived — 1961 s.194C(5): a sum over Rs 30,000 is taxed; year's sums
    // 25,000 + 35,000 = 60,000 do not exceed 1,00,000, so no catch-up. Individual: 1%.
    // 35,000 x 1% = 350.00.
    let mut i = input(
        date!(2025 - 08 - 01),
        TdsNature::Contractor,
        DeducteeType::IndividualHuf,
        rs(35_000),
    );
    i.earlier.push(earlier(
        "C1",
        date!(2025 - 07 - 01),
        TdsNature::Contractor,
        rs(25_000),
    ));
    let w = worked(&i);
    assert_eq!(w.tax_on_bill, rs(350));
    assert_eq!(w.catch_up, Vec::new());
    assert_eq!(w.total_tax, rs(350));
}

#[test]
fn contractor_year_over_rs_100000_catches_up_earlier_bills() {
    // provenance: derived — 1961 s.194C(5) proviso: year's sums 25,000 + 25,000 + 28,000 +
    // 29,000 = 1,07,000 > 1,00,000. Firm: 2%. 29,000 x 2% = 580.00; catch-up 500.00, 500.00,
    // 560.00; total 2,140.00.
    let mut i = input(
        date!(2025 - 11 - 01),
        TdsNature::Contractor,
        DeducteeType::Firm,
        rs(29_000),
    );
    i.earlier.push(earlier(
        "C1",
        date!(2025 - 05 - 01),
        TdsNature::Contractor,
        rs(25_000),
    ));
    i.earlier.push(earlier(
        "C2",
        date!(2025 - 06 - 01),
        TdsNature::Contractor,
        rs(25_000),
    ));
    i.earlier.push(earlier(
        "C3",
        date!(2025 - 07 - 01),
        TdsNature::Contractor,
        rs(28_000),
    ));
    let w = worked(&i);
    assert_eq!(w.tax_on_bill, rs(580));
    let taxes: Vec<Paise> = w.catch_up.iter().map(|c| c.tax).collect();
    assert_eq!(taxes, vec![rs(500), rs(500), rs(560)]);
    assert_eq!(w.total_tax, rs(2_140));
}

#[test]
fn contractor_below_both_limits_is_not_taxed() {
    // provenance: derived — 1961 s.194C(5): 29,000 <= 30,000 and 25,000 + 25,000 + 29,000 =
    // 79,000 <= 1,00,000.
    let mut i = input(
        date!(2025 - 11 - 01),
        TdsNature::Contractor,
        DeducteeType::Firm,
        rs(29_000),
    );
    i.earlier.push(earlier(
        "C1",
        date!(2025 - 05 - 01),
        TdsNature::Contractor,
        rs(25_000),
    ));
    i.earlier.push(earlier(
        "C2",
        date!(2025 - 06 - 01),
        TdsNature::Contractor,
        rs(25_000),
    ));
    assert_eq!(worked(&i).status, DeductionStatus::BelowThreshold);
}

#[test]
fn already_taxed_earlier_bills_count_but_are_not_taxed_again() {
    // provenance: derived — 1961 s.194C proviso: 50,000 (taxed) + 55,000 = 1,05,000 > 1,00,000;
    // only this bill is taxed: 55,000 x 2% = 1,100.00.
    let mut i = input(
        date!(2025 - 11 - 01),
        TdsNature::Contractor,
        DeducteeType::Company,
        rs(55_000),
    );
    let mut c = earlier(
        "C1",
        date!(2025 - 05 - 01),
        TdsNature::Contractor,
        rs(50_000),
    );
    c.tds_deducted = true;
    i.earlier.push(c);
    let w = worked(&i);
    assert_eq!(w.catch_up, Vec::new());
    assert_eq!(w.total_tax, rs(1_100));
}

#[test]
fn tax_rounds_half_up_to_the_paisa() {
    // provenance: derived — 30,000.75 x 2% = 600.015, half up to the paisa = 600.02
    // (DELIBERATE: no rupee rounding per deduction; s.288B rounds amounts payable).
    let i = input(
        date!(2025 - 08 - 01),
        TdsNature::Contractor,
        DeducteeType::Company,
        Paise::new(3_000_075),
    );
    assert_eq!(worked(&i).total_tax, Paise::new(60_002));
}

#[test]
fn no_pan_takes_twenty_percent() {
    // provenance: derived — 1961 s.206AA(1): higher of 10% (s.194J) and 20%. 60,000 x 20% = 12,000.00.
    let mut i = input(
        date!(2025 - 09 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(60_000),
    );
    i.pan_furnished = false;
    let w = worked(&i);
    assert_eq!(w.rate_basis, RateBasis::NoPan);
    assert_eq!(w.rate, Rate(Decimal::from(20)));
    assert_eq!(w.total_tax, rs(12_000));
}

#[test]
fn technical_fees_take_two_percent() {
    // provenance: derived — 1961 s.194J(1): 2% on fees for technical services; 60,000 > 50,000.
    // 60,000 x 2% = 1,200.00.
    let w = worked(&input(
        date!(2025 - 09 - 01),
        TdsNature::TechnicalFees,
        DeducteeType::Company,
        rs(60_000),
    ));
    assert_eq!(w.section, "194J(1)(b)");
    assert_eq!(w.total_tax, rs(1_200));
}

#[test]
fn lower_certificate_rate_applies_within_its_dates() {
    // provenance: derived — 1961 s.197 certificate at 2%: 60,000 x 2% = 1,200.00.
    let mut i = input(
        date!(2025 - 09 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(60_000),
    );
    i.certificate = Some(LowerCertificate {
        number: "LDC123".to_owned(),
        rate: Rate(Decimal::from(2)),
        from: date!(2025 - 04 - 01),
        to: date!(2026 - 03 - 31),
    });
    let w = worked(&i);
    assert_eq!(w.rate_basis, RateBasis::LowerCertificate);
    assert_eq!(w.certificate.as_deref(), Some("LDC123"));
    assert_eq!(w.total_tax, rs(1_200));
}

#[test]
fn certificate_outside_its_dates_is_not_used() {
    // provenance: derived — the certificate ends 31-8-2025; on 1-9-2025 the 10% of s.194J
    // applies: 60,000 x 10% = 6,000.00.
    let mut i = input(
        date!(2025 - 09 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(60_000),
    );
    i.certificate = Some(LowerCertificate {
        number: "LDC123".to_owned(),
        rate: Rate(Decimal::from(2)),
        from: date!(2025 - 04 - 01),
        to: date!(2025 - 08 - 31),
    });
    let w = worked(&i);
    assert_eq!(w.rate_basis, RateBasis::Normal);
    assert_eq!(w.total_tax, rs(6_000));
}

#[test]
fn certificate_without_pan_is_unsupported() {
    // provenance: derived — s.206AA(2)/s.397 make a declaration or certificate without PAN
    // ineffective in cases Ledgerly does not model; refuse rather than pick a rate.
    let mut i = input(
        date!(2025 - 09 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(60_000),
    );
    i.pan_furnished = false;
    i.certificate = Some(LowerCertificate {
        number: "LDC123".to_owned(),
        rate: Rate(Decimal::from(2)),
        from: date!(2025 - 04 - 01),
        to: date!(2026 - 03 - 31),
    });
    assert!(unsupported(&i));
}

#[test]
fn director_remuneration_has_no_threshold() {
    // provenance: derived — 1961 s.194J(1)(ba): 10%, the proviso's limit does not apply.
    // 5,000 x 10% = 500.00.
    let w = worked(&input(
        date!(2025 - 05 - 01),
        TdsNature::DirectorRemuneration,
        DeducteeType::IndividualHuf,
        rs(5_000),
    ));
    assert_eq!(w.total_tax, rs(500));
}

#[test]
fn contractor_under_the_2025_act() {
    // provenance: derived — 2025 Act s.393(1) Table Sl. 6(i): 1% individual/HUF; 40,000 > 30,000.
    // 40,000 x 1% = 400.00.
    let w = worked(&input(
        date!(2026 - 05 - 10),
        TdsNature::Contractor,
        DeducteeType::IndividualHuf,
        rs(40_000),
    ));
    assert_eq!(w.regime, Regime::Act2025);
    assert_eq!(w.section, "393(1) Sl. 6(i)");
    assert_eq!(w.total_tax, rs(400));
}

#[test]
fn professional_fees_under_the_2025_act() {
    // provenance: derived — 2025 Act Sl. 6(iii): 10%; 60,000 > 50,000. 60,000 x 10% = 6,000.00.
    let w = worked(&input(
        date!(2026 - 06 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(60_000),
    ));
    assert_eq!(w.total_tax, rs(6_000));
}

#[test]
fn professional_and_technical_together_over_the_2025_limit_is_unsupported() {
    // provenance: derived — 2025 Act Sl. 6(iii) gives one Rs 50,000 threshold for items (a),
    // (b), (d), (e): 30,000 professional + 25,000 technical = 55,000 > 50,000 but neither alone
    // exceeds it; whether they add up is not settled by the text, so Ledgerly refuses.
    let mut i = input(
        date!(2026 - 06 - 01),
        TdsNature::ProfessionalFees,
        DeducteeType::Company,
        rs(30_000),
    );
    i.earlier.push(earlier(
        "T1",
        date!(2026 - 05 - 01),
        TdsNature::TechnicalFees,
        rs(25_000),
    ));
    assert!(unsupported(&i));
}

#[test]
fn individual_deductor_within_turnover_limit_need_not_deduct() {
    // provenance: derived — 1961 s.194H: an individual/HUF payer deducts only when its turnover
    // exceeded Rs 1 crore (business) / 50 lakh (profession) in the preceding year.
    let mut i = input(
        date!(2025 - 06 - 10),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(50_000),
    );
    i.deductor = DeductorStatus::IndividualHufWithinLimit;
    let w = worked(&i);
    assert_eq!(w.status, DeductionStatus::NotRequired);
    assert_eq!(w.total_tax, Paise::ZERO);
}

#[test]
fn dates_before_2024_25_are_unsupported() {
    // provenance: derived — Ledgerly's rule versions start on 1-4-2023 since round s60 (they
    // started on 1-4-2024, the date this test used before 2023-24 was built).
    assert!(unsupported(&input(
        date!(2023 - 03 - 31),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(50_000)
    )));
}

#[test]
fn negative_amount_is_an_error() {
    let i = input(
        date!(2025 - 06 - 10),
        TdsNature::Commission,
        DeducteeType::Company,
        Paise::new(-100),
    );
    assert!(matches!(deduct_tds(&i), Err(TdsError::Invalid { .. })));
}

fn tcs(date: time::Date, nature: TcsNature, amount: Paise) -> TcsInput {
    TcsInput {
        date,
        nature,
        buyer: DeducteeType::Company,
        pan_furnished: true,
        manufacturing_declaration: false,
        certificate: None,
        amount,
        non_filer: Some(false),
    }
}

fn collected(input: &TcsInput) -> ledgerly_tds::TcsWorking {
    match collect_tcs(input) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

#[test]
fn scrap_one_percent_under_1961_two_percent_under_2025() {
    // provenance: derived — 1961 s.206C(1)(vi) scrap 1%: 1,00,000 x 1% = 1,000.00. 2025 Act
    // s.394(1) Sl. 4 as amended w.e.f. 1-4-2026, 2%: 1,00,000 x 2% = 2,000.00.
    let w = collected(&tcs(date!(2025 - 06 - 01), TcsNature::Scrap, rs(100_000)));
    assert_eq!(w.section, "206C(1)(vi)");
    assert_eq!(w.tax, rs(1_000));
    let w = collected(&tcs(date!(2026 - 06 - 01), TcsNature::Scrap, rs(100_000)));
    assert_eq!(w.section, "394(1) Sl. 4");
    assert_eq!(w.tax, rs(2_000));
}

#[test]
fn timber_rate_drops_from_two_and_a_half_percent() {
    // provenance: derived — 1961 s.206C(1)(iii): 2.5% until 31-3-2025, 2% from 1-4-2025 (Act 7
    // of 2025). 1,00,000 x 2.5% = 2,500.00; x 2% = 2,000.00.
    assert_eq!(
        collected(&tcs(
            date!(2024 - 06 - 01),
            TcsNature::TimberForestLease,
            rs(100_000)
        ))
        .tax,
        rs(2_500)
    );
    assert_eq!(
        collected(&tcs(
            date!(2025 - 06 - 01),
            TcsNature::TimberForestLease,
            rs(100_000)
        ))
        .tax,
        rs(2_000)
    );
}

#[test]
fn no_pan_tcs_is_twice_the_rate_or_five_percent() {
    // provenance: derived — 1961 s.206CC(1): higher of twice the rate or 5%, not above 20%.
    // Liquor 1%: max(2, 5) = 5%, 1,00,000 -> 5,000.00. Tendu 5%: max(10, 5) = 10% -> 10,000.00.
    // 2025 Act s.397(2)(b)(ii), scrap 2%: max(4, 5) = 5% -> 5,000.00.
    let mut i = tcs(date!(2025 - 06 - 01), TcsNature::Liquor, rs(100_000));
    i.pan_furnished = false;
    let w = collected(&i);
    assert_eq!(w.rate_basis, RateBasis::NoPan);
    assert_eq!(w.tax, rs(5_000));
    i.nature = TcsNature::TenduLeaves;
    assert_eq!(collected(&i).tax, rs(10_000));
    i.nature = TcsNature::Scrap;
    i.date = date!(2026 - 06 - 01);
    assert_eq!(collected(&i).tax, rs(5_000));
}

#[test]
fn manufacturing_declaration_covers_goods_not_licences() {
    // provenance: derived — 1961 s.206C(1A) covers the goods of s.206C(1), not the licences of
    // s.206C(1C): scrap -> nothing collected; parking lot 2% on 50,000 = 1,000.00.
    let mut i = tcs(date!(2025 - 06 - 01), TcsNature::Scrap, rs(100_000));
    i.manufacturing_declaration = true;
    let w = collected(&i);
    assert_eq!(w.status, TcsStatus::ManufacturingDeclaration);
    assert_eq!(w.tax, Paise::ZERO);
    let mut i = tcs(date!(2025 - 06 - 01), TcsNature::ParkingLot, rs(50_000));
    i.manufacturing_declaration = true;
    let w = collected(&i);
    assert_eq!(w.status, TcsStatus::Collected);
    assert_eq!(w.tax, rs(1_000));
}

#[test]
fn other_forest_produce_before_2023_24_is_unsupported() {
    // provenance: derived — the old s.206C(1)(v) was omitted from 1-4-2025. Round s61 read its
    // 2023 and 2024 texts (2.5%, `s61_tcs_fy_2023_24.rs`), so this test, which used 1-6-2024
    // while the text was not sourced, now uses a date before Ledgerly's first rule version.
    let i = tcs(
        date!(2023 - 03 - 31),
        TcsNature::OtherForestProduceLease,
        rs(100_000),
    );
    assert!(matches!(collect_tcs(&i), Ok(Outcome::Unsupported(_))));
}

fn due(date: time::Date, tcs: bool) -> Outcome<time::Date> {
    match deposit_due_date(date, tcs, DeductorOffice::Other) {
        Ok(o) => o,
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn deposit_due_dates() {
    // provenance: derived — r.30(2) (1962 Rules) and r.218(2) (2026 Rules): within seven days
    // from the end of the month; for March, 30 April.
    assert_eq!(
        due(date!(2025 - 06 - 15), false),
        Outcome::Value(date!(2025 - 07 - 07))
    );
    assert_eq!(
        due(date!(2026 - 03 - 10), false),
        Outcome::Value(date!(2026 - 04 - 30))
    );
    assert_eq!(
        due(date!(2026 - 04 - 10), false),
        Outcome::Value(date!(2026 - 05 - 07))
    );
    assert_eq!(
        due(date!(2026 - 12 - 31), false),
        Outcome::Value(date!(2027 - 01 - 07))
    );
    assert_eq!(
        due(date!(2026 - 06 - 15), true),
        Outcome::Value(date!(2026 - 07 - 07))
    );
    // 1961 TCS: Income-tax Rules 1962 r.37CA(2) (incometaxindia.gov.in/income-tax-rules, read
    // 2026-11-30): "within one week from the last day of the month in which the collection is
    // made", with no March exception. provenance: derived — 30 Jun + 7 days = 7 Jul; 31 Mar +
    // 7 days = 7 Apr; 31 Dec 2025 + 7 days = 7 Jan 2026.
    assert_eq!(
        due(date!(2025 - 06 - 15), true),
        Outcome::Value(date!(2025 - 07 - 07))
    );
    assert_eq!(
        due(date!(2026 - 03 - 10), true),
        Outcome::Value(date!(2026 - 04 - 07))
    );
    assert_eq!(
        due(date!(2025 - 12 - 31), true),
        Outcome::Value(date!(2026 - 01 - 07))
    );
    // Government offices are not supported.
    assert!(matches!(
        deposit_due_date(date!(2025 - 06 - 15), false, DeductorOffice::Government),
        Ok(Outcome::Unsupported(_))
    ));
}
