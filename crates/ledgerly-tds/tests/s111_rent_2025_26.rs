//! S111: TDS on rent in financial year 2025-26, Income-tax Act 1961 s.194-I.
//!
//! Provenance: `derived` by hand in each test from the section as ICAI sets it out for 2025-26
//! (resource.cdn.icai.org/88894bos-aps2299-m3-ch13.pdf, 13.3.14, read 2026-12-25): 2% on rent of
//! plant, machinery or equipment, 10% on other rent, none where the rent for a month or part of a
//! month does not exceed Rs 50,000; an individual or HUF within the turnover limit is under
//! s.194-IB (13.3.16) instead. 20% without a PAN (s.206AA).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_tds::statement::{StatementForm, tds_section_code};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, DeductorStatus, EarlierCredit, TdsInput, TdsNature, TdsWorking,
    deduct_tds,
};
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn input(nature: TdsNature, on: Date, rupees: i64) -> TdsInput {
    TdsInput {
        date: on,
        nature,
        deductor: DeductorStatus::NotIndividualHuf,
        deductee: DeducteeType::IndividualHuf,
        pan_furnished: true,
        certificate: None,
        amount: rs(rupees),
        earlier: Vec::new(),
        buyer: None,
        bank_payer: false,
        senior_citizen: None,
        non_filer: None,
    }
}

fn earlier(id: &str, nature: TdsNature, on: Date, rupees: i64) -> EarlierCredit {
    EarlierCredit {
        id: id.to_owned(),
        date: on,
        nature,
        amount: rs(rupees),
        tds_deducted: false,
    }
}

fn worked(i: &TdsInput) -> TdsWorking {
    match deduct_tds(i).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn why(i: &TdsInput) -> String {
    match deduct_tds(i).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("expected a refusal: {w:?}"),
    }
}

#[test]
fn each_kind_has_its_rate_on_the_whole_of_a_months_rent_above_the_limit() {
    // derived: on the first and the last day of the year, 50,000 is within the limit; 60,000 of a
    // building is 10% = 6,000 and of a machine 2% = 1,200, and 20% = 12,000 without a PAN.
    for on in [date!(2025 - 04 - 01), date!(2026 - 03 - 31)] {
        let building = input(TdsNature::RentLandBuilding, on, 60_000);
        let machine = input(TdsNature::RentMachinery, on, 60_000);
        assert_eq!(worked(&building).total_tax, rs(6_000));
        assert_eq!(worked(&building).section, "194-I(b)");
        assert_eq!(worked(&machine).total_tax, rs(1_200));
        assert_eq!(worked(&machine).section, "194-I(a)");
        let no_pan = TdsInput {
            pan_furnished: false,
            ..building
        };
        assert_eq!(worked(&no_pan).total_tax, rs(12_000));
        let within = worked(&input(TdsNature::RentLandBuilding, on, 50_000));
        assert_eq!(within.status, DeductionStatus::BelowThreshold);
    }
}

#[test]
fn a_months_second_bill_catches_up_the_first_and_no_other_months() {
    // derived: 40,000 in February and 40,000 on 1 March, then 20,000 on 31 March: March is 60,000,
    // so 2,000 on the last and 4,000 on the first of March; February stays untaxed.
    let n = TdsNature::RentLandBuilding;
    let mut i = input(n, date!(2026 - 03 - 31), 20_000);
    i.earlier = vec![
        earlier("1", n, date!(2026 - 02 - 28), 40_000),
        earlier("2", n, date!(2026 - 03 - 01), 40_000),
    ];
    let w = worked(&i);
    assert_eq!((w.tax_on_bill, w.total_tax), (rs(2_000), rs(6_000)));
    assert_eq!(w.year_total, rs(60_000));
}

#[test]
fn rent_the_sources_do_not_settle_is_refused() {
    let on = date!(2025 - 06 - 30);
    // The two kinds pass the limit only together.
    let mut both = input(TdsNature::RentMachinery, on, 30_000);
    both.earlier = vec![earlier("1", TdsNature::RentLandBuilding, on, 30_000)];
    assert!(why(&both).contains("month's"), "{}", why(&both));
    // s.194-IB has its own scheme.
    let small = TdsInput {
        deductor: DeductorStatus::IndividualHufWithinLimit,
        ..input(TdsNature::RentLandBuilding, on, 55_000)
    };
    assert!(why(&small).contains("194-IB"), "{}", why(&small));
    // The limit was one for the year before 1-4-2025.
    let old = input(TdsNature::RentLandBuilding, date!(2025 - 03 - 31), 60_000);
    assert!(why(&old).contains("limit for the year"), "{}", why(&old));
}

#[test]
fn form_26q_has_a_code_for_each_kind_of_rent() {
    // published: File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025, Annexure 2, "194I (a)" 4IA
    // and "194I (b)" 4IB (tinpan.proteantech.in/downloads/e-tds, read 2026-12-25).
    for (nature, code) in [
        (TdsNature::RentMachinery, "4IA"),
        (TdsNature::RentLandBuilding, "4IB"),
    ] {
        assert_eq!(
            tds_section_code(
                StatementForm::Form26Q,
                nature,
                DeducteeType::Firm,
                DeductorStatus::NotIndividualHuf,
                "",
            ),
            Outcome::Value(code)
        );
    }
}
