//! S110: TDS on rent, Income-tax Act 2025 s.393(1) Table Sl. 2(ii).
//!
//! Provenance: `derived` by hand in each test from the Act as enacted
//! (resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf) and as amended by the Finance
//! Act 2026 (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, 13.22 to 13.24), read 2026-12-21:
//! a specified person deducts 2% on rent of machinery, plant or equipment and 10% on rent of land,
//! a building, furniture or fittings, on the entire amount where it exceeds Rs 50,000 for a month
//! or part of a month; 20% without a PAN (s.397(2)(b)(i)).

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
        deductee: DeducteeType::Firm,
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
fn rent_above_fifty_thousand_for_the_month_is_taxed_whole() {
    // derived: 50,000 does not exceed the limit; on 50,001, 10% is 5,000.10 and 2% is 1,000.02;
    // without a PAN 20% is 10,000.20.
    let on = date!(2026 - 06 - 30);
    let w = worked(&input(TdsNature::RentLandBuilding, on, 50_000));
    assert_eq!(
        (w.status, w.total_tax),
        (DeductionStatus::BelowThreshold, Paise::ZERO)
    );
    let w = worked(&input(TdsNature::RentLandBuilding, on, 50_001));
    assert_eq!(w.total_tax, Paise::new(500_010));
    assert_eq!(w.section, "393(1) Sl. 2(ii) D(b)");
    let machine = input(TdsNature::RentMachinery, on, 50_001);
    assert_eq!(worked(&machine).total_tax, Paise::new(100_002));
    let no_pan = TdsInput {
        pan_furnished: false,
        ..machine
    };
    assert_eq!(worked(&no_pan).total_tax, Paise::new(1_000_020));
}

#[test]
fn only_the_months_own_rent_counts() {
    // derived: 40,000 a month for a year is 4,80,000 and never exceeds 50,000 for a month. A
    // second sum of 15,000 in June takes June to 55,000: 1,500 on it and 4,000 on June's first.
    let n = TdsNature::RentLandBuilding;
    let mut i = input(n, date!(2026 - 06 - 30), 15_000);
    i.earlier = vec![earlier("1", n, date!(2026 - 05 - 31), 40_000)];
    assert_eq!(worked(&i).status, DeductionStatus::BelowThreshold);
    i.earlier
        .push(earlier("2", n, date!(2026 - 06 - 01), 40_000));
    let w = worked(&i);
    assert_eq!((w.year_total, w.tax_on_bill), (rs(55_000), rs(1_500)));
    let caught: Vec<(&str, Paise)> = w.catch_up.iter().map(|c| (c.id.as_str(), c.tax)).collect();
    assert_eq!(caught, [("2", rs(4_000))]);
    assert_eq!(w.total_tax, rs(5_500));
}

#[test]
fn what_the_act_does_not_settle_is_refused() {
    let on = date!(2026 - 06 - 30);
    // The two kinds pass the one limit only together.
    let mut both = input(TdsNature::RentMachinery, on, 30_000);
    both.earlier = vec![earlier("1", TdsNature::RentLandBuilding, on, 30_000)];
    assert!(why(&both).contains("month's"), "{}", why(&both));
    // An individual or HUF within the turnover limit: nothing up to the limit, and above it Sl.
    // 2(i)'s own scheme on land and buildings; Sl. 2(i) does not reach machinery (s.402(29)).
    let small = |n, rupees| TdsInput {
        deductor: DeductorStatus::IndividualHufWithinLimit,
        ..input(n, on, rupees)
    };
    let w = worked(&small(TdsNature::RentLandBuilding, 50_000));
    assert_eq!(w.total_tax, Paise::ZERO);
    assert!(why(&small(TdsNature::RentLandBuilding, 55_000)).contains("2(i)"));
    let w = worked(&small(TdsNature::RentMachinery, 55_000));
    assert_eq!(w.status, DeductionStatus::NotRequired);
    // Before 1-4-2025 (round s111 built 2025-26; this asked for a refusal before 1-4-2026).
    let old = input(TdsNature::RentLandBuilding, date!(2025 - 03 - 31), 60_000);
    assert!(why(&old).contains("194-I"));
}

#[test]
fn form_140_has_a_code_for_each_kind_of_rent() {
    // published: Form 140 file format of 22-7-2026, Annexure 2: 1008 for Sl. 2(ii).D(a), 1009 for
    // Sl. 2(ii).D(b) (tinpan.proteantech.in/downloads/e-tds, read 2026-12-21).
    let code = |form, nature| {
        tds_section_code(
            form,
            nature,
            DeducteeType::Firm,
            DeductorStatus::NotIndividualHuf,
            "",
        )
    };
    let form = StatementForm::Form140;
    assert_eq!(code(form, TdsNature::RentMachinery), Outcome::Value("1008"));
    assert_eq!(
        code(form, TdsNature::RentLandBuilding),
        Outcome::Value("1009")
    );
    // published: Form 26Q file format 7.8 of 27-5-2025, Annexure 2: "194I (a)" 4IA (round s111;
    // refused until rent of 2025-26 was worked).
    assert_eq!(
        code(StatementForm::Form26Q, TdsNature::RentMachinery),
        Outcome::Value("4IA")
    );
}
