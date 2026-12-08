//! Round s60: TDS on payments to residents in financial year 2023-24.
//!
//! provenance: derived from the Income-tax Act 1961 as it stood in 2023 (the "Year 2023" text of
//! each section on wm.incometaxindia.gov.in, read 2026-12-08 in the browser pane):
//! - s.194C (section-194c-51): 1% to an individual or HUF, 2% to others; none on a sum not above
//!   Rs 30,000 unless the year's sums exceed Rs 1,00,000;
//! - s.194H (section-194h-31): five per cent; none while the year's sums do not exceed Rs 15,000;
//! - s.194J (section-194j-27): two per cent on fees for technical services, ten per cent in other
//!   cases; Rs 30,000 a year for each of clauses (a) and (b); clause (ba) has no limit;
//! - s.194R (section-194r-1): ten per cent; none while the year's value does not exceed Rs 20,000;
//! - s.194S (section-194s-1): one per cent; none while the year's consideration does not exceed
//!   Rs 10,000 when payable by a person other than a specified person;
//! - s.194Q (section-194q-2): 0.1 per cent of the sum exceeding fifty lakh rupees;
//! - s.206AA (section-206aa-13): without a PAN the higher of the rate and twenty per cent (five
//!   per cent for s.194Q);
//! - s.206AB (section-206ab-2): for a specified person the higher of twice the rate and five per
//!   cent;
//! - s.194A as amended by the Finance Act 2023 and the Finance Act 2023 First Schedule Part II
//!   items 1(a)(i) and 2(a)(i) (read in round s32): ten per cent; Rs 40,000 a year where the payer
//!   is a bank, Rs 5,000 in any other case;
//! - Income-tax Rules 1962 r.30(2) (wm.incometaxindia.gov.in/w/rule-30-7; its last amendment of
//!   sub-rule (2) is of 2016): 30 April for March, otherwise seven days from the end of the month.
//!
//! Every figure below is the sum times the rate, worked out by hand. TDS on a sum to a
//! non-resident and the quarterly statements of 2023-24 are not built: their 2023-24 texts were
//! not read, so they stay refused. (TCS was refused here too until round s61 built it.)

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Outcome, Paise};
use ledgerly_tds::{
    DeducteeType, DeductionStatus, DeductorOffice, DeductorStatus, Regime, TcsNature, TdsInput,
    TdsNature, TdsWorking, deduct_tds, deposit_due_date,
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

fn worked(input: &TdsInput) -> TdsWorking {
    match deduct_tds(input) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

fn tax(input: &TdsInput) -> Paise {
    let w = worked(input);
    assert_eq!(w.regime, Regime::Act1961);
    assert!(w.citation.contains("2023"), "{}", w.citation);
    w.total_tax
}

#[test]
fn each_resident_nature_takes_the_2023_24_rate() {
    let company = DeducteeType::Company;
    let person = DeducteeType::IndividualHuf;
    let day = date!(2023 - 06 - 15);
    // 194C: 40,000 x 2% = 800; to an individual 40,000 x 1% = 400.
    assert_eq!(
        tax(&input(day, TdsNature::Contractor, company, rs(40_000))),
        rs(800)
    );
    assert_eq!(
        tax(&input(day, TdsNature::Contractor, person, rs(40_000))),
        rs(400)
    );
    // 194H: 20,000 x 5% = 1,000.
    assert_eq!(
        tax(&input(day, TdsNature::Commission, company, rs(20_000))),
        rs(1_000)
    );
    // 194J(1)(a): 40,000 x 10% = 4,000; (b): 40,000 x 2% = 800; (ba): 10,000 x 10% = 1,000.
    assert_eq!(
        tax(&input(
            day,
            TdsNature::ProfessionalFees,
            company,
            rs(40_000)
        )),
        rs(4_000)
    );
    assert_eq!(
        tax(&input(day, TdsNature::TechnicalFees, company, rs(40_000))),
        rs(800)
    );
    assert_eq!(
        tax(&input(
            day,
            TdsNature::DirectorRemuneration,
            person,
            rs(10_000)
        )),
        rs(1_000)
    );
    // 194R: 25,000 x 10% = 2,500.
    assert_eq!(
        tax(&input(day, TdsNature::Perquisite, company, rs(25_000))),
        rs(2_500)
    );
    // 194S by a company: 20,000 x 1% = 200.
    assert_eq!(
        tax(&input(
            day,
            TdsNature::VirtualDigitalAsset,
            company,
            rs(20_000)
        )),
        rs(200)
    );
    // 194A by a payer other than a bank: 6,000 x 10% = 600.
    assert_eq!(
        tax(&input(day, TdsNature::Interest, company, rs(6_000))),
        rs(600)
    );
}

#[test]
fn the_2023_24_limits_apply() {
    let day = date!(2024 - 03 - 28);
    // 194H: 15,000 does not exceed fifteen thousand rupees.
    let w = worked(&input(
        day,
        TdsNature::Commission,
        DeducteeType::Company,
        rs(15_000),
    ));
    assert_eq!(w.status, DeductionStatus::BelowThreshold);
    assert_eq!(w.total_tax, Paise::ZERO);
    // 194A by a bank: 40,000 does not exceed forty thousand rupees for a payee not a senior.
    let mut bank = input(
        day,
        TdsNature::Interest,
        DeducteeType::IndividualHuf,
        rs(40_000),
    );
    bank.bank_payer = true;
    bank.senior_citizen = Some(false);
    assert_eq!(worked(&bank).total_tax, Paise::ZERO);
    // 45,000 does: 45,000 x 10% = 4,500.
    bank.amount = rs(45_000);
    assert_eq!(worked(&bank).total_tax, rs(4_500));
}

#[test]
fn a_purchase_of_goods_is_taxed_on_what_exceeds_fifty_lakh() {
    // 194Q: the year's purchases reach 60 lakh with this bill of 10 lakh after 50 lakh earlier:
    // 0.1% of 10,00,000 = 1,000.
    let mut i = input(
        date!(2023 - 11 - 20),
        TdsNature::PurchaseOfGoods,
        DeducteeType::Company,
        rs(1_000_000),
    );
    i.buyer = Some(true);
    i.earlier.push(ledgerly_tds::EarlierCredit {
        id: "P1".to_owned(),
        date: date!(2023 - 05 - 02),
        nature: TdsNature::PurchaseOfGoods,
        amount: rs(5_000_000),
        tds_deducted: false,
    });
    assert_eq!(tax(&i), rs(1_000));
}

#[test]
fn no_pan_and_a_specified_person_raise_the_rate() {
    let day = date!(2023 - 09 - 01);
    // s.206AA: 194C to a company without PAN: higher of 2% and 20% = 20%; 40,000 x 20% = 8,000.
    let mut i = input(
        day,
        TdsNature::Contractor,
        DeducteeType::Company,
        rs(40_000),
    );
    i.pan_furnished = false;
    assert_eq!(tax(&i), rs(8_000));
    // s.206AB: a specified person: higher of twice 2% and 5% = 5%; 40,000 x 5% = 2,000.
    let mut j = input(
        day,
        TdsNature::Contractor,
        DeducteeType::Company,
        rs(40_000),
    );
    j.non_filer = Some(true);
    assert_eq!(tax(&j), rs(2_000));
}

#[test]
fn tds_deducted_in_2023_24_is_due_by_rule_30() {
    let due = |d| deposit_due_date(d, false, DeductorOffice::Other);
    assert!(
        matches!(due(date!(2023 - 05 - 10)), Ok(Outcome::Value(d)) if d == date!(2023 - 06 - 07))
    );
    assert!(
        matches!(due(date!(2024 - 03 - 15)), Ok(Outcome::Value(d)) if d == date!(2024 - 04 - 30))
    );
}

#[test]
fn what_2023_24_does_not_cover_is_refused_with_its_reason() {
    // TCS for 2023-24 was refused here until round s61 built it (`s61_tcs_fy_2023_24.rs`); before
    // 2023-24 it stays refused.
    for nature in TcsNature::ALL {
        match ledgerly_tds::pack::tcs_rule(nature, date!(2023 - 03 - 31)) {
            Outcome::Unsupported(u) => assert!(u.reason.contains("2023-24"), "{}", u.reason),
            Outcome::Value(r) => panic!("{nature:?}: {r:?}"),
        }
    }
    assert!(matches!(
        deposit_due_date(date!(2023 - 03 - 31), true, DeductorOffice::Other),
        Ok(Outcome::Unsupported(_))
    ));
    // Before 2023-24 nothing is built.
    match deduct_tds(&input(
        date!(2023 - 03 - 31),
        TdsNature::Commission,
        DeducteeType::Company,
        rs(50_000),
    )) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("2023-24"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
}
